use chrono::{DateTime, Utc};
use ibid_core::ids::{ClaimId, EntityId, MessageId, QuestionId, RetractionId};
use ibid_core::model::{
    AttachmentRef, Author, Claim, ClaimKind, Entity, EntityKind, Message, MessageState, Question,
    Retraction, RetractionTarget,
};
use ibid_core::ports::{Store, StoreError, StructureBatch};
use ibid_core::testing::store_contract;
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
        assert_eq!(s.search_text("migracao", 10).await, Ok(vec![c.clone()]));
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
            assert!(s.search_text(q, 10).await.is_ok(), "{q:?}");
        }
        assert_eq!(s.search_text("NEAR", 10).await, Ok(vec![c.clone()]));
        assert_eq!(s.search_text("col:migração", 10).await, Ok(vec![c]));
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
        assert_eq!(s.search_text("migração", 10).await, Ok(vec![]));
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
        Err(StoreError::Backend(_))
    ));
    assert_eq!(std::fs::read(&path).unwrap(), garbage);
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
    assert!(matches!(
        SqliteStore::open(&path),
        Err(StoreError::Backend(_))
    ));
}

#[test]
#[ignore = "desempenho; rode com --ignored"]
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
        let found = s.search_text("migracao 42", 50).await.unwrap();
        let took = start.elapsed();
        assert_eq!(found.len(), 50);
        assert!(took.as_millis() < 50, "{took:?}");
    });
}
