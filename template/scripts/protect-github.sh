#!/usr/bin/env bash
# Makes GitHub enforce the gates (docs/references/quality-gates.md, "Enforcement"). Without this, CI only
# reports: a red pull request can still be merged and anyone can push to main.
#   - ruleset on the default branch: changes only through pull requests, every pull request check in
#     .github/workflows must pass on the latest commit, no force-push, no deletion, no bypass (admins too);
#   - the approved:<kind> labels the change policy reads.
# Usage: scripts/protect-github.sh [required approvals, default 0; use 1+ once a second person reviews].
# Needs gh logged in as a repository admin. Rulesets on private repositories need GitHub Pro/Team.
set -euo pipefail

approvals="${1:-0}"
repo="$(gh repo view --json nameWithOwner --jq .nameWithOwner)"
name="protect-default-branch"

# Job names of workflows that run on pull_request: those are the check names GitHub reports.
checks="$(
  for workflow in .github/workflows/*.yml; do
    grep -Eq '^  pull_request:' <<< "$(sed -n '/^on:/,/^[a-z]/p' "$workflow")" || continue
    awk '/^jobs:/ { jobs = 1; next } jobs && /^    name:/ { sub(/^    name:[[:space:]]*/, ""); print }' "$workflow"
  done | sed "s/^['\"]//; s/['\"]\$//" | sort -u
)"
[ -n "$checks" ] || { echo "no pull_request jobs found in .github/workflows" >&2; exit 1; }

required="$(printf '%s\n' "$checks" | jq -R '{context: .}' | jq -s .)"
ruleset="$(jq -n --arg name "$name" --argjson approvals "$approvals" --argjson required "$required" '{
  name: $name,
  target: "branch",
  enforcement: "active",
  bypass_actors: [],
  conditions: { ref_name: { include: ["~DEFAULT_BRANCH"], exclude: [] } },
  rules: [
    { type: "deletion" },
    { type: "non_fast_forward" },
    { type: "pull_request", parameters: {
        required_approving_review_count: $approvals,
        dismiss_stale_reviews_on_push: true,
        require_code_owner_review: false,
        require_last_push_approval: ($approvals > 0),
        required_review_thread_resolution: true } },
    { type: "required_status_checks", parameters: {
        strict_required_status_checks_policy: true,
        required_status_checks: $required } }
  ]
}')"

id="$(gh api "repos/$repo/rulesets" --jq ".[] | select(.name == \"$name\") | .id")"
if [ -n "$id" ]; then
  printf '%s' "$ruleset" | gh api --method PUT "repos/$repo/rulesets/$id" --input - > /dev/null
else
  printf '%s' "$ruleset" | gh api --method POST "repos/$repo/rulesets" --input - > /dev/null
fi
echo "ruleset '$name' on $repo: pull requests only, $approvals approval(s), required checks:"
printf '  - %s\n' "$checks" | sed 's/^  - \(.*\)$/  - \1/'

declare -A labels=(
  [tests]="A human approves changing or removing existing tests"
  [suppressions]="A human approves new lint/type/analyzer suppressions"
  [gates]="A human approves changing gate configuration"
  [dependencies]="A human checked each new or changed dependency"
  [size]="A human approves a change larger than MAX_CHANGED_LINES"
  [characterization]="New tests pin existing behaviour and pass on the base code"
  [description]="A human wrote the PR description; skip the description check"
)
for kind in "${!labels[@]}"; do
  gh label create "approved:$kind" --repo "$repo" --color B60205 --description "${labels[$kind]}" --force > /dev/null
done
echo "labels approved:{$(printf '%s\n' "${!labels[@]}" | sort | paste -sd, -)} ready (only humans set them)"
