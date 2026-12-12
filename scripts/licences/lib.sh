#!/usr/bin/env bash
# Shared by notices.sh and check-notices.sh (owner decision D36): the hand-written notice entries of licences/extra/.
# An entry file is a header of `key: value` lines, a `---` line, then the entry text. Keys: `title` (shown as the
# package name), `apps` (space-separated: web mobile desktop), optional `file` (a repository path whose content is
# the entry text, for a licence that already lives in the tree, such as a font's OFL file).
# Sourced, never run.

licences_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
licences_dir="$licences_root/licences"

# extra_header FILE KEY -> the value of KEY in the entry's header, empty when absent
extra_header() {
  awk -v key="$2" '$0 == "---" { exit } index($0, key ": ") == 1 { print substr($0, length(key) + 3); exit }' "$1"
}

# extra_for_app FILE APP -> exit 0 when the entry's `apps` names APP
extra_for_app() {
  local app
  for app in $(extra_header "$1" apps); do
    if [ "$app" = "$2" ]; then return 0; fi
  done
  return 1
}

# extra_text FILE -> the entry text: the body after `---`, or the content of the `file` it names
extra_text() {
  local named
  named="$(extra_header "$1" file)"
  if [ -n "$named" ]; then
    cat "$licences_root/$named"
  else
    awk 'found { print } $0 == "---" { found = 1 }' "$1"
  fi
}

# extra_files APP -> the entry files of APP, one per line, in name order
extra_files() {
  local file
  for file in "$licences_dir"/extra/*.txt; do
    if extra_for_app "$file" "$1"; then printf '%s\n' "$file"; fi
  done
}
