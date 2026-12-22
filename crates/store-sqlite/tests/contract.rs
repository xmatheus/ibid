use chrono::{DateTime, Utc};
use ibid_core::host::{HostItem, HostItemKind, HostState, RepoRef};
use ibid_core::ids::{ClaimId, EntityId, MessageId, QuestionId, RelationId, RetractionId};
use ibid_core::model::{
    AttachmentRef, Author, Claim, ClaimKind, Entity, EntityKind, Message, MessageState,
    ProjectColor, Question, Relation, RelationKind, Retraction, RetractionTarget,
};
use ibid_core::ports::{Repos, SearchMode, Store, StoreError, StructureBatch};
use ibid_core::testing::{repos_contract, store_contract};
use ibid_store_sqlite::SqliteStore;
use pollster::block_on;
use std::cell::Cell;
use std::path::Path;
use std::time::Instant;

fn t(s: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(s).unwrap().to_utc()
}

fn msg(s: &SqliteStore, text: &str, sent: &str, attachments: Vec<AttachmentRef>) -> Message {
    Message {
        id: MessageId::new(t(sent)),
        device: s.device(),
        text: text.into(),
        sent_at: t(sent),
        attachments,
    }
}

fn claim(s: &SqliteStore, m: &Message, text: &str, entities: Vec<EntityId>) -> Claim {
    Claim {
        id: ClaimId::new(m.sent_at),
        device: s.device(),
        message: m.id,
        kind: ClaimKind::Task,
        text: text.into(),
        entities,
        created_at: m.sent_at,
        due: Some(chrono::NaiveDate::from_ymd_opt(2026, 12, 19).unwrap()),
        author: Author::Model {
            provider: "claude".into(),
            model: "sonnet".into(),
        },
        pending_on: None,
    }
}

fn batch(m: &Message, claims: Vec<Claim>) -> StructureBatch {
    StructureBatch {
        message: m.id,
        claims,
        new_entities: vec![],
        relations: vec![],
        question: None,
        retractions: vec![],
        answers: None,
        next: MessageState::Structured,
        at: m.sent_at,
    }
}

fn png(sha256: &str) -> AttachmentRef {
    AttachmentRef {
        sha256: sha256.into(),
        mime: "image/png".into(),
    }
}

fn files_in(dir: &Path) -> usize {
    std::fs::read_dir(dir).map_or(0, |d| d.count())
}

#[test]
fn sqlite_in_memory_passes_contract() {
    store_contract(|| SqliteStore::in_memory().unwrap());
}

#[test]
fn sqlite_store_passes_contract() {
    let dir = tempfile::tempdir().unwrap();
    let n = Cell::new(0);
    store_contract(|| {
        n.set(n.get() + 1);
        SqliteStore::open(&dir.path().join(format!("caso-{}.db", n.get()))).unwrap()
    });
}

#[test]
fn sqlite_store_is_send_and_sync() {
    fn check<T: Send + Sync>() {}
    check::<SqliteStore>();
}

#[test]
fn reopening_keeps_everything_and_the_same_device() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ibid.db");
    let bytes = b"\x89PNG imagem da migra\xc3\xa7\xc3\xa3o".to_vec();
    let a = png("a1b2c3");
    let (device, m, c, q, r, notas, nota) = block_on(async {
        let s = SqliteStore::open(&path).unwrap();
        let m = msg(&s, "ação não é só", "2026-12-18T14:02:00Z", vec![a.clone()]);
        s.add_message(&m, &[(a.clone(), bytes.clone())])
            .await
            .unwrap();
        let notas = Entity {
            id: EntityId::new(t("2026-12-18T14:00:00Z")),
            kind: EntityKind::Project,
            name: "Migração".into(),
        };
        let nota = Entity {
            id: EntityId::new(t("2026-12-18T14:00:01Z")),
            kind: EntityKind::Project,
            name: "migra".into(),
        };
        s.add_entity(&nota).await.unwrap();
        let c = claim(
            &s,
            &m,
            "Decidir a migração do banco",
            vec![notas.id, nota.id],
        );
        let q = Question {
            id: QuestionId::new(m.sent_at),
            message: m.id,
            text: "qual ação?".into(),
            options: vec!["não é só".into(), "migração".into()],
        };
        let mut b = batch(&m, vec![c.clone()]);
        b.new_entities = vec![notas.clone()];
        b.question = Some(q.clone());
        s.commit_batch(&b).await.unwrap();
        s.merge_entities(nota.id, notas.id, t("2026-12-18T14:03:00Z"))
            .await
            .unwrap();
        s.set_message_state(
            m.id,
            MessageState::AwaitingAnswer,
            t("2026-12-18T14:03:00Z"),
        )
        .await
        .unwrap();
        s.set_setting("provider", "claude", t("2026-12-18T14:03:00Z"))
            .await
            .unwrap();
        let r = Retraction {
            id: RetractionId::new(t("2026-12-18T14:04:00Z")),
            target: RetractionTarget::Claim(c.id),
            at: t("2026-12-18T14:04:00Z"),
            author: Author::User,
        };
        s.add_retractions(std::slice::from_ref(&r)).await.unwrap();
        (s.device(), m, c, q, r, notas, nota)
    });

    block_on(async {
        let s = SqliteStore::open(&path).unwrap();
        assert_eq!(s.device(), device);
        assert_eq!(s.message(m.id).await, Ok(m.clone()));
        assert_eq!(s.attachment(&a.sha256).await, Ok(bytes));
        assert_eq!(s.claim(c.id).await, Ok(Some(c.clone())));
        assert_eq!(
            s.search_text("migracao", SearchMode::Any, 10).await,
            Ok(vec![c.clone()])
        );
        assert_eq!(s.claims_of_entity(nota.id).await, Ok(vec![c.clone()]));
        assert_eq!(
            s.entity_by_name(EntityKind::Project, "MIGRA").await,
            Ok(Some(notas.clone()))
        );
        assert_eq!(s.entities(EntityKind::Project).await, Ok(vec![notas]));
        assert_eq!(
            s.message_state(m.id).await,
            Ok(MessageState::AwaitingAnswer)
        );
        assert_eq!(s.open_questions().await, Ok(vec![q]));
        assert_eq!(s.retractions().await, Ok(vec![r]));
        assert_eq!(s.setting("provider").await, Ok(Some("claude".into())));
    });
}

#[test]
fn a_restart_resumes_waiting_messages() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ibid.db");
    let (first, second) = block_on(async {
        let s = SqliteStore::open(&path).unwrap();
        let first = msg(&s, "primeira ação", "2026-12-18T14:02:00Z", vec![]);
        let second = msg(&s, "segunda ação", "2026-12-18T14:03:00Z", vec![]);
        s.add_message(&second, &[]).await.unwrap();
        s.add_message(&first, &[]).await.unwrap();
        (first, second)
    });
    block_on(async {
        let s = SqliteStore::open(&path).unwrap();
        assert_eq!(s.oldest_waiting().await, Ok(Some(first.clone())));
        s.set_message_state(
            first.id,
            MessageState::Structured,
            t("2026-12-18T14:05:00Z"),
        )
        .await
        .unwrap();
        assert_eq!(s.oldest_waiting().await, Ok(Some(second)));
    });
}

