#!/usr/bin/env bash
# Create the GitHub issues described in docs/wave-issues.md.
#
#   scripts/create-issues.sh [--repo owner/name] [--dry-run]
#
# Safe to run again: an issue whose title already exists, open or closed, is
# skipped. --dry-run prints what would be created and does not call GitHub.
set -euo pipefail
cd "$(dirname "$0")/.."

repo=""
dry_run=0
while [ $# -gt 0 ]; do
  case "$1" in
    --repo) repo="${2:?--repo needs owner/name}"; shift 2 ;;
    --dry-run) dry_run=1; shift ;;
    *) echo "usage: $0 [--repo owner/name] [--dry-run]" >&2; exit 2 ;;
  esac
done

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# One .title, .complexity, .type and .body file per "## " section.
awk -v dir="$work" '
  /^## / { n++; base = dir "/" sprintf("%03d", n); print substr($0, 4) > (base ".title"); next }
  !n { next }
  /^- Complexity: / { print tolower($3) > (base ".complexity"); next }
  /^- Type: / { print tolower($3) > (base ".type"); next }
  /^---$/ { next }
  { print > (base ".body") }
' docs/wave-issues.md

gh_repo=()
[ -n "$repo" ] && gh_repo=(--repo "$repo")

existing="$work/existing"
: > "$existing"
if [ "$dry_run" -eq 0 ]; then
  gh issue list "${gh_repo[@]}" --state all --limit 1000 --json title --jq '.[].title' > "$existing"
  for label in complexity:trivial:c2e0c6 complexity:medium:fbca04 complexity:high:d93f0b \
    type:feature:1d76db type:ci:5319e7; do
    gh label create "${label%:*}" "${gh_repo[@]}" --color "${label##*:}" --force
  done
fi

for title_file in "$work"/*.title; do
  base="${title_file%.title}"
  title=$(cat "$title_file")
  complexity=$(cat "$base.complexity")
  type=$(cat "$base.type")
  if grep -Fxq -- "$title" "$existing"; then
    echo "skip (exists): $title"
  elif [ "$dry_run" -eq 1 ]; then
    echo "would create: $title [complexity:$complexity, type:$type]"
  else
    gh issue create "${gh_repo[@]}" --title "$title" --body-file "$base.body" \
      --label "complexity:$complexity" --label "type:$type"
  fi
done
