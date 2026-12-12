#!/usr/bin/env sh
# Stop hook: before the agent finishes a turn that changed code, run the fast gate (`just check-fast`).
# On failure, exit code 2 sends the agent back to work with the errors.
input=$(cat)

# Avoid infinite loops: if we already blocked once in this stop sequence, let the agent stop.
case "$input" in
  *'"stop_hook_active":true'* | *'"stop_hook_active": true'*) exit 0 ;;
esac

cd "${CLAUDE_PROJECT_DIR:-.}" || exit 0

# Only run when code changed (skip pure Q&A turns).
changes=$(git status --porcelain -- crates tests migrations Cargo.toml Cargo.lock 2>/dev/null)
[ -z "$changes" ] && exit 0

output=$(just check-fast 2>&1) && exit 0

{
  echo '`just check-fast` failed. Fix the root cause (do not silence lints, add #[allow]/#[expect] or skip tests), then run it again.'
  echo
  printf '%s\n' "$output" | grep -E '^(error|warning)|panicked|FAILED|failed|-->' | head -60
  echo '--- tail ---'
  printf '%s\n' "$output" | tail -30
} >&2
exit 2
