# Quality gates

| Layer | When | What | Where |
|---|---|---|---|
| L0 | after each agent edit | rustfmt on the edited `.rs` file | `.claude/hooks/format-file.sh` |
| L1 | agent stops / git push | `just check-fast` (format, clippy, OpenAPI, unit + architecture tests); pre-commit: rustfmt, gitleaks | Stop hook, `lefthook.yml` |
| L2 | every PR | `just check` (+ cargo-deny, integration tests, coverage, contract drift), locked fetch, oasdiff breaking changes, image build + smoke + SBOM + Grype, gitleaks, osv-scanner, cargo-deny, zizmor, actionlint, hadolint, Opengrep, CodeQL | `.github/workflows/ci.yml`, `security.yml` |
| L3 | weekly / manual | security scans on schedule, cargo-mutants mutation testing, Renovate (3-day cooldown) | `security.yml`, `mutation.yml`, `renovate.json` |
| System | system wrapper repo | contract tests against consumers, composed e2e, DAST (ZAP API scan) on the ephemeral environment | system repo |

## What each tool guards

| Concern | Tool | Config | Fails on |
|---|---|---|---|
| Dependency direction between layers | crate dependencies | `crates/*/Cargo.toml` | build |
| Layers vs frameworks (transitive), feature isolation, domain without I/O | `cargo metadata` + syn | `tests/architecture/src/layers.rs` | `just arch` |
| Use case shape, entity encapsulation, ports/adapters, scopes, contracts, no suppressions/TODOs | syn source parsing | `tests/architecture/src/conventions.rs` | `just arch` |
| Tests per use case / endpoint group | syn | `tests/architecture/src/test_coverage.rs` | `just arch` |
| HTTP API standards (paths, operationIds, problem details, methods, contracts, auth) | tests on `docs/api/openapi.json` | `api_standards.rs`, [api-standards.md](api-standards.md) | `just arch` |
| API contract drift / backward compatibility | integration test + git diff; oasdiff vs base branch | `just contract-check`, `ci.yml` | `just check`, PR |
| Correctness, panics, performance, style | clippy pedantic, `unwrap_used`/`expect_used`/`panic` denied outside tests, `unsafe_code = forbid`; `-D warnings` | `Cargo.toml` `[workspace.lints]` | `just lint` |
| Forbidden APIs (clock, `Uuid::new_v4`, raw SQL, `std::env::var`, `println!`, `thread::sleep`, `PrimitiveDateTime`) | clippy `disallowed-methods/types/macros` | `clippy.toml` | `just lint` |
| SQL correctness vs schema | sqlx compile-time checked queries | `.sqlx/`, `migrations/` | build |
| Unused dependencies | cargo-machete | — | `just lint` |
| Formatting | rustfmt | `rustfmt.toml` | `just fmt-check` |
| Behaviour | unit tests with fakes (`FakeClock`, in-memory repository) | `#[cfg(test)] mod tests` | `just test-unit` |
| Coverage (lines 80%; test code and `main.rs` excluded) | cargo-llvm-cov | `just coverage` | `just check` |
| Authorization per endpoint | `RequireScope` + arch test + API standards + integration test (403) | `api/src/hosting/auth.rs` | `just arch`, `just test-integration` |
| HTTP + database | router `oneshot` + testcontainers PostgreSQL | `crates/api/tests/integration` | `just test-integration` |
| Test strength | cargo-mutants (domain, application) | `just mutation` | weekly |
| Vulnerable / unmaintained / yanked crates, licenses, sources | cargo-deny | `deny.toml` | `just deny` (in `just check`), security workflow |

## Security

| Kind | Tool | When |
|---|---|---|
| Secrets | gitleaks | commit (if installed), PR |
| Dependencies (SCA) | cargo-deny (RustSec), osv-scanner (`Cargo.lock`), Grype (image SBOM from Syft) | `just check`, PR, weekly |
| SAST | Opengrep (community Rust rules + `.opengrep/rust.yml`), CodeQL (needs GHAS on private repos) | PR |
| CI / container config | zizmor, actionlint, hadolint | PR |
| Runtime hardening | distroless non-root image, auth required by default, problem details without internals, rustls only | image job, integration tests |

## Enforcement

CI only reports until GitHub blocks the merge. Once per repository a repo admin runs `just protect`
(`scripts/protect-github.sh`): a ruleset on the default branch with pull requests only, every pull request
check from `.github/workflows` required on the latest commit, no force-push or deletion and no bypass, plus
the `approved:<kind>` labels. Re-run it after adding or renaming a workflow job. `just protect 1` also
requires one approving review (use it as soon as a second person reviews). Rulesets on private repositories
need GitHub Pro or Team; without them the gates are advisory and only the local hooks below hold.

Locally, the agent cannot commit, push or merge on the default branch (PreToolUse hook
`.claude/hooks/protect-branch.sh`, `gh pr merge` denied) and lefthook refuses a push to main
(`scripts/check-push-target.sh`; creating the branch in a new repository is allowed).

## Agent harness

Gates against "fake green" (edited/skipped tests, suppressions, gate changes, new dependencies, oversized
changes, tests that never failed, flaky tests, endless fix loops): [agent-harness.md](agent-harness.md). Material for the human reviewer
(review pack, PR description, visual QA): [change-review.md](change-review.md). Rules for the
test code itself (isolation, determinism, assertions): [test-architecture.md](test-architecture.md).
