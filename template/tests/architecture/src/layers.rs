//! Dependency direction (ARCHITECTURE.md): api -> application -> domain; infrastructure ->
//! application. Crate dependencies already block imports of crates that are not dependencies;
//! these rules also cover transitive frameworks, modules inside a crate and feature isolation.

use std::collections::{BTreeSet, VecDeque};

use cargo_metadata::{DependencyKind, Metadata, MetadataCommand, PackageId};

use crate::source;

/// Web, database, HTTP-client and runtime crates: I/O belongs to infrastructure/api.
const FRAMEWORKS: [&str; 14] = [
    "axum",
    "axum-core",
    "hyper",
    "tower",
    "tower-http",
    "tokio",
    "sqlx",
    "sqlx-core",
    "sqlx-postgres",
    "tokio-postgres",
    "postgres",
    "reqwest",
    "utoipa",
    "jsonwebtoken",
];

fn metadata() -> Metadata {
    MetadataCommand::new()
        .manifest_path(source::path("Cargo.toml"))
        .exec()
        .expect("cargo metadata")
}

/// Crates a workspace package uses at run time (normal dependencies, transitively).
fn runtime_dependencies(metadata: &Metadata, package: &str) -> BTreeSet<String> {
    let resolve = metadata
        .resolve
        .as_ref()
        .expect("resolved dependency graph");
    let root = metadata
        .workspace_packages()
        .into_iter()
        .find(|candidate| candidate.name.as_str() == package)
        .unwrap_or_else(|| panic!("workspace package {package}"))
        .id
        .clone();
    let mut seen: BTreeSet<PackageId> = BTreeSet::new();
    let mut queue = VecDeque::from([root.clone()]);
    while let Some(id) = queue.pop_front() {
        let node = resolve
            .nodes
            .iter()
            .find(|node| node.id == id)
            .expect("node");
        for dependency in &node.deps {
            let runtime = dependency
                .dep_kinds
                .iter()
                .any(|kind| kind.kind == DependencyKind::Normal);
            if runtime && seen.insert(dependency.pkg.clone()) {
                queue.push_back(dependency.pkg.clone());
            }
        }
    }
    seen.iter()
        .map(|id| metadata[id].name.to_string())
        .collect()
}

fn assert_no_dependencies(package: &str, forbidden: &[&str], why: &str) {
    let dependencies = runtime_dependencies(&metadata(), package);
    let violations: Vec<&str> = forbidden
        .iter()
        .copied()
        .filter(|name| dependencies.contains(*name))
        .collect();
    assert!(
        violations.is_empty(),
        "crate `{package}` must not depend (even transitively) on {violations:?}: {why}"
    );
}

#[test]
fn domain_depends_on_no_other_layer_and_no_framework() {
    let mut forbidden = vec!["application", "infrastructure", "api"];
    forbidden.extend(FRAMEWORKS);
    assert_no_dependencies(
        "domain",
        &forbidden,
        "the domain is pure business logic; move I/O to infrastructure behind a port",
    );
}

#[test]
fn application_depends_only_on_domain() {
    let mut forbidden = vec!["infrastructure", "api"];
    forbidden.extend(FRAMEWORKS);
    assert_no_dependencies(
        "application",
        &forbidden,
        "use cases talk to the outside through ports (traits) implemented in infrastructure",
    );
}

#[test]
fn infrastructure_does_not_depend_on_api_or_http() {
    assert_no_dependencies(
        "infrastructure",
        &["api", "axum", "tower-http", "utoipa", "jsonwebtoken"],
        "adapters must not know about HTTP; map in the api crate",
    );
}

fn violations(dir: &str, forbidden: &[&str]) -> Vec<String> {
    let mut found = Vec::new();
    for file in source::rust_files(dir) {
        for path in source::referenced_paths(&source::parse(&file)) {
            if forbidden
                .iter()
                .any(|prefix| path == *prefix || path.starts_with(&format!("{prefix}::")))
            {
                found.push(format!("{}: {path}", source::relative(&file)));
            }
        }
    }
    found
}

#[test]
fn domain_does_no_io() {
    let found = violations(
        "crates/domain/src",
        &["std::fs", "std::net", "std::process", "std::env", "tokio"],
    );
    assert!(
        found.is_empty(),
        "the domain does no I/O (files, network, processes, environment): {found:#?}"
    );
}

#[test]
fn api_features_use_handlers_not_infrastructure() {
    let found = violations("crates/api/src/features", &["infrastructure", "sqlx"]);
    assert!(
        found.is_empty(),
        "endpoints call one application handler; data access belongs to infrastructure \
         (the composition root in api::hosting wires adapters): {found:#?}"
    );
}

#[test]
fn features_do_not_depend_on_other_features() {
    let mut found = Vec::new();
    for layer in ["crates/application/src", "crates/api/src/features"] {
        let features = source::subdirectories(layer);
        for feature in &features {
            let others: Vec<&String> = features.iter().filter(|other| *other != feature).collect();
            for file in source::rust_files(&format!("{layer}/{feature}")) {
                for path in source::referenced_paths(&source::parse(&file)) {
                    if path
                        .split("::")
                        .any(|segment| others.iter().any(|other| *other == segment))
                    {
                        found.push(format!("{}: {path}", source::relative(&file)));
                    }
                }
            }
        }
    }
    assert!(
        found.is_empty(),
        "features are independent slices: share through domain or an application abstraction: \
         {found:#?}"
    );
}
