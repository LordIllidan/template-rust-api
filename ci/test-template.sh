#!/usr/bin/env bash
# Renders the rust-api template (default + second variant) and runs the generated repo's gates
# (`just check`: fmt, clippy -D warnings, cargo-machete, cargo-deny, all tests incl. integration +
# architecture + API standards, coverage gate, contract drift). The first variant also gets the
# container checks (hadolint, image build, smoke test) and workflow lint (actionlint, zizmor).
# Used locally and in this repo's CI (.github/workflows/template.yml). Needs Docker (integration tests use testcontainers).
#
# Usage: ci/test-template.sh [out_dir] [--docker]
#   out_dir   where to render (default: ./.template-test, git-ignored)
#   --docker  run the gates inside a Rust toolchain container instead of the host
#             (no local Rust needed; use it where Windows Smart App Control blocks fresh binaries)
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"  # template repo root
OUT="${1:-$ROOT/.template-test}"
MODE="${2:-}"
TEMPLATE="$ROOT"
RUST_VERSION="$(sed -n 's/^channel = "\(.*\)"/\1/p' "$TEMPLATE/template/rust-toolchain.toml")"
TOOLS_IMAGE="rust-api-template-tools:$RUST_VERSION"
HADOLINT_IMAGE="hadolint/hadolint:v2.16.1"

mkdir -p "$OUT"

host_path() {
  if command -v cygpath >/dev/null 2>&1; then cygpath -w "$1"; else printf '%s' "$1"; fi
}

render() {
  local dir="$1"
  shift
  echo "::group::render $dir"
  rm -rf "${OUT:?}/${dir:?}"
  copier copy --trust --defaults --quiet "$@" "$TEMPLATE" "$OUT/$dir"
  # A git repo: contract drift check (git diff) and workflow linters need one.
  git -C "$OUT/$dir" init -q
  git -C "$OUT/$dir" add -A
  git -C "$OUT/$dir" -c user.name=template-test -c user.email=template-test@example.invalid commit -qm init
  echo "::endgroup::"
}

tools_image() {
  echo "::group::tools image $TOOLS_IMAGE"
  docker build -q -t "$TOOLS_IMAGE" - <<EOF
FROM rust:$RUST_VERSION-trixie
RUN rustup component add clippy rustfmt llvm-tools-preview
RUN cargo install --locked just@1.59.0 cargo-llvm-cov@0.9.4 cargo-deny@0.22.3 cargo-machete@0.10.1
EOF
  echo "::endgroup::"
}

run_gates() {
  local dir="$1"
  echo "::group::$dir: just check"
  if [[ "$MODE" == "--docker" ]]; then
    # One target volume per variant: cargo fingerprints use mtimes, and both renders predate the first build.
    MSYS_NO_PATHCONV=1 docker run --rm \
      -v "$(host_path "$OUT/$dir"):/src" -v /var/run/docker.sock:/var/run/docker.sock \
      -v rust-api-template-registry:/usr/local/cargo/registry -v "rust-api-template-target-$dir:/target" \
      --add-host=host.docker.internal:host-gateway \
      -e TESTCONTAINERS_HOST_OVERRIDE=host.docker.internal -e CARGO_TARGET_DIR=/target -e CI=true \
      -w /src "$TOOLS_IMAGE" \
      bash -euc 'git config --global --add safe.directory /src
        cargo fetch --locked
        just check'
  else
    (cd "$OUT/$dir" && cargo fetch --locked && just check)
    # CI runners have ~14 GB free: two variants with coverage builds do not fit side by side.
    [[ -n "${CI:-}" ]] && rm -rf "$OUT/$dir/target"
  fi
  echo "::endgroup::"
}

image_smoke() {
  local dir="$1" name="$2" tag="rust-api-template-test:$1" port=18080
  echo "::group::$dir: hadolint + image + smoke test"
  docker run --rm -i "$HADOLINT_IMAGE" <"$OUT/$dir/Dockerfile"
  docker build -q -t "$tag" "$OUT/$dir"
  test "$(docker inspect -f '{{.Config.User}}' "$tag")" = "65532"
  docker rm -f "$name-smoke" >/dev/null 2>&1 || true
  docker run -d --rm -p "$port:8080" -e DATABASE_URL=postgres://unused@localhost/unused --name "$name-smoke" "$tag" >/dev/null
  local ok=1
  for _ in $(seq 1 30); do
    if curl -sf "http://localhost:$port/healthz/live" >/dev/null; then ok=0; break; fi
    sleep 1
  done
  local anonymous
  anonymous="$(curl -s -o /dev/null -w '%{http_code}' "http://localhost:$port/api/example-items")"
  docker stop "$name-smoke" >/dev/null
  [[ $ok -eq 0 ]] || { echo "/healthz/live did not answer"; exit 1; }
  [[ "$anonymous" == "401" ]] || { echo "anonymous /api/example-items returned $anonymous, expected 401"; exit 1; }
  echo "image ok: /healthz/live 200, anonymous /api/example-items 401, user 65532"
  echo "::endgroup::"
}

workflow_lint() {
  local dir="$1" runner
  echo "::group::$dir: actionlint + zizmor"
  if command -v uvx >/dev/null 2>&1; then runner=(uvx); else runner=(pipx run); fi
  (cd "$OUT/$dir" &&
    if [[ "${runner[0]}" == "uvx" ]]; then uvx --from actionlint-py actionlint; else pipx run --spec actionlint-py actionlint; fi &&
    "${runner[@]}" zizmor --persona pedantic --no-online-audits .github/workflows)
  echo "::endgroup::"
}

render svc-example
render svc-contoso-orders --data project_name=svc-contoso-orders --data http_port=5091

[[ "$MODE" == "--docker" ]] && tools_image

run_gates svc-example
run_gates svc-contoso-orders
image_smoke svc-example svc-example
workflow_lint svc-example

echo "All rust-api variants passed ${MODE}"
