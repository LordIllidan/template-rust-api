//! Code conventions clippy cannot express. Each failure message says how to fix it.

use std::path::{Path, PathBuf};

use syn::visit::Visit;
use syn::{Fields, FnArg, ImplItem, Item, Type, Visibility};

use crate::source;

/// Files in an application feature directory that are not use cases.
const FEATURE_SUPPORT_FILES: [&str; 3] = ["mod.rs", "ports.rs", "fakes.rs"];

/// The only places allowed to `#[expect]` a lint (with a reason), e.g. the single clock adapter.
const ALLOWED_LINT_EXPECTATIONS: [&str; 2] = [
    "crates/infrastructure/src/clock.rs",
    "crates/api/src/hosting/settings.rs",
];

/// Use case modules: `crates/application/src/<feature>/<use_case>.rs`.
pub fn use_case_files() -> Vec<PathBuf> {
    source::subdirectories("crates/application/src")
        .iter()
        .flat_map(|feature| source::rust_files(&format!("crates/application/src/{feature}")))
        .filter(|file| !FEATURE_SUPPORT_FILES.contains(&file_name(file)))
        .collect()
}

fn file_name(path: &Path) -> &str {
    path.file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
}

fn is_pub(visibility: &Visibility) -> bool {
    matches!(visibility, Visibility::Public(_))
}

fn assert_none(problems: &[String], why: &str) {
    assert!(problems.is_empty(), "{why}:\n{problems:#?}");
}

#[test]
fn use_cases_have_one_shape() {
    let files = use_case_files();
    assert!(!files.is_empty(), "no use cases found");
    let mut problems = Vec::new();
    for file in files {
        let parsed = source::parse(&file);
        let name = source::relative(&file);
        let structs: Vec<&syn::ItemStruct> = parsed
            .items
            .iter()
            .filter_map(|item| match item {
                Item::Struct(item) if is_pub(&item.vis) => Some(item),
                _ => None,
            })
            .collect();
        let has = |ident: &str| structs.iter().any(|item| item.ident == ident);
        if !has("Handler") {
            problems.push(format!("{name}: needs `pub struct Handler`"));
        }
        if has("Command") == has("Query") {
            problems.push(format!(
                "{name}: needs exactly one of `pub struct Command` / `pub struct Query`"
            ));
        }
        let handle = parsed.items.iter().find_map(|item| match item {
            Item::Impl(block) if matches!(&*block.self_ty, Type::Path(path) if path.path.is_ident("Handler")) => {
                block.items.iter().find_map(|item| match item {
                    ImplItem::Fn(function) if function.sig.ident == "handle" => Some(function),
                    _ => None,
                })
            }
            _ => None,
        });
        match handle {
            Some(function)
                if is_pub(&function.vis)
                    && function.sig.asyncness.is_some()
                    && function.sig.inputs.len() == 2
                    && matches!(function.sig.inputs.first(), Some(FnArg::Receiver(_))) => {}
            _ => problems.push(format!(
                "{name}: needs `impl Handler {{ pub async fn handle(&self, input: Command|Query) }}`"
            )),
        }
    }
    assert_none(
        &problems,
        "use cases follow one shape so agents can find and copy them (see an existing use case)",
    );
}

#[test]
fn domain_entities_change_state_only_through_methods() {
    let mut problems = Vec::new();
    for file in source::rust_files("crates/domain/src") {
        for item in source::parse(&file).items {
            let Item::Struct(entity) = item else { continue };
            let Fields::Named(fields) = &entity.fields else {
                continue;
            };
            let is_entity = fields
                .named
                .iter()
                .any(|field| field.ident.as_ref().is_some_and(|ident| ident == "id"));
            for field in &fields.named {
                if is_entity && !matches!(field.vis, Visibility::Inherited) {
                    problems.push(format!(
                        "{}: {}.{} is not private",
                        source::relative(&file),
                        entity.ident,
                        field.ident.as_ref().map_or_default(ToString::to_string)
                    ));
                }
            }
        }
    }
    assert_none(
        &problems,
        "entities protect their invariants: private fields, getters, and methods returning \
         Result<_, DomainError>",
    );
}

