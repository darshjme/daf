//! Exercise the published review cards without a provider or a Git checkout.
use daf_review::context::KnowledgeBase;
use std::{collections::BTreeMap, path::Path};

fn backend() -> KnowledgeBase {
    KnowledgeBase::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("knowledge/knowledge.json"))
        .unwrap()
}

#[test]
fn backend_cards_follow_role_and_stack() {
    let kb = backend();
    for (path, correctness, security) in [
        ("worker.rs", "rust.blocking-lock", "rust.sqlx-bind"),
        ("billing.py", "python.cancellation", "python.django-params"),
        ("api.ts", "node.pg-transaction", "node.pg-identifiers"),
        ("handler.mjs", "node.pg-transaction", "node.pg-identifiers"),
        ("main.go", "go.rows-error", "go.query-args"),
        ("Store.java", "java.jdbc-close", "java.jdbc-reuse"),
    ] {
        let files = BTreeMap::from([(path.to_owned(), 20)]);
        for (role, expected) in [("correctness", correctness), ("security", security)] {
            let selection = kb.select(role, &files, 512);
            assert_eq!(selection.ids, [expected], "{path} {role}");
            assert_eq!(selection.omitted, 0);
            assert!(selection.text.contains("https://"));
            assert!(selection.text.len() <= 512);
        }
    }
    let docs = BTreeMap::from([("docs/postgres.md".to_owned(), 1)]);
    assert!(kb.select("correctness", &docs, 2048).text.is_empty());
}

#[test]
fn dialect_specific_checks_fit_before_generic_sql_under_pressure() {
    let kb = backend();
    for (path, id) in [
        ("db/postgres/001.sql", "postgres.null-unique"),
        ("db/mysql/001.sql", "mysql.implicit-commit"),
        ("migrations/sqlite/001.sql", "sqlite.foreign-keys"),
    ] {
        let files = BTreeMap::from([(path.to_owned(), 50)]);
        let short = kb.select("correctness", &files, 512);
        assert_eq!(short.ids, [id]);
        assert_eq!(short.omitted, 1);
        let full = kb.select("correctness", &files, 1024);
        assert_eq!(full.ids, [id, "sql.null-filter"]);
        assert_eq!(full.omitted, 0);
        if id.starts_with("postgres.") {
            assert_eq!(
                kb.select("security", &files, 512).ids,
                ["postgres.row-policy"]
            );
        } else {
            assert!(kb.select("security", &files, 512).ids.is_empty());
        }
    }
}

fn software() -> KnowledgeBase {
    KnowledgeBase::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("knowledge/software.json"))
        .unwrap()
}

#[test]
fn software_checks_fit_individually_and_respect_roles() {
    let kb = software();
    for (path, role, id) in [
        ("config.json", "correctness", "programming.duplicate-keys"),
        ("billing/View.tsx", "correctness", "frontend.stale-effect"),
        (
            "technology/arvr/render.ts",
            "correctness",
            "arvr.view-count",
        ),
        (
            "technology/ai/run.py",
            "correctness",
            "ai.generation-budget",
        ),
        ("technology/ml/fit.py", "correctness", "ml.leakage"),
        (
            "technology/ollydbg/report.md",
            "correctness",
            "ollydbg.crash-report",
        ),
        ("technology/masm/prolog.inc", "correctness", "masm.prolog"),
        ("math.S", "correctness", "assembly.callee-save"),
        (
            "technology/machine-code/test.ll",
            "correctness",
            "machine-code.decode-result",
        ),
        ("lib/slice.c", "correctness", "memory.overlap"),
        ("w_entry.srw", "correctness", "powerbuilder.item-change"),
        ("Form.pas", "correctness", "delphi.object-ownership"),
        (
            "technology/encryption/keys.py",
            "security",
            "encryption.gcm-nonce",
        ),
        (
            "technology/cryptography/tag.py",
            "security",
            "cryptography.hmac-comparison",
        ),
        ("Token.sol", "correctness", "solidity.signed-division"),
        (
            "technology/reverse-engineering/format.py",
            "correctness",
            "reverse-engineering.record-layout",
        ),
        (
            "technology/cybersec/log.go",
            "security",
            "cybersec.log-redaction",
        ),
    ] {
        let files = BTreeMap::from([(path.to_owned(), 1)]);
        let selected = kb.select(role, &files, 512);
        assert_eq!(selected.ids, [id], "{path}");
        assert!(selected.text.contains("https://"));
        assert!(selected.text.len() <= 512);
        let other = if role == "security" {
            "correctness"
        } else {
            "security"
        };
        assert!(kb.select(other, &files, 512).text.is_empty(), "{path}");
    }
}

#[test]
fn merged_packs_prioritize_the_project_directory_over_the_language() {
    let mut kb = backend();
    kb.merge(software()).unwrap();
    let files = BTreeMap::from([("technology/ai/run.py".to_owned(), 3)]);
    let short = kb.select("correctness", &files, 512);
    assert_eq!(short.ids, ["ai.generation-budget"]);
    assert_eq!(short.omitted, 1);
    let full = kb.select("correctness", &files, 1024);
    assert_eq!(full.ids, ["ai.generation-budget", "python.cancellation"]);
    assert_eq!(full.omitted, 0);
    let unrelated = BTreeMap::from([("technology/airflow/run.py".to_owned(), 3)]);
    assert_eq!(
        kb.select("correctness", &unrelated, 512).ids,
        ["python.cancellation"]
    );
}