#[test]
fn the_cause_of_a_provider_down_survives_a_restart_and_an_unknown_one_is_an_error() {
    use ibid_core::model::StructureFailure;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ibid.db");
    let causes = [
        StructureFailure::ProviderLoggedOut,
        StructureFailure::ProviderOffline,
        StructureFailure::ProviderUnavailable,
    ];
    let ids = block_on(async {
        let s = SqliteStore::open(&path).unwrap();
        let mut ids = Vec::new();
        for (i, why) in causes.into_iter().enumerate() {
            let m = msg(&s, "ação", &format!("2026-12-18T14:0{i}:00Z"), vec![]);
            s.add_message(&m, &[]).await.unwrap();
            s.set_message_state(m.id, MessageState::Unstructured(why), m.sent_at)
                .await
                .unwrap();
            ids.push(m.id);
        }
        ids
    });
    let later = block_on(async {
        let s = SqliteStore::open(&path).unwrap();
        for (id, why) in ids.iter().zip(causes) {
            assert_eq!(
                s.message_state(*id).await,
                Ok(MessageState::Unstructured(why))
            );
        }
        let m = msg(&s, "migração", "2026-12-18T14:09:00Z", vec![]);
        s.add_message(&m, &[]).await.unwrap();
        m.id
    });
    // A cause this version does not know (written by a newer one) is a database error, not a
    // panic nor another cause: it is what an old version does with the new causes.
    let c = rusqlite::Connection::open(&path).unwrap();
    c.execute(
        "INSERT INTO message_status (message_id, device_id, state, at) \
         SELECT id, device_id, '{\"Unstructured\":\"ProviderNaLua\"}', sent_at FROM messages WHERE id = ?1",
        [later.0],
    )
    .unwrap();
    drop(c);
    block_on(async {
        let s = SqliteStore::open(&path).unwrap();
        assert!(matches!(
            s.message_state(later).await,
            Err(StoreError::Backend(_))
        ));
        assert_eq!(
            s.message_state(ids[0]).await,
            Ok(MessageState::Unstructured(causes[0]))
        );
    });
}

#[test]
fn identical_images_are_stored_once() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ibid.db");
    let s = SqliteStore::open(&path).unwrap();
    let a = png("ab12");
    block_on(async {
        for sent in ["2026-12-18T14:02:00Z", "2026-12-18T14:03:00Z"] {
            let m = msg(&s, "mesma imagem", sent, vec![a.clone()]);
            s.add_message(&m, &[(a.clone(), vec![1, 2, 3])])
                .await
                .unwrap();
        }
    });
    assert_eq!(files_in(&dir.path().join("ibid.db.files")), 1);
}

#[test]
fn purge_removes_the_orphaned_file_from_disk() {
    let dir = tempfile::tempdir().unwrap();
    let s = SqliteStore::open(&dir.path().join("ibid.db")).unwrap();
    let files = dir.path().join("ibid.db.files");
    block_on(async {
        let m = msg(&s, "ação", "2026-12-18T14:02:00Z", vec![png("ab12")]);
        s.add_message(&m, &[(png("ab12"), vec![1])]).await.unwrap();
        assert_eq!(files_in(&files), 1);
        let at = t("2026-12-18T15:00:00Z");
        assert_eq!(s.purge_message(m.id, at).await, Ok(vec!["ab12".into()]));
    });
    assert_eq!(files_in(&files), 0);
}

#[test]
fn an_attachment_name_cannot_leave_the_files_folder() {
    let dir = tempfile::tempdir().unwrap();
    let s = SqliteStore::open(&dir.path().join("ibid.db")).unwrap();
    block_on(async {
        let evil = png("../fora");
        let m = msg(&s, "ação", "2026-12-18T14:02:00Z", vec![evil.clone()]);
        assert!(matches!(
            s.add_message(&m, &[(evil, vec![1])]).await,
            Err(StoreError::Backend(_))
        ));
        assert_eq!(s.message(m.id).await, Err(StoreError::NotFound));
        assert_eq!(s.attachment("../ibid.db").await, Err(StoreError::NotFound));
    });
    assert!(!dir.path().join("fora").exists());
}

#[test]
fn fts_syntax_in_the_query_is_never_an_error() {
    let s = SqliteStore::in_memory().unwrap();
    block_on(async {
        let m = msg(&s, "ação", "2026-12-18T14:02:00Z", vec![]);
        s.add_message(&m, &[]).await.unwrap();
        let c = claim(&s, &m, "não é só NEAR a migração AND o banco", vec![]);
        s.commit_batch(&batch(&m, vec![c.clone()])).await.unwrap();
        for q in [
            "\"",
            "*",
            "-",
            "(",
            ":",
            "NEAR",
            "AND",
            "NEAR(a b)",
            "\"não",
            "migra*",
            "-banco",
            "col:ação",
            "a AND (b",
            "NOT",
            "^",
            "''",
            "\u{301}",
            "\u{93F}",
            "\u{345}x",
        ] {
            assert!(s.search_text(q, SearchMode::Any, 10).await.is_ok(), "{q:?}");
        }
        assert_eq!(
            s.search_text("NEAR", SearchMode::Any, 10).await,
            Ok(vec![c.clone()])
        );
        assert_eq!(
            s.search_text("col:migração", SearchMode::Any, 10).await,
            Ok(vec![c])
        );
    });
}

#[test]
fn a_failed_commit_batch_leaves_the_file_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ibid.db");
    let m = block_on(async {
        let s = SqliteStore::open(&path).unwrap();
        let m = msg(&s, "migração", "2026-12-18T14:02:00Z", vec![]);
        s.add_message(&m, &[]).await.unwrap();
        let topic = Entity {
            id: EntityId::new(t("2026-12-18T14:00:00Z")),
            kind: EntityKind::Topic,
            name: "banco".into(),
        };
        let mut b = batch(
            &m,
            vec![claim(
                &s,
                &m,
                "migração",
                vec![topic.id, EntityId::new(t("2026-12-18T13:00:00Z"))],
            )],
        );
        b.new_entities = vec![topic];
        b.question = Some(Question {
            id: QuestionId::new(m.sent_at),
            message: m.id,
            text: "qual?".into(),
            options: vec![],
        });
        assert_eq!(s.commit_batch(&b).await, Err(StoreError::NotFound));
        m
    });
    block_on(async {
        let s = SqliteStore::open(&path).unwrap();
        assert_eq!(s.claims_of_message(m.id).await, Ok(vec![]));
        assert_eq!(s.entities(EntityKind::Topic).await, Ok(vec![]));
        assert_eq!(s.questions_of_message(m.id).await, Ok(vec![]));
        assert_eq!(
            s.search_text("migração", SearchMode::Any, 10).await,
            Ok(vec![])
        );
    });
}

#[test]
fn opening_a_corrupt_file_is_an_error_not_a_panic() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ibid.db");
    let garbage: Vec<u8> = (0..4096u32).map(|i| (i * 7919 % 251) as u8).collect();
    std::fs::write(&path, &garbage).unwrap();
    assert!(matches!(
        SqliteStore::open(&path),
        Err(StoreError::NotADatabase)
    ));
    assert_eq!(std::fs::read(&path).unwrap(), garbage);
}

#[test]
fn opening_a_small_text_file_leaves_it_untouched() {
    let dir = tempfile::tempdir().unwrap();
    for bytes in [&b"x"[..], b"SQLite format 3"] {
        let path = dir.path().join("a.txt");
        std::fs::write(&path, bytes).unwrap();
        assert!(matches!(
            SqliteStore::open(&path),
            Err(StoreError::NotADatabase)
        ));
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
        assert!(!dir.path().join("a.txt-wal").exists());
    }
}

