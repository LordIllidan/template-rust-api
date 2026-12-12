---
name: new-use-case
description: Add a new API capability (use case + endpoint, possibly a new entity and migration) following this repo's layered architecture. Use when asked to add an endpoint, command, query or business rule.
---

# Adding a use case

1. **Plan first** for anything larger than one endpoint: create
   `docs/exec-plans/active/<topic>.md` from `docs/exec-plans/TEMPLATE.md`. Decide the HTTP contract
   (path, method, request/response, error codes) before coding: it is public.
2. **Domain** (`crates/domain/src/<feature>/`): put the business rule in the entity (method
   returning `Result<_, DomainError>`), add new failures to `<feature>/errors.rs` with a stable
   `code`. Private fields, no I/O, no framework crates.
3. **Application** (`crates/application/src/<feature>/<use_case>.rs`): copy an existing use case:
   `pub struct Command|Query`, `pub struct Handler` with `new(ports...)` and
   `pub async fn handle(&self, input) -> Result<_, AppError>`. New I/O needs a port (`pub trait` in
   `<feature>/ports.rs`) and exactly one adapter in infrastructure. Unit tests go in the same file
   (`#[cfg(test)] mod tests`, in-memory fakes in `<feature>/fakes.rs`, `FakeClock`).
4. **Infrastructure** (`crates/infrastructure/src/<feature>/`): adapters are `pub(crate)` and
   exposed through `infrastructure::adapters()`. Queries only with `sqlx::query!`/`query_as!`.
   Schema change: `just db-migration-add <name>`, write the SQL (expand/contract), then
   `just db-prepare` and commit `migrations/` + `.sqlx/`.
5. **Api** (`crates/api/src/features/<feature>/`): `endpoints.rs` (`pub fn router()`, one handler
   per operation with `#[utoipa::path(operation_id = "VerbNoun", tag, security(("Bearer" =
   ["<feature>.read|write"])), responses(...))]`, first parameter `RequireScope<...>`),
   `contracts.rs` (`*Request` with `#[validate]`, `*Response`, camelCase), `scopes.rs`. Errors are
   `ApiError` (problem details); never return domain types. Register the router in `features/mod.rs`.
6. **Tests**: `crates/api/tests/integration/<feature>_endpoints.rs` (+ `mod` line in `main.rs`):
   status codes, problem details, 401/403, persistence round trip. The architecture tests check
   both test kinds exist.
7. **Verify**: `just check` (format, clippy, all tests incl. API standards on
   `docs/api/openapi.json`, coverage). Commit the regenerated `docs/api/openapi.json` with the change.
