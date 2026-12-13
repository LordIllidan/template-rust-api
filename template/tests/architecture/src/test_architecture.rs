//! Architecture of the tests themselves (docs/references/test-architecture.md). Unit tests are fast, isolated
//! and deterministic, live next to the code they test, and every test asserts something. Tests that break
//! these rules pass while checking nothing, or fail at random.

use cargo_metadata::{DependencyKind, MetadataCommand};
use syn::visit::Visit;
use syn::{Attribute, Item, ItemFn, ItemMod};

use crate::source;

/// Crates whose tests are unit tests, with the only dev-dependencies they may use.
const UNIT_TEST_CRATES: [(&str, &[&str]); 2] = [("domain", &[]), ("application", &["tokio"])];

/// Paths a unit test must not use: I/O, outer layers, framework clients.
const IO: [&str; 10] = [
    "sqlx",
    "reqwest",
    "tokio::net",
    "tokio::fs",
    "std::fs",
    "std::net",
    "std::env",
    "infrastructure",
    "api",
    "testcontainers",
];

/// Paths that make a unit test depend on the clock, timing or chance.
const NON_DETERMINISTIC: [&str; 9] = [
    "OffsetDateTime::now_utc",
    "OffsetDateTime::now_local",
    "SystemTime::now",
    "Instant::now",
    "thread::sleep",
    "time::sleep",
    "Uuid::new_v4",
    "Uuid::now_v7",
    "rand",
];

fn unit_test_files() -> Vec<std::path::PathBuf> {
    UNIT_TEST_CRATES
        .iter()
        .flat_map(|(name, _)| source::rust_files(&format!("crates/{name}/src")))
        .collect()
}

fn is_test_attribute(attributes: &[Attribute]) -> bool {
    source::has_attribute(attributes, "test")
}

/// The `#[cfg(test)] mod tests { ... }` items of a file.
fn test_module(file: &syn::File) -> Option<Vec<Item>> {
    file.items.iter().find_map(|item| match item {
        Item::Mod(ItemMod {
            ident,
            attrs,
            content: Some((_, items)),
            ..
        }) if ident == "tests" && source::has_attribute(attrs, "cfg") => Some(items.clone()),
        _ => None,
    })
}

/// Paths used by the unit tests of every unit-test crate that match one of `forbidden` (`a::b` prefixes
/// or `::`-separated suffixes such as `Instant::now`).
fn unit_test_violations(forbidden: &[&str]) -> Vec<String> {
    let mut violations = Vec::new();
    for path in unit_test_files() {
        let Some(items) = test_module(&source::parse(&path)) else {
            continue;
        };
        let module = syn::File {
            shebang: None,
            attrs: Vec::new(),
            items,
        };
        for used in source::referenced_paths(&module) {
            let hit = forbidden.iter().any(|name| {
                used == *name
                    || used.starts_with(&format!("{name}::"))
                    || used.ends_with(&format!("::{name}"))
                    || used.contains(&format!("::{name}::"))
            });
            if hit {
                violations.push(format!("{}: {used}", source::relative(&path)));
            }
        }
    }
    violations.sort();
    violations.dedup();
    violations
}

#[test]
fn unit_test_crates_use_only_allowed_dev_dependencies() {
    let metadata = MetadataCommand::new()
        .manifest_path(source::path("Cargo.toml"))
        .exec()
        .expect("cargo metadata");
    let mut violations = Vec::new();
    for (name, allowed) in UNIT_TEST_CRATES {
        let package = metadata
            .workspace_packages()
            .into_iter()
            .find(|package| package.name.as_str() == name)
            .unwrap_or_else(|| panic!("workspace package {name}"));
        for dependency in &package.dependencies {
            if dependency.kind == DependencyKind::Development
                && !allowed.contains(&dependency.name.as_str())
            {
                violations.push(format!("{name}: {}", dependency.name));
            }
        }
    }
    assert!(
        violations.is_empty(),
        "unit tests of domain and application use in-memory fakes (application/src/testing.rs), not \
         databases, HTTP or containers; a new test crate needs a human decision: {violations:#?}"
    );
}

#[test]
fn unit_tests_do_not_touch_io_or_outer_layers() {
    let violations = unit_test_violations(&IO);
    assert!(
        violations.is_empty(),
        "unit tests have no I/O and do not reach infrastructure or api: use the fakes in \
         application/src/testing.rs and test I/O in crates/api/tests: {violations:#?}"
    );
}

#[test]
fn unit_tests_are_deterministic() {
    let violations = unit_test_violations(&NON_DETERMINISTIC);
    assert!(
        violations.is_empty(),
        "unit tests must give the same result on every run: use FakeClock and fixed ids instead of \
         the clock, sleeping or random values: {violations:#?}"
    );
}