#[test]
fn opening_another_applications_database_leaves_it_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("outro.db");
    {
        let c = rusqlite::Connection::open(&path).unwrap();
        c.execute_batch("CREATE TABLE contatos (nome TEXT); INSERT INTO contatos VALUES ('João');")
            .unwrap();
    }
    let before = std::fs::read(&path).unwrap();
    assert!(matches!(
        SqliteStore::open(&path),
        Err(StoreError::NotADatabase)
    ));
    assert_eq!(std::fs::read(&path).unwrap(), before);
    assert!(!dir.path().join("outro.db.files").exists());
}

#[test]
fn opening_a_database_that_only_has_a_view_leaves_it_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("vista.db");
    {
        let c = rusqlite::Connection::open(&path).unwrap();
        c.execute_batch("CREATE VIEW numeros AS SELECT 1 AS n;")
            .unwrap();
    }
    let before = std::fs::read(&path).unwrap();
    assert!(matches!(
        SqliteStore::open(&path),
        Err(StoreError::NotADatabase)
    ));
    assert_eq!(std::fs::read(&path).unwrap(), before);
}

#[test]
fn opening_a_database_without_tables_initializes_it() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("novo.db");
    drop(rusqlite::Connection::open(&path).unwrap());
    assert!(SqliteStore::open(&path).is_ok());
    // Reopening an ibid database keeps working.
    assert!(SqliteStore::open(&path).is_ok());
}

#[test]
fn opening_an_empty_file_creates_the_database() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ibid.db");
    std::fs::write(&path, b"").unwrap();
    assert!(SqliteStore::open(&path).is_ok());
}

#[test]
fn opening_a_newer_schema_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ibid.db");
    drop(SqliteStore::open(&path).unwrap());
    rusqlite::Connection::open(&path)
        .unwrap()
        .pragma_update(None, "user_version", 99)
        .unwrap();
    assert_eq!(
        SqliteStore::open(&path).err(),
        Some(StoreError::NewerVersion {
            found: 99,
            supported: 9
        })
    );
}

#[test]
#[ignore = "performance; run with --ignored"]
fn ten_thousand_claims_search_under_50_ms() {
    let dir = tempfile::tempdir().unwrap();
    let s = SqliteStore::open(&dir.path().join("ibid.db")).unwrap();
    block_on(async {
        let base = t("2026-12-18T00:00:00Z");
        for i in 0..1000i64 {
            let sent = base + chrono::Duration::seconds(i);
            let m = Message {
                id: MessageId::new(sent),
                device: s.device(),
                text: format!("mensagem {i}"),
                sent_at: sent,
                attachments: vec![],
            };
            s.add_message(&m, &[]).await.unwrap();
            let claims = (0..10)
                .map(|j| Claim {
                    id: ClaimId::new(sent),
                    text: format!("ação {i} da migração número {j} não é só"),
                    ..claim(&s, &m, "", vec![])
                })
                .collect();
            s.commit_batch(&batch(&m, claims)).await.unwrap();
        }
        let start = Instant::now();
        let found = s
            .search_text("migracao 42", SearchMode::Any, 50)
            .await
            .unwrap();
        let took = start.elapsed();
        assert_eq!(found.len(), 50);
        assert!(took.as_millis() < 50, "{took:?}");
    });
}

#[test]
#[ignore = "performance; run with --ignored --nocapture"]
fn the_sidebar_of_300_projects_with_items_retractions_and_100_merges() {
    let dir = tempfile::tempdir().unwrap();
    let s = SqliteStore::open(&dir.path().join("ibid.db")).unwrap();
    block_on(async {
        let base = t("2026-12-18T00:00:00Z");
        let mut ids = vec![];
        for i in 0..400i64 {
            let e = Entity {
                id: EntityId::new(base + chrono::Duration::seconds(i)),
                kind: EntityKind::Project,
                name: format!("migração {i}"),
            };
            s.add_entity(&e).await.unwrap();
            let c = ProjectColor::ALL[i as usize % ProjectColor::ALL.len()];
            s.set_project_color(e.id, c, base).await.unwrap();
            ids.push(e.id);
        }
        // Ten tasks per project (the merged ones too), and about a thousand of them undone.
        let mut retractions = vec![];
        for (i, &p) in ids.iter().enumerate() {
            let sent = base + chrono::Duration::minutes(10 + i as i64);
            let m = Message {
                id: MessageId::new(sent),
                device: s.device(),
                text: format!("tarefas da migração {i}"),
                sent_at: sent,
                attachments: vec![],
            };
            s.add_message(&m, &[]).await.unwrap();
            let claims: Vec<Claim> = (0..10)
                .map(|j| Claim {
                    id: ClaimId::new(sent),
                    ..claim(&s, &m, &format!("ação {j} não é só"), vec![p])
                })
                .collect();
            for c in claims.iter().take(if i < 100 { 10 } else { 0 }) {
                retractions.push(Retraction {
                    id: RetractionId::new(sent),
                    target: RetractionTarget::Claim(c.id),
                    at: sent,
                    author: Author::User,
                });
            }
            s.commit_batch(&batch(&m, claims)).await.unwrap();
        }
        s.add_retractions(&retractions).await.unwrap();
        for i in 0..100 {
            s.merge_entities(ids[300 + i], ids[i], base).await.unwrap();
        }
        let start = Instant::now();
        let (_, rows) = ibid_core::usecases::sidebar(&s).await.unwrap();
        let took = start.elapsed();
        assert_eq!(rows.len(), 300);
        assert_eq!(rows.iter().map(|r| r.open).sum::<usize>(), 3000);
        println!(
            "sidebar of 300 projects, 4 000 items, 1 000 retractions and 100 merges: {took:?}"
        );
        // Debug build: reading the retractions once per project took 3.4 s here; once per sidebar,
        // 0.48 s.
        assert!(took.as_millis() < 1000, "{took:?}");
    });
}

/// Bytes of the database, the -wal, the -shm and every file in the attachments folder.
fn disk_bytes(db: &Path) -> Vec<(String, Vec<u8>)> {
    let mut out = vec![];
    for suffix in ["", "-wal", "-shm"] {
        let p = format!("{}{suffix}", db.display());
        if let Ok(b) = std::fs::read(&p) {
            out.push((p, b));
        }
    }
    let files = format!("{}.files", db.display());
    for e in std::fs::read_dir(&files).into_iter().flatten().flatten() {
        out.push((
            e.path().display().to_string(),
            std::fs::read(e.path()).unwrap(),
        ));
    }
    out
}

fn assert_no_trace(db: &Path, markers: &[&str], when: &str) {
    for (file, bytes) in disk_bytes(db) {
        for m in markers {
            let found = bytes.windows(m.len()).any(|w| w == m.as_bytes());
            assert!(!found, "{when}: {m:?} is still in {file}");
        }
    }
}

