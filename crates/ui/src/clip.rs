//! Os blocos de comando para copiar: o que foi copiado agora, e se a área de transferência
//! aceitou. Vale em qualquer tela (`State::copied`).

use rune::Tx;

use crate::state::State;

/// Quantos segundos o bloco diz «Copiado» (ou «Não copiado»).
pub const SHOWN_FOR: f64 = 2.0;

/// O bloco de chave `key` foi copiado (`ok`) ou recusado, e até quando (relógio dos quadros) o
/// botão diz isso.
#[derive(Debug, Clone, PartialEq)]
pub struct Copied {
    pub key: String,
    pub ok: bool,
    pub until: f64,
}

/// Copia `text` (o bloco `key`). O botão só diz «Copiado» quando a área de transferência
/// aceita; agora, se o `copy` do estado já sabe (testes), ou quando a resposta chegar.
pub fn copy(s: &mut State, tx: &mut Tx, key: &str, text: &str) {
    if let Some(ok) = (s.copy)(tx, text, key) {
        done(s, tx, key, ok);
    }
}

/// A área de transferência respondeu pelo bloco `key`.
pub fn done(s: &mut State, tx: &mut Tx, key: &str, ok: bool) {
    s.copied = Some(Copied {
        key: key.to_owned(),
        ok,
        until: s.chat.shell.clock + SHOWN_FOR,
    });
    let tr = crate::i18n::T(s.lang);
    let said = if ok { tr.copied() } else { tr.not_copied() };
    tx.announce(said, rune::LiveRegion::Polite);
}

/// O `copy` do app: a área de transferência de verdade, que responde depois.
pub fn system(tx: &mut Tx, text: &str, key: &str) -> Option<bool> {
    let key = key.to_owned();
    tx.copy_then(text.to_owned(), move |s: &mut State, r, tx| {
        done(s, tx, &key, r.is_ok())
    });
    None
}

/// Passados os dois segundos, o botão volta a «Copiar». Diz se mudou e, se não, em quantos
/// segundos muda.
pub fn tick(copied: &mut Option<Copied>, t: f64) -> (bool, Option<f64>) {
    match copied {
        Some(c) if t >= c.until => {
            *copied = None;
            (true, None)
        }
        Some(c) => (false, Some(c.until - t)),
        None => (false, None),
    }
}
