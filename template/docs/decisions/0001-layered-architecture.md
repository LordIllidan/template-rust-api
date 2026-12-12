# 0001: Layered crates with vertical slices, enforced by tests

## Status

Accepted (template default).

## Context

Most code will be written by AI agents. Rules must be checked mechanically, and a feature should be
readable in one place.

## Decision

- Four crates (domain, application, infrastructure, api) in one Cargo workspace so the compiler
  enforces dependency direction.
- Vertical slices inside application/api (`<feature>/`), one module per use case.
- Plain handler structs built from ports (no DI container, no mediator); `Result<_, DomainError>` for
  expected failures.
- axum + tower-http for HTTP, sqlx with compile-time checked queries (offline data in `.sqlx/`),
  utoipa for the OpenAPI document generated from code.
- Architecture, convention and API-standard tests in a dedicated crate (`tests/architecture`); clippy
  pedantic with warnings as errors and banned APIs in `clippy.toml`.

## Consequences

- More crates than a single-crate service, but misplaced code fails the build or `just arch`.
- Fixed crate names (`domain`, `application`, ...) keep sources and `Cargo.lock` identical across
  generated services (no Copier variables in code), so template updates merge cleanly.
- New cross-cutting behaviour (logging, transactions) is added explicitly in handlers or `hosting`,
  not via hidden middleware in the domain.