#[test]
fn a_purged_message_leaves_no_trace_on_disk() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ibid.db");
    // Unique markers: the accented text and the form FTS stores (unaccented, lowercase), plus
    // a piece of the end of each term (FTS compresses prefixes).
    let markers = [
        "Xilofônicoqz",
        "xilofonicoqz",
        "fonicoqz",
        "Wumbração",
        "wumbracao",
        "mbracao",
        "Yggdrásilmensagem",
        "ANEXO-MARCA-9137",
        "marcasha9137",
        "Quetzalbina",
        "quetzalbina",
    ];
    let s = SqliteStore::open(&path).unwrap();
    let gone = block_on(async {
        // Pedrinho stays (cited by another message) and was merged into Quetzalbina, who goes
        // away: the merge is redone without leaving her name in the file.
        let pedrinho = Entity {
            id: EntityId::new(t("2026-12-18T14:00:00Z")),
            kind: EntityKind::Person,
            name: "Pedrinho".into(),
        };
        s.add_entity(&pedrinho).await.unwrap();
        let keep = msg(&s, "banco novo", "2026-12-18T14:01:00Z", vec![]);
        s.add_message(&keep, &[]).await.unwrap();
        s.commit_batch(&batch(
            &keep,
            vec![claim(&s, &keep, "banco novo", vec![pedrinho.id])],
        ))
        .await
        .unwrap();
        let a = png("marcasha9137");
        let m = msg(
            &s,
            "Yggdrásilmensagem não é só",
            "2026-12-18T14:02:00Z",
            vec![a.clone()],
        );
        s.add_message(&m, &[(a, b"ANEXO-MARCA-9137".to_vec())])
            .await
            .unwrap();
        let person = Entity {
            id: EntityId::new(t("2026-12-18T14:00:00Z")),
            kind: EntityKind::Person,
            name: "Quetzalbina".into(),
        };
        let c = claim(&s, &m, "Xilofônicoqz da Wumbração", vec![person.id]);
        let mut b = batch(&m, vec![c]);
        b.new_entities = vec![person.clone()];
        s.commit_batch(&b).await.unwrap();
        s.merge_entities(pedrinho.id, person.id, t("2026-12-18T14:02:30Z"))
            .await
            .unwrap();
        s.set_message_state(m.id, MessageState::Structured, t("2026-12-18T14:03:00Z"))
            .await
            .unwrap();
        // Before deleting, the markers are on disk: the test does not pass vacuously.
        for marker in markers {
            let on_disk = disk_bytes(&path)
                .iter()
                .any(|(_, b)| b.windows(marker.len()).any(|w| w == marker.as_bytes()));
            assert!(on_disk, "{marker:?} never even reached the disk");
        }
        s.purge_message(m.id, t("2026-12-18T15:00:00Z"))
            .await
            .unwrap();
        assert_eq!(
            s.search_text("xilofonicoqz", SearchMode::Any, 10).await,
            Ok(vec![])
        );
        assert_eq!(s.entities(EntityKind::Person).await.map(|v| v.len()), Ok(1));
        m.id
    });
    assert_no_trace(&path, &markers, "open");
    drop(s);
    assert_no_trace(&path, &markers, "closed");
    let s = SqliteStore::open(&path).unwrap();
    assert_eq!(block_on(s.message(gone)), Err(StoreError::NotFound));
    assert_no_trace(&path, &markers, "reopened");
}

#[test]
fn opening_sweeps_files_without_a_row() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ibid.db");
    let files = dir.path().join("ibid.db.files");
    let s = SqliteStore::open(&path).unwrap();
    block_on(async {
        let m = msg(&s, "ação", "2026-12-18T14:02:00Z", vec![png("vivo")]);
        s.add_message(&m, &[(png("vivo"), vec![1])]).await.unwrap();
    });
    // An add_message that fails after writing the file: the transaction rolls back, the file stays.
    let raw = rusqlite::Connection::open(&path).unwrap();
    raw.execute_batch(
        "CREATE TRIGGER falha BEFORE INSERT ON message_attachments \
         BEGIN SELECT RAISE(ABORT, 'falha'); END;",
    )
    .unwrap();
    block_on(async {
        let m = msg(&s, "não é só", "2026-12-18T14:03:00Z", vec![png("falhou")]);
        assert!(
            s.add_message(&m, &[(png("falhou"), vec![2])])
                .await
                .is_err()
        );
    });
    raw.execute_batch("DROP TRIGGER falha").unwrap();
    drop(raw);
    drop(s);
    assert!(files.join("falhou").exists());
    // Crash between the cleanup commit and the unlink; and a forgotten temporary.
    std::fs::write(files.join("orfao"), b"x").unwrap();
    std::fs::write(files.join(".tmp-1-2"), b"x").unwrap();

    let s = SqliteStore::open(&path).unwrap();
    let mut left: Vec<String> = std::fs::read_dir(&files)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    left.sort();
    assert_eq!(left, ["vivo"]);
    assert_eq!(block_on(s.attachment("vivo")), Ok(vec![1]));
}

#[test]
fn a_missing_file_reads_as_not_found_and_re_adding_heals_it() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ibid.db");
    let s = SqliteStore::open(&path).unwrap();
    block_on(async {
        let m = msg(&s, "ação", "2026-12-18T14:02:00Z", vec![png("ab12")]);
        s.add_message(&m, &[(png("ab12"), vec![7])]).await.unwrap();
        std::fs::remove_file(dir.path().join("ibid.db.files/ab12")).unwrap();
        assert_eq!(s.attachment("ab12").await, Err(StoreError::NotFound));
        let again = msg(&s, "não é só", "2026-12-18T14:03:00Z", vec![png("ab12")]);
        s.add_message(&again, &[(png("ab12"), vec![7])])
            .await
            .unwrap();
        assert_eq!(s.attachment("ab12").await, Ok(vec![7]));
    });
}

#[test]
fn purge_then_re_add_keeps_the_image() {
    let dir = tempfile::tempdir().unwrap();
    let s = SqliteStore::open(&dir.path().join("ibid.db")).unwrap();
    block_on(async {
        let m = msg(&s, "ação", "2026-12-18T14:02:00Z", vec![png("ab12")]);
        s.add_message(&m, &[(png("ab12"), vec![7])]).await.unwrap();
        s.purge_message(m.id, t("2026-12-18T15:00:00Z"))
            .await
            .unwrap();
        let again = msg(&s, "não é só", "2026-12-18T14:03:00Z", vec![png("ab12")]);
        s.add_message(&again, &[(png("ab12"), vec![7])])
            .await
            .unwrap();
        assert_eq!(s.attachment("ab12").await, Ok(vec![7]));
    });
}

#[test]
fn relations_touching_takes_forty_thousand_ids() {
    let s = SqliteStore::in_memory().unwrap();
    block_on(async {
        let m = msg(&s, "migração", "2026-12-18T14:02:00Z", vec![]);
        s.add_message(&m, &[]).await.unwrap();
        let a = claim(&s, &m, "ação", vec![]);
        let b = Claim {
            id: ClaimId::new(t("2026-12-18T14:02:01Z")),
            ..claim(&s, &m, "não é só", vec![])
        };
        let r = Relation {
            id: RelationId::new(m.sent_at),
            kind: RelationKind::Relates,
            from: a.id,
            to: b.id,
            message: m.id,
            created_at: m.sent_at,
        };
        let mut bt = batch(&m, vec![a.clone(), b.clone()]);
        bt.relations = vec![r.clone()];
        s.commit_batch(&bt).await.unwrap();
        let mut ids: Vec<ClaimId> = (0..40_000)
            .map(|_| ClaimId::new(t("2026-12-18T13:00:00Z")))
            .collect();
        ids.push(b.id);
        ids.insert(20_000, a.id);
        assert_eq!(s.relations_touching(&ids).await, Ok(vec![r]));
    });
}

