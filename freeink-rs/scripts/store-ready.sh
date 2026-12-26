#!/usr/bin/env bash
# Whether a release may go to the Microsoft Store. Asks GitHub about it, needs VERSION and SUBMIT:
#   VERSION=1.16.0 SUBMIT=true bash store-ready.sh
# Only the newest release may, and only once people have used it for three days. A newer one means
# that something was wrong or is better: then that one has to wait for its three days.
set -euo pipefail
DAYS=3
refuse() { echo "::error::$1"; exit 1; }

[[ "$VERSION" =~ ^[1-9][0-9]*\.[0-9]+\.[0-9]+$ ]] || refuse "Not a version: $VERSION"
# Programs before 1.16.0 do not know the Store. They would replace themselves and lose notes.
[ "$(printf '1.16.0\n%s\n' "$VERSION" | sort -V | head -1)" = 1.16.0 ] || refuse "The Store needs 1.16.0 or newer"
published=$(gh release view "v$VERSION" --json publishedAt,isDraft --jq 'select(.isDraft | not) | .publishedAt')
[ -n "$published" ] || refuse "v$VERSION is not published"
[ "$SUBMIT" = true ] || { echo "Only packing v$VERSION, published $published."; exit 0; }

latest=$(gh release view --json tagName --jq .tagName)
[ "$latest" = "v$VERSION" ] || refuse "$latest is newer than v$VERSION"
hours=$(( ($(date +%s) - $(jq -rn --arg t "$published" '$t | fromdate')) / 3600 ))
[ "$hours" -ge $((DAYS * 24)) ] || refuse "v$VERSION has been out for $hours hours. It needs $((DAYS * 24))."
[ -n "${IDENTITY:-}" ] || refuse "The names from Partner Center are missing, see docs/GITHUB-RELEASES.md"
echo "v$VERSION has been out for $hours hours."
