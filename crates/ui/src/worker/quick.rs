//! A thread dos trabalhos curtos: guardar, responder, desfazer, apagar, criar e ler, na ordem
//! em que chegam.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

use ibid_core::card::Card;
use ibid_core::ids::MessageId;
use ibid_core::mentions::Offer;
use ibid_core::ports::{Repos, Store, StoreError};
use ibid_core::project_view::stale_notes;
use ibid_core::usecases::{
    ItemError, MoveError, answer, capture, card_of, create_person, create_project, dismiss,
    guidance, inbox_or_new, mention_source, model, move_claim, oldest_read, provider, purge,
    purge_preview, purge_touches, redo_message, reset_guidance, retract_item, retry, save_guidance,
    save_model, save_provider, sidebar, undo_message,
};
use ibid_providers::{ProviderKind, kind_named, model_choice, provider_choice};
use pollster::block_on;

use super::{Backend, Event, Job, JobError, MoveTo, Poke, Report, Seq, Setting, take};
use crate::load::{PAGE, load_chat, load_older};
use crate::screens::settings::SettingsData;

/// A thread dos trabalhos curtos.
pub(super) struct Quick<'a, D: Backend> {
    /// Compartilhado: as miniaturas leem o banco numa tarefa à parte.
    pub(super) deps: &'a Arc<D>,
    pub(super) report: &'a Report,
    pub(super) turn: &'a Mutex<()>,
    /// Acorda a thread de organizar.
    pub(super) wake: Sender<Poke>,
    pub(super) closing: &'a AtomicBool,
    /// Ligado ao guardar o programa ou o modelo: quem organiza esquece o que achou.
    pub(super) forget: &'a Arc<AtomicBool>,
}