#[test]
fn a_commit_batch_failing_after_inserts_leaves_nothing_after_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ibid.db");
    let m = block_on(async {
        let s = SqliteStore::open(&path).unwrap();
        let m = msg(&s, "migração", "2026-12-18T14:02:00Z", vec![]);
        s.add_message(&m, &[]).await.unwrap();
        let topic = Entity {
            id: EntityId::new(t("2026-12-18T14:00:00Z")),
            kind: EntityKind::Topic,
            name: "banco".into(),
        };
        let first = claim(&s, &m, "migração do banco", vec![topic.id]);
        let twin = Claim {
            text: "ação repetida".into(),
            ..first.clone()
        };
        let mut b = batch(&m, vec![first, twin]);
        b.new_entities = vec![topic];
        assert_eq!(s.commit_batch(&b).await, Err(StoreError::Conflict));
        m
    });
    block_on(async {
        let s = SqliteStore::open(&path).unwrap();
        assert_eq!(s.claims_of_message(m.id).await, Ok(vec![]));
        assert_eq!(s.entities(EntityKind::Topic).await, Ok(vec![]));
        assert_eq!(
            s.search_text("migração", SearchMode::Any, 10).await,
            Ok(vec![])
        );
    });
}

#[test]
fn eight_threads_open_a_fresh_file_at_once() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ibid.db");
    let devices: Vec<_> = std::thread::scope(|sc| {
        let hs: Vec<_> = (0..8)
            .map(|_| sc.spawn(|| SqliteStore::open(&path).map(|s| s.device())))
            .collect();
        hs.into_iter().map(|h| h.join().unwrap()).collect()
    });
    let first = devices[0].clone().unwrap();
    for d in devices {
        assert_eq!(d, Ok(first));
    }
}

#[test]
fn a_reader_does_not_stall_purge_and_the_owed_checkpoint_runs_later() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ibid.db");
    let markers = ["Zorbatrônico", "zorbatronico"];
    let s = SqliteStore::open(&path).unwrap();
    let m = block_on(async {
        let m = msg(&s, "Zorbatrônico", "2026-12-18T14:02:00Z", vec![]);
        s.add_message(&m, &[]).await.unwrap();
        s.commit_batch(&batch(&m, vec![claim(&s, &m, "Zorbatrônico", vec![])]))
            .await
            .unwrap();
        m
    });
    // Another connection in the middle of a read: the checkpoint cannot truncate the -wal.
    let reader = rusqlite::Connection::open(&path).unwrap();
    reader.execute_batch("BEGIN").unwrap();
    let _: i64 = reader
        .query_row("SELECT count(*) FROM messages", [], |r| r.get(0))
        .unwrap();
    let start = Instant::now();
    block_on(s.purge_message(m.id, t("2026-12-18T15:00:00Z"))).unwrap();
    let took = start.elapsed();
    assert!(took.as_millis() < 1000, "purge took {took:?}");
    reader.execute_batch("COMMIT").unwrap();
    drop(reader);
    // The next write, after the minimum 1 s interval between attempts, pays the owed
    // checkpoint.
    std::thread::sleep(std::time::Duration::from_millis(1100));
    block_on(s.set_setting("tema", "escuro", t("2026-12-18T15:01:00Z"))).unwrap();
    assert_no_trace(&path, &markers, "after the next write");
}

#[test]
fn claims_of_entity_follows_more_than_five_hundred_merges() {
    let s = SqliteStore::in_memory().unwrap();
    block_on(async {
        let target = Entity {
            id: EntityId::new(t("2026-12-18T14:00:00Z")),
            kind: EntityKind::Topic,
            name: "migração".into(),
        };
        s.add_entity(&target).await.unwrap();
        let m = msg(&s, "ação", "2026-12-18T14:02:00Z", vec![]);
        s.add_message(&m, &[]).await.unwrap();
        let mut claims = vec![];
        for i in 0..600 {
            let e = Entity {
                id: EntityId::new(t("2026-12-18T14:00:00Z")),
                kind: EntityKind::Topic,
                name: format!("migração {i}"),
            };
            s.add_entity(&e).await.unwrap();
            s.merge_entities(e.id, target.id, t("2026-12-18T14:01:00Z"))
                .await
                .unwrap();
            if i % 100 == 99 {
                claims.push(Claim {
                    id: ClaimId::new(m.sent_at),
                    ..claim(&s, &m, &format!("ação {i}"), vec![e.id])
                });
            }
        }
        s.commit_batch(&batch(&m, claims.clone())).await.unwrap();
        assert_eq!(s.claims_of_entity(target.id).await, Ok(claims));
    });
}

/// Purge with an open reader: the checkpoint stays owed. Returns the path and the markers.
fn owed_purge(dir: &Path) -> (std::path::PathBuf, SqliteStore, rusqlite::Connection) {
    let path = dir.join("ibid.db");
    let s = SqliteStore::open(&path).unwrap();
    block_on(async {
        let m = msg(&s, "Zorbatrônico", "2026-12-18T14:02:00Z", vec![]);
        s.add_message(&m, &[]).await.unwrap();
        s.commit_batch(&batch(&m, vec![claim(&s, &m, "Zorbatrônico", vec![])]))
            .await
            .unwrap();
        let reader = rusqlite::Connection::open(&path).unwrap();
        reader.execute_batch("BEGIN").unwrap();
        let _: i64 = reader
            .query_row("SELECT count(*) FROM messages", [], |r| r.get(0))
            .unwrap();
        s.purge_message(m.id, t("2026-12-18T15:00:00Z"))
            .await
            .unwrap();
        (path, s, reader)
    })
}

#[test]
fn opening_with_a_reader_present_does_not_stall() {
    let dir = tempfile::tempdir().unwrap();
    let (path, _s, _reader) = owed_purge(dir.path());
    let start = Instant::now();
    let other = SqliteStore::open(&path).unwrap();
    let took = start.elapsed();
    assert!(took.as_millis() < 1000, "open took {took:?}");
    drop(other);
}

#[test]
fn a_crash_with_a_checkpoint_owed_is_settled_at_the_next_open() {
    let dir = tempfile::tempdir().unwrap();
    let (path, s, reader) = owed_purge(dir.path());
    reader.execute_batch("COMMIT").unwrap();
    drop(reader);
    // Crash: the store does not close (closing would make SQLite clean the -wal by itself).
    std::mem::forget(s);
    let wal = std::fs::read(format!("{}-wal", path.display())).unwrap();
    assert!(
        wal.windows(12)
            .any(|w| w == "Zorbatrônico".as_bytes()[..12].as_ref()),
        "the marker should have been in the -wal before reopening"
    );
    let _s = SqliteStore::open(&path).unwrap();
    assert_no_trace(
        &path,
        &["Zorbatrônico", "zorbatronico"],
        "reopened after a crash",
    );
}

#[test]
fn an_owed_checkpoint_is_tried_at_most_once_per_second() {
    let dir = tempfile::tempdir().unwrap();
    let (_path, s, _reader) = owed_purge(dir.path());
    let start = Instant::now();
    for i in 0..10 {
        block_on(s.set_setting("tema", &format!("tom {i}"), t("2026-12-18T15:01:00Z"))).unwrap();
    }
    let took = start.elapsed();
    assert!(took.as_millis() < 500, "10 writes took {took:?}");
}

#[test]
fn repos_contract_on_sqlite() {
    repos_contract::run(|| SqliteStore::in_memory().unwrap());
    let dir = tempfile::tempdir().unwrap();
    let n = Cell::new(0);
    repos_contract::run(|| {
        n.set(n.get() + 1);
        SqliteStore::open(&dir.path().join(format!("repos-{}.db", n.get()))).unwrap()
    });
}

