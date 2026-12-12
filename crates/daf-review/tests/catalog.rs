use daf_review::context::KnowledgeBase;
use std::collections::{BTreeMap, BTreeSet};

#[test]
fn built_in_cards_route_by_selector_and_role() {
    let kb = KnowledgeBase::built_in().unwrap();
    let catalog = kb.catalog();
    assert_eq!(catalog.len(), 69);
    let mut ids = BTreeSet::new();
    for card in &catalog {
        let id = card["id"].as_str().unwrap();
        assert!(ids.insert(id), "duplicate card {id}");
        let paths = card["paths"].as_array().unwrap().iter().map(|value| {
            let path = value.as_str().unwrap();
            if path.ends_with('/') {
                format!("{path}sample")
            } else {
                path.to_owned()
            }
        });
        let extensions = card["extensions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|ext| format!("sample.{}", ext.as_str().unwrap()));
        for path in paths.chain(extensions) {
            let files = BTreeMap::from([(path.clone(), 1)]);
            for role in ["correctness", "security"] {
                let selected = kb.select(role, &files, 64 * 1024);
                let expected = card["roles"].as_array().unwrap().iter().any(|r| r == role);
                assert_eq!(
                    selected.ids.iter().any(|found| found == id),
                    expected,
                    "{id} for {path} as {role}"
                );
            }
        }
    }
    let unrelated = BTreeMap::from([("unrelated/sample".to_owned(), 1)]);
    for role in ["correctness", "security"] {
        assert!(kb.select(role, &unrelated, 64 * 1024).ids.is_empty());
    }
}
