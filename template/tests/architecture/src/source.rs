//! Repository files and Rust source parsing (syn) shared by the rules.

use std::fs;
use std::path::{Path, PathBuf};

use syn::visit::Visit;
use syn::{Attribute, UseTree};

/// Repository root (this crate lives in `tests/architecture`).
pub fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("repository root")
}

pub fn path(relative: &str) -> PathBuf {
    root().join(relative)
}

/// Path relative to the repository root with `/` separators (stable messages on every OS).
pub fn relative(path: &Path) -> String {
    path.strip_prefix(root())
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

/// All `.rs` files below `relative_dir`, sorted.
pub fn rust_files(relative_dir: &str) -> Vec<PathBuf> {
    let mut files = Vec::new();
    collect(&path(relative_dir), &mut files);
    files.sort();
    files
}

fn collect(dir: &Path, files: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect(&path, files);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            files.push(path);
        }
    }
}

/// Names of the directories directly below `relative_dir` (= feature modules), sorted.
pub fn subdirectories(relative_dir: &str) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(path(relative_dir))
        .expect("directory exists")
        .flatten()
        .filter(|entry| entry.path().is_dir())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

pub fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

pub fn parse(path: &Path) -> syn::File {
    syn::parse_file(&read(path)).unwrap_or_else(|error| panic!("{}: {error}", relative(path)))
}

/// Every path a file refers to (`use` trees and paths in code, not inside macros) as `a::b::c`.
pub fn referenced_paths(file: &syn::File) -> Vec<String> {
    let mut collector = PathCollector::default();
    collector.visit_file(file);
    collector.paths
}

/// Like [`referenced_paths`], for a list of items (e.g. the body of a `mod tests`).
pub fn referenced_paths_in(items: &[syn::Item]) -> Vec<String> {
    let mut collector = PathCollector::default();
    for item in items {
        collector.visit_item(item);
    }
    collector.paths
}

#[derive(Default)]
struct PathCollector {
    paths: Vec<String>,
}

impl<'ast> Visit<'ast> for PathCollector {
    fn visit_item_use(&mut self, item: &'ast syn::ItemUse) {
        flatten(&item.tree, "", &mut self.paths);
    }

    fn visit_path(&mut self, path: &'ast syn::Path) {
        let joined = path
            .segments
            .iter()
            .map(|segment| segment.ident.to_string())
            .collect::<Vec<_>>()
            .join("::");
        self.paths.push(joined);
        syn::visit::visit_path(self, path);
    }
}

fn flatten(tree: &UseTree, prefix: &str, paths: &mut Vec<String>) {
    let join = |name: &str| {
        if prefix.is_empty() {
            name.to_owned()
        } else {
            format!("{prefix}::{name}")
        }
    };
    match tree {
        UseTree::Path(path) => flatten(&path.tree, &join(&path.ident.to_string()), paths),
        UseTree::Name(name) => paths.push(join(&name.ident.to_string())),
        UseTree::Rename(rename) => paths.push(join(&rename.ident.to_string())),
        UseTree::Glob(_) => paths.push(join("*")),
        UseTree::Group(group) => {
            for item in &group.items {
                flatten(item, prefix, paths);
            }
        }
    }
}

/// True when an attribute is `#[name]` or `#[...::name]` (e.g. `test`, `tokio::test`).
pub fn has_attribute(attributes: &[Attribute], name: &str) -> bool {
    attributes.iter().any(|attribute| {
        attribute
            .path()
            .segments
            .last()
            .is_some_and(|segment| segment.ident == name)
    })
}

/// Value of `#[serde(rename_all = "...")]`, if present.
pub fn serde_rename_all(attributes: &[Attribute]) -> Option<String> {
    let mut value = None;
    for attribute in attributes.iter().filter(|a| a.path().is_ident("serde")) {
        let parsed = attribute.parse_nested_meta(|meta| {
            if meta.path.is_ident("rename_all") {
                let literal: syn::LitStr = meta.value()?.parse()?;
                value = Some(literal.value());
            } else if meta.input.peek(syn::Token![=]) {
                let _: syn::Expr = meta.value()?.parse()?;
            }
            Ok(())
        });
        parsed.unwrap_or_else(|error| panic!("unexpected serde attribute: {error}"));
    }
    value
}