fn repo(s: &str) -> RepoRef {
    s.parse().unwrap()
}

/// Database as version 1 left it: only `schema.sql`, `user_version = 1`, one message and one
/// project. Returns the ids of the two.
fn v1_database(path: &Path) -> (MessageId, EntityId) {
    let sent = t("2026-12-18T14:00:00Z");
    let (device, m, p) = (
        ibid_core::ids::DeviceId::new(sent),
        MessageId::new(sent),
        EntityId::new(sent),
    );
    let c = rusqlite::Connection::open(path).unwrap();
    c.execute_batch(include_str!("../src/schema.sql")).unwrap();
    c.execute("INSERT INTO device (id) VALUES (?1)", [device.0])
        .unwrap();
    c.execute(
        "INSERT INTO messages (id, device_id, text, sent_at) VALUES (?1, ?2, ?3, ?4)",
        rusqlite::params![
            m.0,
            device.0,
            "migração não é só ação",
            "2026-12-18T14:00:00.000000000Z"
        ],
    )
    .unwrap();
    c.execute(
        "INSERT INTO entities (id, device_id, kind, name, name_key) \
         VALUES (?1, ?2, 'project', 'Migração', 'migração')",
        rusqlite::params![p.0, device.0],
    )
    .unwrap();
    c.pragma_update(None, "user_version", 1).unwrap();
    (m, p)
}

fn user_version(path: &Path) -> i64 {
    rusqlite::Connection::open(path)
        .unwrap()
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .unwrap()
}

#[test]
fn a_v1_database_is_migrated_and_keeps_its_data() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ibid.db");
    let (m, p) = v1_database(&path);
    let s = SqliteStore::open(&path).unwrap();
    assert_eq!(user_version(&path), 9);
    block_on(async {
        assert_eq!(s.message(m).await.unwrap().text, "migração não é só ação");
        assert_eq!(s.entity(p).await.unwrap().unwrap().name, "Migração");
        s.set_repo_link(p, &repo("acme/site"), true, t("2026-12-18T15:00:00Z"))
            .await
            .unwrap();
        assert_eq!(
            s.repos_of_project(p).await.unwrap(),
            vec![repo("acme/site")]
        );
    });
    drop(s);
    // Reopening the already-migrated database does not migrate again.
    let s = SqliteStore::open(&path).unwrap();
    assert_eq!(
        block_on(s.repos_of_project(p)).unwrap(),
        vec![repo("acme/site")]
    );
}

#[test]
fn a_v10_database_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ibid.db");
    drop(SqliteStore::open(&path).unwrap());
    rusqlite::Connection::open(&path)
        .unwrap()
        .pragma_update(None, "user_version", 10)
        .unwrap();
    let before = std::fs::read(&path).unwrap();
    assert_eq!(
        SqliteStore::open(&path).err(),
        Some(StoreError::NewerVersion {
            found: 10,
            supported: 9
        })
    );
    assert_eq!(std::fs::read(&path).unwrap(), before);
}

#[test]
fn a_v5_database_gets_read_caps_and_keeps_its_cache() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ibid.db");
    let _ = v1_database(&path);
    {
        let c = rusqlite::Connection::open(&path).unwrap();
        for m in [
            include_str!("../src/migrations/002_github.sql"),
            include_str!("../src/migrations/003_project_colors.sql"),
            include_str!("../src/migrations/004_project_names.sql"),
            include_str!("../src/migrations/005_project_exclusions.sql"),
        ] {
            c.execute_batch(m).unwrap();
        }
        c.execute(
            "INSERT INTO host_read (repo, at) VALUES ('acme/site', '2026-12-18T14:00:00.000000000Z')",
            [],
        )
        .unwrap();
        c.pragma_update(None, "user_version", 5).unwrap();
    }
    let s = SqliteStore::open(&path).unwrap();
    assert_eq!(user_version(&path), 9);
    assert_eq!(
        block_on(s.last_read(&repo("acme/site"))).unwrap(),
        Some(t("2026-12-18T14:00:00Z"))
    );
    assert_eq!(block_on(s.read_cap(&repo("acme/site"))).unwrap(), None);
    let cap = ibid_core::host::Capped { open: Some(412) };
    block_on(s.set_read_cap(&repo("acme/site"), Some(cap))).unwrap();
    drop(s);
    let s = SqliteStore::open(&path).unwrap();
    assert_eq!(block_on(s.read_cap(&repo("acme/site"))).unwrap(), Some(cap));
}

#[test]
fn a_v6_database_gets_the_words_of_its_cached_titles_and_the_retraction_index() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ibid.db");
    let _ = v1_database(&path);
    {
        let c = rusqlite::Connection::open(&path).unwrap();
        for m in [
            include_str!("../src/migrations/002_github.sql"),
            include_str!("../src/migrations/003_project_colors.sql"),
            include_str!("../src/migrations/004_project_names.sql"),
            include_str!("../src/migrations/005_project_exclusions.sql"),
            include_str!("../src/migrations/006_host_caps.sql"),
        ] {
            c.execute_batch(m).unwrap();
        }
        for (n, title, state) in [
            (1, "Migração do servidor quebrou", "open"),
            (2, "Ação de exportar some", "open"),
            (3, "Migração antiga", "closed"),
        ] {
            c.execute(
                "INSERT INTO host_item (repo, number, kind, title, state, url, updated_at) \
                 VALUES ('acme/site', ?1, 'issue', ?2, ?3, 'https://github.com/acme/site/issues/1', \
                 '2026-12-18T14:00:00.000000000Z')",
                rusqlite::params![n, title, state],
            )
            .unwrap();
        }
        c.pragma_update(None, "user_version", 6).unwrap();
    }
    let words: std::collections::HashSet<String> = ibid_core::host::title_words("a migração");
    for _ in 0..2 {
        // Opening again changes nothing.
        let s = SqliteStore::open(&path).unwrap();
        assert_eq!(user_version(&path), 9);
        let (top, stats) =
            block_on(s.host_items_sharing(&[repo("acme/site")], &words, 10)).unwrap();
        let numbers: Vec<u64> = top.iter().map(|i| i.at.number).collect();
        assert_eq!(numbers, [1], "only the open title with the word");
        assert_eq!(stats.items, 3);
        assert_eq!(stats.titles_with.get("migracao"), Some(&2));
    }
    let c = rusqlite::Connection::open(&path).unwrap();
    let plan: String = c
        .query_row(
            "EXPLAIN QUERY PLAN SELECT id FROM retractions WHERE target_id = x'00'",
            [],
            |r| r.get(3),
        )
        .unwrap();
    assert!(plan.contains("retractions_target"), "{plan}");
}