#[test]
fn unit_tests_live_in_a_tests_module_at_the_end_of_the_file_they_test() {
    let mut violations = Vec::new();
    for (name, _) in UNIT_TEST_CRATES {
        if source::path(&format!("crates/{name}/tests")).exists() {
            violations.push(format!(
                "crates/{name}/tests/: unit tests go next to the code (`#[cfg(test)] mod tests`)"
            ));
        }
    }
    for path in unit_test_files() {
        let file = source::parse(&path);
        let mut finder = TestFinder::default();
        finder.visit_file(&file);
        if finder.tests.is_empty() {
            continue;
        }
        let last_is_tests = matches!(
            file.items.last(),
            Some(Item::Mod(module)) if module.ident == "tests" && source::has_attribute(&module.attrs, "cfg")
        );
        let outside = file
            .items
            .iter()
            .any(|item| matches!(item, Item::Fn(function) if is_test_attribute(&function.attrs)));
        if !last_is_tests || outside {
            violations.push(source::relative(&path));
        }
    }
    assert!(
        violations.is_empty(),
        "unit tests of a module go into one `#[cfg(test)] mod tests` at the end of that file, so the tests \
         of a type are found next to it: {violations:#?}"
    );
}

struct TestInfo {
    file: String,
    name: String,
    asserts: bool,
    ignored: bool,
}

#[derive(Default)]
struct TestFinder {
    tests: Vec<TestInfo>,
}

impl<'ast> Visit<'ast> for TestFinder {
    fn visit_item_fn(&mut self, function: &'ast ItemFn) {
        if is_test_attribute(&function.attrs) {
            let mut assertions = AssertionFinder::default();
            assertions.visit_block(&function.block);
            self.tests.push(TestInfo {
                file: String::new(),
                name: function.sig.ident.to_string(),
                asserts: assertions.found || source::has_attribute(&function.attrs, "should_panic"),
                ignored: source::has_attribute(&function.attrs, "ignore"),
            });
        }
        syn::visit::visit_item_fn(self, function);
    }
}

#[derive(Default)]
struct AssertionFinder {
    found: bool,
}

fn is_assertion(name: &str) -> bool {
    name.starts_with("assert") || name.starts_with("debug_assert")
}

impl<'ast> Visit<'ast> for AssertionFinder {
    fn visit_macro(&mut self, mac: &'ast syn::Macro) {
        if mac.path.segments.last().is_some_and(|segment| {
            is_assertion(&segment.ident.to_string()) || segment.ident == "panic"
        }) {
            self.found = true;
        }
        syn::visit::visit_macro(self, mac);
    }

    fn visit_expr_call(&mut self, call: &'ast syn::ExprCall) {
        if let syn::Expr::Path(path) = &*call.func
            && path
                .path
                .segments
                .last()
                .is_some_and(|segment| is_assertion(&segment.ident.to_string()))
        {
            self.found = true;
        }
        syn::visit::visit_expr_call(self, call);
    }

    fn visit_expr_method_call(&mut self, call: &'ast syn::ExprMethodCall) {
        if is_assertion(&call.method.to_string()) {
            self.found = true;
        }
        syn::visit::visit_expr_method_call(self, call);
    }
}

/// Every test in the workspace (unit and integration).
fn all_tests() -> Vec<TestInfo> {
    let mut tests = Vec::new();
    for path in source::rust_files("crates") {
        let mut finder = TestFinder::default();
        finder.visit_file(&source::parse(&path));
        for test in finder.tests {
            tests.push(TestInfo {
                file: source::relative(&path),
                ..test
            });
        }
    }
    tests
}

fn listed(tests: impl Iterator<Item = TestInfo>) -> Vec<String> {
    tests
        .map(|test| format!("{}: {}", test.file, test.name))
        .collect()
}

#[test]
fn every_test_asserts_something() {
    let missing = listed(all_tests().into_iter().filter(|test| !test.asserts));
    assert!(
        missing.is_empty(),
        "a test without an assertion passes whatever the code does (assert!, assert_eq!, assert_* \
         helpers or #[should_panic]): {missing:#?}"
    );
}

#[test]
fn every_test_name_says_condition_and_expectation() {
    let badly_named = listed(
        all_tests()
            .into_iter()
            .filter(|test| !test.name.contains('_')),
    );
    assert!(
        badly_named.is_empty(),
        "test names say what is tested and what is expected, e.g. unknown_id_is_not_found: {badly_named:#?}"
    );
}

#[test]
fn no_test_is_ignored() {
    let ignored = listed(all_tests().into_iter().filter(|test| test.ignored));
    assert!(
        ignored.is_empty(),
        "an ignored test checks nothing: fix it, or delete it with a human's approval: {ignored:#?}"
    );
}