impl<D: Backend> Quick<'_, D> {
    pub(super) fn run(&self, seq: Seq, job: Job) {
        // Fechando: o que só lê não serve a mais ninguém; o que grava (a nota, a resposta,
        // desfazer, apagar…) a pessoa pediu e é feito.
        if self.closing.load(Ordering::SeqCst) && job.reads() {
            return;
        }
        // Quebrou no meio: a nota não foi guardada, as anteriores não vieram.
        let broke = match &job {
            Job::Send { .. } => JobError::Note,
            Job::LoadOlder(_) => JobError::Older,
            _ => JobError::Panicked,
        };
        let report = self.report;
        let background = job.background();
        let _turn = take(self.turn);
        match catch_unwind(AssertUnwindSafe(|| self.serve(seq, job))) {
            Ok(Ok(())) if background => {}
            Ok(Ok(())) => report(Event::Done(seq)),
            Ok(Err(e)) => report(Event::Failed(Some(seq), e)),
            Err(_) => report(Event::Failed(Some(seq), broke)),
        }
    }

    fn serve(&self, seq: Seq, job: Job) -> Result<(), JobError> {
        let (store, clock) = (self.deps.store(), self.deps.clock());
        let report = self.report;
        let card = |id| -> Result<Card, JobError> {
            block_on(card_of(store, id))
                .map_err(JobError::Store)?
                .ok_or(JobError::Store(StoreError::NotFound))
        };
        let sidebar_now = || -> Result<(), JobError> {
            let (inbox, rows) = block_on(sidebar(store)).map_err(JobError::Store)?;
            report(Event::Sidebar(inbox, rows));
            Ok(())
        };
        match job {
            Job::Send { text, images } => {
                // O campo ainda segura os bytes (para a nota voltar se não for guardada): a cópia
                // para o `capture` dura só até a gravação.
                let images = images
                    .into_iter()
                    .map(|p| (p.mime.to_owned(), Arc::unwrap_or_clone(p.bytes)))
                    .collect();
                let id =
                    block_on(capture(store, clock, &text, images)).map_err(|_| JobError::Note)?;
                // Guardada: daqui em diante, nada volta ao campo.
                let shown = catch_unwind(AssertUnwindSafe(|| card(id)))
                    .ok()
                    .and_then(Result::ok);
                let done = shown.is_some();
                if let Some(c) = shown {
                    report(Event::Captured(seq, c));
                }
                self.organize(Poke::Organize);
                done.then_some(()).ok_or(JobError::NotShown)
            }
            Job::Retry(id) => {
                block_on(retry(store, clock, id)).map_err(JobError::Store)?;
                report(Event::Changed(card(id)?));
                self.organize(Poke::Organize);
                Ok(())
            }
            Job::Answer(q, text) => {
                let message = block_on(answer(store, clock, q, &text)).map_err(JobError::Store)?;
                report(Event::Changed(card(message)?));
                self.organize(Poke::Organize);
                Ok(())
            }
            Job::Dismiss(q) => {
                let message = block_on(dismiss(store, clock, q)).map_err(JobError::Store)?;
                report(Event::Changed(card(message)?));
                sidebar_now()
            }
            Job::Undo(id) | Job::Redo(id) => {
                if matches!(job, Job::Undo(_)) {
                    block_on(undo_message(store, clock, id)).map_err(JobError::Undo)?;
                } else {
                    block_on(redo_message(store, clock, id)).map_err(JobError::Undo)?;
                }
                let changed = card(id)?;
                // As que ela substituía ou concluía mudam junto: voltam a valer, ou deixam.
                let touched: Vec<MessageId> = changed
                    .lines
                    .iter()
                    .chain(&changed.undone_lines)
                    .flat_map(|l| l.replaces.iter().chain(&l.concludes))
                    .map(|c| c.message)
                    .collect();
                report(Event::Changed(changed));
                self.redraw(touched, id)?;
                self.stale_again()?;
                sidebar_now()
            }
            Job::Purge(id) => {
                // Os cartões que apontam para os itens dela (substituem ou concluem) e os que
                // voltam a valer também mudam: sem isso, mostrariam o texto apagado até recarregar.
                let touched = block_on(purge_touches(store, id)).map_err(JobError::Store)?;
                block_on(purge(store, clock, id)).map_err(JobError::Store)?;
                report(Event::Removed(id));
                // Era a nota que mostrava o modelo fora do ar? Quem organiza confere.
                self.organize(Poke::Organize);
                self.redraw(touched, id)?;
                self.stale_again()?;
                sidebar_now()
            }
            Job::Preview(id) => {
                let p = block_on(purge_preview(store, id)).map_err(JobError::Store)?;
                report(Event::Preview(id, p));
                Ok(())
            }
            Job::CreateProject(name) => {
                block_on(create_project(store, clock, &name)).map_err(JobError::Project)?;
                report(Event::Created(Offer::CreateProject(name)));
                sidebar_now()
            }
            Job::CreatePerson(name) => {
                block_on(create_person(store, clock, &name)).map_err(JobError::Person)?;
                report(Event::Created(Offer::CreatePerson(name)));
                Ok(())
            }
            Job::LoadOlder(before) => {
                let older = load_older(store, before, PAGE).map_err(|_| JobError::Older)?;
                report(Event::Older(older));
                Ok(())
            }
            Job::LoadSource(tagged) => {
                // Sem resposta, a lista fica com o que já tinha.
                if let Ok(src) = block_on(mention_source(store, &tagged)) {
                    report(Event::Source(src));
                }
                Ok(())
            }
            Job::RetryStalled => {
                self.organize(Poke::Stalled);
                Ok(())
            }
            Job::RetryNow => {
                self.organize(Poke::Now(seq));
                Ok(())
            }
            // Vai direto para a thread de ler (`Worker::send`); aqui não chega.
            Job::ReadHost | Job::Repos(_) | Job::Import(_) | Job::Link { .. } => Ok(()),
            // Feito pela própria alça (`Worker::send`); aqui não chega.
            Job::Cancel(_) => Ok(()),
            // Vai direto para a thread de buscar (`Worker::send`); aqui não chega.
            Job::Find(_) => Ok(()),
            Job::Project(id) => super::pages::project(store, clock, report, seq, Some(id)),
            Job::Inbox => super::pages::project(store, clock, report, seq, None),
            Job::Thumbs(shas) => {
                // Ler e desenhar leva tempo: uma tarefa só lê e desenha todas, na ordem, fora
                // desta thread que guarda as notas e sem segurar a vez da janela.
                let (deps, report) = (self.deps.clone(), report.clone());
                let _ = rune::task::spawn("ibid-miniaturas", move || {
                    for sha in shas {
                        // Sem os bytes, fica o ícone no lugar da miniatura.
                        let bytes = block_on(deps.store().attachment(&sha)).ok();
                        let thumb = bytes.and_then(|b| crate::attach::thumb(&b));
                        report(Event::Thumb(sha, thumb));
                    }
                });
                Ok(())
            }
            Job::Settings => {
                let data = self.settings().map_err(JobError::Store)?;
                report(Event::Settings(seq, Box::new(data)));
                Ok(())
            }
            Job::Detect => {
                super::detect::detect(self.deps.clone(), report.clone());
                Ok(())
            }
            Job::FirstRun => {
                super::detect::first_run(
                    self.deps.clone(),
                    report.clone(),
                    self.forget.clone(),
                    self.wake.clone(),
                );
                Ok(())
            }
            Job::SaveProvider(name) => {
                let refused = JobError::Setting(Setting::Provider);
                provider_choice(&name).map_err(|_| refused.clone())?;
                block_on(save_provider(store, clock, &name)).map_err(|_| refused)?;
                // Primeiro o «guardado», depois quem organiza acorda: a janela ouve nessa ordem.
                report(Event::Saved(seq, Setting::Provider));
                self.model_changed();
                Ok(())
            }
            Job::SaveModel(name) => {
                let refused = JobError::Setting(Setting::Model);
                // Um modelo do programa guardado (sem nenhum, o Claude Code, o padrão).
                let kind = block_on(provider(store))
                    .map_err(|_| refused.clone())?
                    .and_then(|p| kind_named(&p))
                    .unwrap_or(ProviderKind::Claude);
                model_choice(kind, &name).map_err(|_| refused.clone())?;
                block_on(save_model(store, clock, &name)).map_err(|_| refused)?;
                report(Event::Saved(seq, Setting::Model));
                self.model_changed();
                Ok(())
            }
            Job::SaveGuidance(text) => {
                // Quem organiza lê as orientações a cada nota: nada a avisar.
                let saved = match text {
                    Some(t) => block_on(save_guidance(store, clock, &t)).map_err(|_| ()),
                    None => block_on(reset_guidance(store, clock)).map_err(|_| ()),
                };
                saved.map_err(|()| JobError::Setting(Setting::Guidance))?;
                report(Event::Saved(seq, Setting::Guidance));
                Ok(())
            }
            Job::Move { claim, from, to } => {
                let refused = |e| JobError::Move(MoveError::Store(e));
                let old = block_on(store.claim(claim))
                    .map_err(refused)?
                    .ok_or(refused(StoreError::NotFound))?;
                let to = match to {
                    MoveTo::Project(id) => id,
                    // O reservado nasce aqui se nenhuma nota caiu nele ainda.
                    MoveTo::Inbox => block_on(inbox_or_new(store, clock)).map_err(refused)?,
                    // A pessoa cria o projeto; se o movimento falhar depois, ele continua
                    // existindo (a barra lateral já o mostra) e a linha diz isso.
                    MoveTo::New(name) => {
                        let id = block_on(create_project(store, clock, &name))
                            .map_err(JobError::Project)?;
                        let _ = sidebar_now();
                        id
                    }
                };
                let now =
                    block_on(move_claim(store, clock, claim, from, to)).map_err(JobError::Move)?;
                report(Event::Moved {
                    seq,
                    was: claim,
                    now,
                });
                report(Event::Changed(card(old.message)?));
                sidebar_now()
            }
            Job::UndoItem(id) => {
                let copy = block_on(store.claim(id))
                    .map_err(|e| JobError::Item(ItemError::Store(e)))?
                    .ok_or(JobError::Item(ItemError::Store(StoreError::NotFound)))?;
                block_on(retract_item(store, clock, id)).map_err(JobError::Item)?;
                let changed = card(copy.message)?;
                // As que ela substituía ou concluía mudam junto, como em desfazer a nota.
                let touched: Vec<MessageId> = changed
                    .lines
                    .iter()
                    .flat_map(|l| l.replaces.iter().chain(&l.concludes))
                    .map(|c| c.message)
                    .collect();
                report(Event::Changed(changed));
                self.redraw(touched, copy.message)?;
                self.stale_again()?;
                sidebar_now()
            }
            Job::Item(id) => super::pages::item(store, report, seq, id),
            Job::ItemAct(id, act) => {
                let copy = block_on(store.claim(id))
                    .map_err(|e| JobError::Item(ItemError::Store(e)))?
                    .ok_or(JobError::Item(ItemError::Store(StoreError::NotFound)))?;
                // Nada foi gravado ainda: uma leitura que falha aqui é «não gravou».
                let before = card(copy.message).map_err(|e| match e {
                    JobError::Store(e) => JobError::Item(ItemError::Store(e)),
                    e => e,
                })?;
                super::pages::item_act(store, clock, id, act)?;
                let changed = card(copy.message)?;
                // As notas na outra ponta do item, antes e depois (a troca desfeita some do
                // cartão), mudam junto.
                let message = copy.message;
                let touched: Vec<MessageId> = [&before, &changed]
                    .into_iter()
                    .flat_map(|c| c.lines.iter().chain(&c.undone_lines))
                    .filter(|l| l.claim.id == id)
                    .flat_map(|l| {
                        l.replaces
                            .iter()
                            .chain(&l.concludes)
                            .chain(&l.replaced_by)
                            .chain(&l.concluded_by)
                    })
                    .map(|c| c.message)
                    .collect();
                report(Event::Changed(changed));
                self.redraw(touched, message)?;
                self.stale_again()?;
                sidebar_now()
            }
            Job::Reload => {
                let mut chat = load_chat(store, clock, PAGE).map_err(JobError::Store)?;
                chat.composer.source = block_on(mention_source(store, &[])).unwrap_or_default();
                report(Event::Loaded(Box::new(chat)));
                self.organize(Poke::Organize);
                Ok(())
            }
        }
    }

    /// Conta de novo os cartões destas mensagens (sem repetir, e sem `except`).
    fn redraw(&self, mut ids: Vec<MessageId>, except: MessageId) -> Result<(), JobError> {
        ids.sort_by_key(|m| m.0);
        ids.dedup();
        for m in ids.into_iter().filter(|m| *m != except) {
            if let Some(c) = block_on(card_of(self.deps.store(), m)).map_err(JobError::Store)? {
                (self.report)(Event::Changed(c));
            }
        }
        Ok(())
    }

    /// Desfazer, refazer e apagar mudam o que vale: o aviso "possivelmente vencido" é refeito.
    fn stale_again(&self) -> Result<(), JobError> {
        let all = block_on(stale_notes(self.deps.store())).map_err(JobError::Store)?;
        (self.report)(Event::Stale(all));
        Ok(())
    }

    /// O programa ou o modelo mudou: quem organiza troca antes da próxima nota; a que está sendo
    /// organizada continua com o de antes.
    fn model_changed(&self) {
        self.forget.store(true, Ordering::SeqCst);
        self.organize(Poke::Organize);
    }

    /// O que os ajustes mostram: o que está guardado, cada repositório ligado com a última
    /// leitura dele e o tamanho do arquivo de notas.
    fn settings(&self) -> Result<SettingsData, StoreError> {
        let store = self.deps.store();
        let mut repos = Vec::new();
        for repo in block_on(store.linked_repos())? {
            let at = block_on(oldest_read(store, std::slice::from_ref(&repo)))?;
            repos.push((repo, at));
        }
        Ok(SettingsData {
            provider: block_on(provider(store))?,
            model: block_on(model(store))?,
            guidance: block_on(guidance(store))?,
            repos,
            db_bytes: self.deps.db_bytes(),
        })
    }

    fn organize(&self, why: Poke) {
        let _ = self.wake.send(why);
    }
}