/// Version 8: a project page reads the first open issues and PRs of a repository from an index
/// in their order, without sorting every cached item.
#[test]
fn a_v7_database_gets_the_index_of_the_open_items_and_keeps_its_cache() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ibid.db");
    let _ = v1_database(&path);
    {
        let c = rusqlite::Connection::open(&path).unwrap();
        for m in [
            include_str!("../src/migrations/002_github.sql"),
            include_str!("../src/migrations/003_project_colors.sql"),
            include_str!("../src/migrations/004_project_names.sql"),
            include_str!("../src/migrations/005_project_exclusions.sql"),
            include_str!("../src/migrations/006_host_caps.sql"),
            include_str!("../src/migrations/007_bounded_reads.sql"),
        ] {
            c.execute_batch(m).unwrap();
        }
        for (n, title, state, at) in [
            (
                1,
                "Migração do servidor quebrou",
                "open",
                "2026-12-18T14:00:00.000000000Z",
            ),
            (
                2,
                "Ação de exportar some",
                "open",
                "2026-12-18T15:00:00.000000000Z",
            ),
            (
                3,
                "Migração antiga",
                "closed",
                "2026-12-18T16:00:00.000000000Z",
            ),
        ] {
            c.execute(
                "INSERT INTO host_item (repo, number, kind, title, state, url, updated_at) \
                 VALUES ('acme/site', ?1, 'issue', ?2, ?3, 'https://github.com/acme/site/issues/1', ?4)",
                rusqlite::params![n, title, state, at],
            )
            .unwrap();
        }
        c.pragma_update(None, "user_version", 7).unwrap();
    }
    for _ in 0..2 {
        // Opening again changes nothing.
        let s = SqliteStore::open(&path).unwrap();
        assert_eq!(user_version(&path), 9);
        let sum =
            block_on(s.host_summary(&repo("acme/site"), t("2026-12-01T00:00:00Z"), 1, 0)).unwrap();
        let open: Vec<u64> = sum.open.iter().map(|i| i.at.number).collect();
        assert_eq!((open, sum.issues, sum.prs), (vec![2], 2, 0));
    }
    let c = rusqlite::Connection::open(&path).unwrap();
    let plan: Vec<String> = c
        .prepare(
            "EXPLAIN QUERY PLAN SELECT number FROM host_item WHERE repo = 'acme/site' \
             AND state = 'open' ORDER BY updated_at DESC, number DESC LIMIT 50",
        )
        .unwrap()
        .query_map([], |r| r.get(3))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert!(
        plan.iter().any(|p| p.contains("host_item_open")),
        "{plan:?}"
    );
    assert!(!plan.iter().any(|p| p.contains("TEMP B-TREE")), "{plan:?}");
}

#[test]
fn two_opens_at_once_migrate_once() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ibid.db");
    let (_, p) = v1_database(&path);
    let devices: Vec<_> = std::thread::scope(|sc| {
        let hs: Vec<_> = (0..8)
            .map(|_| sc.spawn(|| SqliteStore::open(&path).map(|s| s.device())))
            .collect();
        hs.into_iter().map(|h| h.join().unwrap()).collect()
    });
    // A double migration would fail ("table already exists") on one of the opens.
    let first = devices[0].clone().unwrap();
    for d in devices {
        assert_eq!(d, Ok(first));
    }
    assert_eq!(user_version(&path), 9);
    let s = SqliteStore::open(&path).unwrap();
    block_on(s.set_repo_link(p, &repo("acme/site"), true, t("2026-12-18T15:00:00Z"))).unwrap();
}

#[test]
fn a_v2_database_gets_project_colors_and_keeps_its_links() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ibid.db");
    let (_, p) = v1_database(&path);
    {
        let c = rusqlite::Connection::open(&path).unwrap();
        c.execute_batch(include_str!("../src/migrations/002_github.sql"))
            .unwrap();
        c.execute(
            "INSERT INTO project_repo_log (project_id, repo, linked, at, device_id) \
             SELECT ?1, 'acme/site', 1, '2026-12-18T14:00:00.000000000Z', id FROM device",
            [p.0],
        )
        .unwrap();
        c.pragma_update(None, "user_version", 2).unwrap();
    }
    let s = SqliteStore::open(&path).unwrap();
    assert_eq!(user_version(&path), 9);
    assert_eq!(
        block_on(s.repos_of_project(p)).unwrap(),
        vec![repo("acme/site")]
    );
    assert_eq!(color_of(&s, p), ProjectColor::Default);
    block_on(s.set_project_color(p, ProjectColor::Moss, t("2026-12-18T15:00:00Z"))).unwrap();
    drop(s);
    let s = SqliteStore::open(&path).unwrap();
    assert_eq!(color_of(&s, p), ProjectColor::Moss);
}

#[test]
fn a_v3_database_gets_project_names_and_frees_a_renamed_away_name() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ibid.db");
    let (_, p) = v1_database(&path);
    {
        let c = rusqlite::Connection::open(&path).unwrap();
        c.execute_batch(include_str!("../src/migrations/002_github.sql"))
            .unwrap();
        c.execute_batch(include_str!("../src/migrations/003_project_colors.sql"))
            .unwrap();
        c.pragma_update(None, "user_version", 3).unwrap();
    }
    let s = SqliteStore::open(&path).unwrap();
    assert_eq!(user_version(&path), 9);
    block_on(s.rename_project(p, "Migração antiga", t("2026-12-18T15:00:00Z"))).unwrap();
    // The old key stays in `entities`; a new project may still take the name.
    let q = Entity {
        id: EntityId::new(t("2026-12-18T15:01:00Z")),
        kind: EntityKind::Project,
        name: "migração".into(),
    };
    block_on(s.add_entity(&q)).unwrap();
    drop(s);
    let s = SqliteStore::open(&path).unwrap();
    assert_eq!(
        block_on(s.entity_by_name(EntityKind::Project, "MIGRAÇÃO"))
            .unwrap()
            .map(|e| (e.id, e.name)),
        Some((q.id, "migração".to_owned()))
    );
    assert_eq!(
        block_on(s.entity(p)).unwrap().unwrap().name,
        "Migração antiga"
    );
}

#[test]
fn a_v4_database_gets_project_exclusions() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ibid.db");
    let (_, p) = v1_database(&path);
    {
        let c = rusqlite::Connection::open(&path).unwrap();
        for sql in [
            include_str!("../src/migrations/002_github.sql"),
            include_str!("../src/migrations/003_project_colors.sql"),
            include_str!("../src/migrations/004_project_names.sql"),
        ] {
            c.execute_batch(sql).unwrap();
        }
        c.pragma_update(None, "user_version", 4).unwrap();
    }
    let s = SqliteStore::open(&path).unwrap();
    assert_eq!(user_version(&path), 9);
    block_on(s.set_project_excluded(p, true, &[], t("2026-12-18T15:00:00Z"))).unwrap();
    drop(s);
    let s = SqliteStore::open(&path).unwrap();
    assert_eq!(
        block_on(s.excluded_projects())
            .unwrap()
            .into_iter()
            .map(|(e, at)| (e.id, at))
            .collect::<Vec<_>>(),
        [(p, t("2026-12-18T15:00:00Z"))]
    );
}

fn color_of(s: &SqliteStore, p: EntityId) -> ProjectColor {
    block_on(s.project_colors())
        .unwrap()
        .get(&p)
        .copied()
        .unwrap_or_default()
}

/// Rows of `project_color_log` and the device of each, read straight from the file.
fn color_rows(path: &Path) -> Vec<(String, Vec<u8>)> {
    let c = rusqlite::Connection::open(path).unwrap();
    let mut st = c
        .prepare("SELECT color, device_id FROM project_color_log ORDER BY seq")
        .unwrap();
    st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

#[test]
fn a_color_is_one_inserted_row_with_the_device_and_a_repeat_writes_none() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ibid.db");
    let s = SqliteStore::open(&path).unwrap();
    let at = t("2026-12-18T14:00:00Z");
    let p = Entity {
        id: EntityId::new(at),
        kind: EntityKind::Project,
        name: "migração".into(),
    };
    block_on(async {
        s.add_entity(&p).await.unwrap();
        for c in [ProjectColor::Teal, ProjectColor::Teal, ProjectColor::Indigo] {
            s.set_project_color(p.id, c, at).await.unwrap();
        }
    });
    let device = s.device().0.as_bytes().to_vec();
    assert_eq!(
        color_rows(&path),
        [("teal".into(), device.clone()), ("indigo".into(), device)]
    );
}

