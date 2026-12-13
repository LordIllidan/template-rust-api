# Test architecture: rules for the tests themselves

Gates trust the tests. A test that touches I/O, depends on the clock, asserts nothing or is skipped can be
green while checking nothing, or red at random, and an agent "fixes" it by weakening it. These rules are
architecture tests over the test code: `tests/architecture/src/test_architecture.rs` (`just arch`). They run in `just check` like the production
architecture tests; the change policy blocks edits to them (gate configuration).

| Rule | What is enforced |
|---|---|
| Mirror | unit tests in one `#[cfg(test)] mod tests` at the end of the file they test; no `tests/` dir in domain/application |
| Isolation | dev-dependencies: domain none, application only `tokio`; unit tests use no `sqlx`, `reqwest`, `std::fs/net/env`, `tokio::fs/net`, `infrastructure`, `api`, `testcontainers` |
| Determinism | no `OffsetDateTime::now_*`, `SystemTime::now`, `Instant::now`, `sleep`, `Uuid::new_v4/now_v7`, `rand`: use `FakeClock` and fixed ids |
| Assertions | every `#[test]`/`#[tokio::test]` uses `assert*!`, an `assert_*` helper, `panic!` or `#[should_panic]` |
| Naming | snake_case sentence with at least two words (e.g. `unknown_id_is_not_found`) |
| No skips | no `#[ignore]` |

Unit tests are the fast inner loop: no database, network, file system, real clock or sleeps, only the
production code of the inner layers and in-memory fakes. Everything that needs I/O is an integration or e2e
test, with its own rules above. A rule that blocks a legitimate test is changed by a human (and becomes part
of this document), never bypassed in the test.
