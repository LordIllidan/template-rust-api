## What and why

<!-- Link the plan (docs/exec-plans/...) or issue. -->

## Verification

- [ ] `just check` passes
- [ ] `docs/api/openapi.json` unchanged, or the change is backward compatible (docs/references/api-standards.md)
- [ ] Schema change has a migration that keeps the previous version working (expand/contract), `.sqlx/` regenerated
- [ ] No new crates (or justified: supply chain, `cargo deny` passes)