#[test]
fn an_unknown_stored_color_reads_as_the_default() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ibid.db");
    let s = SqliteStore::open(&path).unwrap();
    let at = t("2026-12-18T14:00:00Z");
    let p = Entity {
        id: EntityId::new(at),
        kind: EntityKind::Project,
        name: "água viva".into(),
    };
    block_on(s.add_entity(&p)).unwrap();
    rusqlite::Connection::open(&path)
        .unwrap()
        .execute(
            "INSERT INTO project_color_log (project_id, color, at, device_id) \
             SELECT ?1, 'magenta', '2026-12-18T14:00:00.000000000Z', id FROM device",
            [p.id.0],
        )
        .unwrap();
    assert_eq!(color_of(&s, p.id), ProjectColor::Default);
}

#[test]
fn a_purge_leaves_links_and_cache_intact() {
    let s = SqliteStore::in_memory().unwrap();
    block_on(async {
        let at = t("2026-12-18T14:00:00Z");
        let p = Entity {
            id: EntityId::new(at),
            kind: EntityKind::Project,
            name: "ibid".into(),
        };
        s.add_entity(&p).await.unwrap();
        let m = msg(&s, "migração do acme/site", "2026-12-18T14:00:00Z", vec![]);
        s.add_message(&m, &[]).await.unwrap();
        let c = claim(&s, &m, "ação no site", vec![p.id]);
        s.commit_batch(&batch(&m, vec![c])).await.unwrap();
        s.set_repo_link(p.id, &repo("acme/site"), true, at)
            .await
            .unwrap();
        let item = HostItem {
            at: "acme/site#12".parse().unwrap(),
            kind: HostItemKind::Issue,
            title: "Migração".into(),
            state: HostState::Open,
            url: "https://github.com/acme/site/issues/12".into(),
            updated_at: at,
            closed_at: None,
        };
        s.put_host_items(std::slice::from_ref(&item)).await.unwrap();
        s.set_last_read(&repo("acme/site"), at).await.unwrap();
        s.purge_message(m.id, t("2026-12-18T15:00:00Z"))
            .await
            .unwrap();
        assert_eq!(
            s.repos_of_project(p.id).await.unwrap(),
            vec![repo("acme/site")]
        );
        assert_eq!(s.host_item(&item.at).await.unwrap(), Some(item));
        assert_eq!(s.last_read(&repo("acme/site")).await.unwrap(), Some(at));
    });
}

#[test]
fn a_failed_migration_leaves_the_v1_database_as_it_was() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ibid.db");
    let (m, _) = v1_database(&path);
    // A loose table named like one in v2 makes the migration fail halfway.
    rusqlite::Connection::open(&path)
        .unwrap()
        .execute_batch("CREATE TABLE host_read (x TEXT);")
        .unwrap();
    assert!(SqliteStore::open(&path).is_err());
    assert_eq!(user_version(&path), 1);
    let c = rusqlite::Connection::open(&path).unwrap();
    let tables: i64 = c
        .query_row(
            "SELECT count(*) FROM sqlite_master WHERE name = 'project_repo_log'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(tables, 0);
    let text: String = c
        .query_row("SELECT text FROM messages WHERE id = ?1", [m.0], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(text, "migração não é só ação");
}

/// The open titles that share the most weight, read from the words of the cache, rank as the rule
/// ranks the whole cache.
#[test]
fn ranking_from_the_title_words_picks_what_the_whole_cache_picks() {
    use ibid_core::host::{HOST_ITEM_CAP, pick_host_items, rank_host_items, title_words};
    let s = SqliteStore::in_memory().unwrap();
    let words = [
        "migração",
        "ação",
        "orçamento",
        "revisão",
        "domínio",
        "relatório",
        "lançamento",
        "reunião",
    ];
    let mut items = Vec::new();
    for (r, count) in [("acme/site", 600u64), ("acme/api", 150)] {
        for i in 1..=count {
            let w = |k: u64| words[((i * k) % words.len() as u64) as usize];
            items.push(HostItem {
                at: format!("{r}#{i}").parse().unwrap(),
                kind: HostItemKind::Issue,
                title: format!("{} do portal e {} no caso {i}", w(1), w(3)),
                state: if i % 3 == 0 {
                    HostState::Closed
                } else {
                    HostState::Open
                },
                url: format!("https://github.com/{r}/issues/{i}"),
                updated_at: t("2026-12-18T14:00:00Z") + chrono::Duration::minutes((i % 17) as i64),
                closed_at: None,
            });
        }
    }
    block_on(s.put_host_items(&items)).unwrap();
    for (note, repos) in [
        ("a migração do portal", vec!["acme/site"]),
        (
            "revisão e orçamento do domínio",
            vec!["acme/site", "acme/api"],
        ),
        ("o lançamento", vec!["acme/api"]),
        ("portal", vec!["acme/site", "acme/api"]),
        ("nada a ver", vec!["acme/site"]),
    ] {
        let repos: Vec<RepoRef> = repos.into_iter().map(repo).collect();
        let mut all = Vec::new();
        for r in &repos {
            all.extend(block_on(s.host_items(r)).unwrap());
        }
        let want = pick_host_items(all, &[], note, HOST_ITEM_CAP);
        let w = title_words(note);
        let (top, stats) = block_on(s.host_items_sharing(&repos, &w, 2 * HOST_ITEM_CAP)).unwrap();
        assert_eq!(
            rank_host_items(top, &[], &w, HOST_ITEM_CAP, &stats),
            want,
            "{note}"
        );
    }
}

/// Version 9: the account of each repository; the links of an older file read with the active one.
#[test]
fn a_v8_database_gets_repository_accounts_and_keeps_its_links() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ibid.db");
    let clock = ibid_core::testing::FixedClock::at("2026-12-18T14:00:00Z");
    let site = repo("acme/site");
    {
        let s = SqliteStore::open(&path).unwrap();
        block_on(ibid_core::usecases::import_repo(&s, &clock, &site)).unwrap();
        drop(s);
        let c = rusqlite::Connection::open(&path).unwrap();
        c.execute_batch("DROP TABLE repo_account_log").unwrap();
        c.pragma_update(None, "user_version", 8).unwrap();
    }
    let s = SqliteStore::open(&path).unwrap();
    assert_eq!(user_version(&path), 9);
    assert_eq!(
        block_on(s.linked_repos()).unwrap(),
        std::slice::from_ref(&site)
    );
    assert_eq!(block_on(s.repo_account(&site)).unwrap(), None);
    // INSERT only, and only when it changes.
    for login in [Some("maria"), Some("maria"), None] {
        block_on(s.set_repo_account(&site, login, t("2026-12-18T14:00:00Z"))).unwrap();
    }
    let c = rusqlite::Connection::open(&path).unwrap();
    let rows: i64 = c
        .query_row("SELECT count(*) FROM repo_account_log", [], |r| r.get(0))
        .unwrap();
    assert_eq!(rows, 2);
}
