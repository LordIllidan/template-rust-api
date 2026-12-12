//! Every use case has unit tests and every endpoint group has integration tests.

use syn::Item;

use crate::conventions::use_case_files;
use crate::source;

#[test]
fn every_use_case_has_unit_tests() {
    let mut missing = Vec::new();
    for file in use_case_files() {
        let tests = source::parse(&file)
            .items
            .into_iter()
            .find_map(|item| match item {
                Item::Mod(module)
                    if module.ident == "tests" && source::has_attribute(&module.attrs, "cfg") =>
                {
                    module.content.map(|(_, items)| items)
                }
                _ => None,
            })
            .unwrap_or_default();
        let count = tests
            .iter()
            .filter(|item| matches!(item, Item::Fn(function) if source::has_attribute(&function.attrs, "test")))
            .count();
        if count == 0 {
            missing.push(source::relative(&file));
        }
    }
    assert!(
        missing.is_empty(),
        "add `#[cfg(test)] mod tests` with tests for success and each error (in-memory fakes, \
         FakeClock) to: {missing:#?}"
    );
}

#[test]
fn every_endpoint_group_has_integration_tests() {
    let main = source::read(&source::path("crates/api/tests/integration/main.rs"));
    let mut missing = Vec::new();
    for feature in source::subdirectories("crates/api/src/features") {
        let module = format!("{feature}_endpoints");
        let file = source::path(&format!("crates/api/tests/integration/{module}.rs"));
        let has_tests = file.exists()
            && source::parse(&file).items.iter().any(
                |item| matches!(item, Item::Fn(function) if source::has_attribute(&function.attrs, "test")),
            );
        if !has_tests || !main.contains(&format!("mod {module};")) {
            missing.push(format!(
                "crates/api/tests/integration/{module}.rs (+ `mod {module};` in main.rs)"
            ));
        }
    }
    assert!(
        missing.is_empty(),
        "every endpoint group needs integration tests (real HTTP pipeline + database): {missing:#?}"
    );
}