#[test]
fn domain_events_are_past_tense() {
    let mut problems = Vec::new();
    for file in source::rust_files("crates/domain/src") {
        if file_name(&file) != "events.rs" {
            continue;
        }
        for item in source::parse(&file).items {
            if let Item::Struct(event) = item
                && !event.ident.to_string().ends_with("ed")
            {
                problems.push(format!("{}: {}", source::relative(&file), event.ident));
            }
        }
    }
    assert_none(
        &problems,
        "events are facts named `<Entity><PastTenseVerb>` (e.g. ItemCreated)",
    );
}

/// `pub trait` names declared in the application crate (ports).
fn ports() -> Vec<String> {
    source::rust_files("crates/application/src")
        .iter()
        .flat_map(|file| source::parse(file).items)
        .filter_map(|item| match item {
            Item::Trait(port) if is_pub(&port.vis) => Some(port.ident.to_string()),
            _ => None,
        })
        .collect()
}

/// (trait name, implementing type name, file) of every `impl Trait for Type` in infrastructure.
fn infrastructure_impls() -> Vec<(String, String, String)> {
    #[derive(Default)]
    struct Impls(Vec<(String, String)>);
    impl<'ast> Visit<'ast> for Impls {
        fn visit_item_impl(&mut self, block: &'ast syn::ItemImpl) {
            if let (Some((port, ..)), Type::Path(target)) = (&block.trait_, &*block.self_ty)
                && let (Some(port), Some(target)) =
                    (port.segments.last(), target.path.segments.last())
            {
                self.0
                    .push((port.ident.to_string(), target.ident.to_string()));
            }
            syn::visit::visit_item_impl(self, block);
        }
    }
    let mut found = Vec::new();
    for file in source::rust_files("crates/infrastructure/src") {
        let mut impls = Impls::default();
        impls.visit_file(&source::parse(&file));
        found.extend(
            impls
                .0
                .into_iter()
                .map(|(port, target)| (port, target, source::relative(&file))),
        );
    }
    found
}

#[test]
fn ports_have_exactly_one_infrastructure_adapter() {
    let impls = infrastructure_impls();
    let problems: Vec<String> = ports()
        .into_iter()
        .filter_map(|port| {
            let count = impls.iter().filter(|(name, _, _)| *name == port).count();
            (count != 1).then(|| format!("{port}: {count} implementations in infrastructure"))
        })
        .collect();
    assert_none(
        &problems,
        "every port (pub trait in application) needs exactly one adapter in infrastructure",
    );
}

#[test]
fn infrastructure_adapters_are_private_to_the_crate() {
    let ports = ports();
    let adapters: Vec<(String, String)> = infrastructure_impls()
        .into_iter()
        .filter(|(port, _, _)| ports.contains(port))
        .map(|(_, target, file)| (target, file))
        .collect();
    let mut problems = Vec::new();
    for file in source::rust_files("crates/infrastructure/src") {
        for item in source::parse(&file).items {
            if let Item::Struct(adapter) = item
                && is_pub(&adapter.vis)
                && adapters.iter().any(|(name, _)| adapter.ident == name)
            {
                problems.push(format!(
                    "{}: pub struct {}",
                    source::relative(&file),
                    adapter.ident
                ));
            }
        }
    }
    assert_none(
        &problems,
        "adapters are reached only through ports (`infrastructure::adapters()`): make them pub(crate)",
    );
}

#[test]
fn endpoints_require_a_scope() {
    let mut problems = Vec::new();
    for feature in source::subdirectories("crates/api/src/features") {
        let file = source::path(&format!("crates/api/src/features/{feature}/endpoints.rs"));
        if !file.exists() {
            problems.push(format!(
                "{feature}: endpoints live in features/{feature}/endpoints.rs"
            ));
            continue;
        }
        let parsed = source::parse(&file);
        let has_router = parsed.items.iter().any(
            |item| matches!(item, Item::Fn(function) if function.sig.ident == "router" && is_pub(&function.vis)),
        );
        if !has_router {
            problems.push(format!(
                "{}: needs `pub fn router()`",
                source::relative(&file)
            ));
        }
        for item in &parsed.items {
            let Item::Fn(function) = item else { continue };
            if !source::has_attribute(&function.attrs, "path") {
                continue;
            }
            let scoped = function.sig.inputs.iter().any(|input| {
                matches!(input, FnArg::Typed(typed)
                    if matches!(&*typed.ty, Type::Path(path)
                        if path.path.segments.last().is_some_and(|segment| segment.ident == "RequireScope")))
            });
            if !scoped {
                problems.push(format!(
                    "{}: {}",
                    source::relative(&file),
                    function.sig.ident
                ));
            }
        }
    }
    assert_none(
        &problems,
        "every endpoint takes `RequireScope<<Feature>Read|Write>` first (and documents the scope \
         in #[utoipa::path(security(...))])",
    );
}

