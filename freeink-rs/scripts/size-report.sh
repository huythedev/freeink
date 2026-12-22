#!/usr/bin/env bash
# How much FreeInk grows, as a table of the last releases. Reads GitHub and changes nothing.
#   bash freeink-rs/scripts/size-report.sh [number of releases]
# Lines are Rust code of the app without tests, comments and empty lines. Libraries are all
# packages in Cargo.lock, for every system.
set -euo pipefail
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

count_lines() {
  find "$1" -path '*/src/*' -name '*.rs' ! -name tests.rs -exec awk '
    FNR == 1 { tests = after_test = 0 }
    after_test && /^(pub\(crate\) )?mod / { tests = 1 }
    { after_test = /^#\[cfg\(test\)\]/ }
    !tests && NF && !/^[ \t]*\/\// { n++ }
    END { print n }' {} +
}

# "120 (+20.0%)", and a warning in GitHub Actions when a release adds more than a tenth.
grown() {
  awk -v name="$1" -v now="$2" -v before="${3:-0}" -v tag="$tag" 'BEGIN {
    if (!before || now == before) { print now; exit }
    change = (now / before - 1) * 100
    printf "%s (%+.1f%%)\n", now, change
    if (change > 10) printf "::warning::%s: %s grew by %.0f%%\n", tag, name, change > "/dev/stderr"
  }'
}

echo '| Release | Lines of code | Libraries | Windows program (KB) |'
echo '| --- | ---: | ---: | ---: |'
gh release list --limit "${1:-6}" --json tagName --jq 'reverse | .[].tagName' > "$work/tags"
while read -r tag; do
  size=$(gh release view "$tag" --json assets --jq '.assets[] | select(.name | endswith("rust-windows-x64.exe")).size / 1000 | floor')
  [ -n "$size" ] || continue # an Electron release
  mkdir "$work/$tag"
  gh api "repos/{owner}/{repo}/tarball/$tag" | tar xz -C "$work/$tag" --strip-components 1
  lines=$(count_lines "$work/$tag/freeink-rs/crates")
  libraries=$(grep -c '^source = ' "$work/$tag/freeink-rs/Cargo.lock")
  echo "| $tag | $(grown 'the code' "$lines" "${old_lines:-}") | $(grown 'the number of libraries' "$libraries" "${old_libraries:-}") | $(grown 'the program' "$size" "${old_size:-}") |"
  old_lines=$lines old_libraries=$libraries old_size=$size
done < "$work/tags"