#[test]
fn contracts_are_camel_case_request_or_response_types() {
    let mut problems = Vec::new();
    for feature in source::subdirectories("crates/api/src/features") {
        let file = source::path(&format!("crates/api/src/features/{feature}/contracts.rs"));
        if !file.exists() {
            continue;
        }
        for item in source::parse(&file).items {
            let (ident, attributes, is_struct) = match &item {
                Item::Struct(contract) if is_pub(&contract.vis) => {
                    (&contract.ident, &contract.attrs, true)
                }
                Item::Enum(contract) if is_pub(&contract.vis) => {
                    (&contract.ident, &contract.attrs, false)
                }
                _ => continue,
            };
            let name = ident.to_string();
            if is_struct && !(name.ends_with("Request") || name.ends_with("Response")) {
                problems.push(format!(
                    "{}: {name} must be named *Request or *Response",
                    source::relative(&file)
                ));
            }
            if source::serde_rename_all(attributes).as_deref() != Some("camelCase") {
                problems.push(format!(
                    "{}: {name} needs #[serde(rename_all = \"camelCase\")]",
                    source::relative(&file)
                ));
            }
        }
    }
    assert_none(
        &problems,
        "contracts are `*Request` / `*Response` structs (and enums) in features/<feature>/contracts.rs \
         with camelCase JSON; never serialize domain types",
    );
}

#[test]
fn lints_are_not_suppressed() {
    #[derive(Default)]
    struct Suppressions(Vec<String>);
    impl<'ast> Visit<'ast> for Suppressions {
        fn visit_attribute(&mut self, attribute: &'ast syn::Attribute) {
            let path = attribute.path();
            if path.is_ident("allow") || path.is_ident("expect") || path.is_ident("cfg_attr") {
                let name = path.get_ident().map_or_default(ToString::to_string);
                self.0.push(name);
            }
        }
    }
    let mut problems = Vec::new();
    for dir in ["crates", "tests"] {
        for file in source::rust_files(dir) {
            let relative = source::relative(&file);
            let mut found = Suppressions::default();
            found.visit_file(&source::parse(&file));
            for attribute in found.0 {
                let allowed =
                    attribute == "expect" && ALLOWED_LINT_EXPECTATIONS.contains(&relative.as_str());
                if !allowed {
                    problems.push(format!("{relative}: #[{attribute}(...)]"));
                }
            }
        }
    }
    assert_none(
        &problems,
        "fix the code instead of silencing lints; if a rule seems wrong, ask a human \
         (exceptions are listed in ALLOWED_LINT_EXPECTATIONS)",
    );
}

#[test]
fn no_todo_comments() {
    let markers = ["TODO", "FIXME", "XXX", "HACK"];
    let problems: Vec<String> = source::rust_files("crates")
        .iter()
        .flat_map(|file| {
            source::read(file)
                .lines()
                .enumerate()
                .filter(|(_, line)| markers.iter().any(|marker| line.contains(marker)))
                .map(|(number, _)| format!("{}:{}", source::relative(file), number + 1))
                .collect::<Vec<_>>()
        })
        .collect();
    assert_none(
        &problems,
        "record debt in docs/exec-plans/tech-debt.md instead of TODO comments",
    );
}

#[test]
fn dependency_versions_live_only_in_the_workspace() {
    let mut problems = Vec::new();
    let manifests = source::subdirectories("crates")
        .into_iter()
        .map(|name| format!("crates/{name}/Cargo.toml"))
        .chain(["tests/architecture/Cargo.toml".to_owned()]);
    for manifest in manifests {
        let mut in_dependencies = false;
        for line in source::read(&source::path(&manifest)).lines() {
            let line = line.trim();
            if line.starts_with('[') {
                in_dependencies = line.ends_with("dependencies]");
                continue;
            }
            if in_dependencies
                && !line.is_empty()
                && !line.starts_with('#')
                && !line.contains("workspace = true")
            {
                problems.push(format!("{manifest}: {line}"));
            }
        }
    }
    assert_none(
        &problems,
        "declare versions once in the root Cargo.toml [workspace.dependencies] and use \
         `name.workspace = true` (adding a crate is a human decision: supply chain)",
    );
}
