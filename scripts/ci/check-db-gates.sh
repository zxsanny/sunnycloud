#!/usr/bin/env bash
# Six gates that keep tenant scope and SQL text in their place (sc_db contract, ADR-014, AZ-3782 AC-10, AZ-3815 AC-7,
# decision D18):
#   1. scope-names:  the tenant and system scope setting names appear in Rust files only under src/shared/db/.
#   2. run-system:   every file calling run_system is a repository module listed in the reviewed allowlist, and
#                    every listed file still calls it.
#   3. sql-text:     no sqlx query entry point and no SQL-looking string literal outside src/shared/db/,
#                    src/shared/testdb/ (dev-only), a tests/ directory or a repository module.
#   4. cli-boundary: the operator CLI's own source (src/server/src/) has no sqlx use and no `blobs/` path text: every
#                    query and every blob file belongs to the owner components behind their ports (ST-12-3).
#   5. dynamic-sql:  SQL text built at run time (`AssertSqlSafe`, sqlx `QueryBuilder`, or a `.leak()` that turns
#                    a built string into the `&'static str` sqlx accepts as safe) only in src/shared/db/,
#                    src/shared/testdb/, test code (a tests/ directory, a tests.rs module) or a file on the reviewed
#                    allowlist; every listed file still uses it, and sc_db's own use is still found (a renamed
#                    marker would pass on zero hits).
#                    With sqlx 0.9 these are the only ways to run SQL that is not a compile-time constant, so an
#                    injection cannot be written without one (D18: row policies do not stop an injection).
#   6. shared-scope: `SharedScope::from_share` (what a member of a share may reach, ADR-020) is called only where 06
#                    opens a stored share, and in test code. Row policies do not limit a member, so a scope made
#                    from request values would open the owner's whole tree.
# A repository module is a Rust file or directory named repo, repository or repositories, or a file ending in
# _repo.rs or _repository.rs.
# usage: check-db-gates.sh [ROOT]   (default: repository root; scans ROOT/src/**/*.rs)
# RUN_SYSTEM_ALLOWLIST   default scripts/ci/run-system-allowlist.txt
# DYNAMIC_SQL_ALLOWLIST  default scripts/ci/dynamic-sql-allowlist.txt
# Exit code: 0 clean, 1 any violation, 2 usage or grep error.
set -euo pipefail

ci_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
root="${1:-$(cd "$ci_dir/../.." && pwd)}"
allowlist="${RUN_SYSTEM_ALLOWLIST:-$ci_dir/run-system-allowlist.txt}"
tag="[check-db-gates]"
[ -d "$root/src" ] || { echo "$tag FAILED: $root/src is not a directory" >&2; exit 2; }
[ -f "$allowlist" ] || { echo "$tag FAILED: allowlist $allowlist not found" >&2; exit 2; }
dynamic_allowlist="${DYNAMIC_SQL_ALLOWLIST:-$ci_dir/dynamic-sql-allowlist.txt}"
[ -f "$dynamic_allowlist" ] || { echo "$tag FAILED: allowlist $dynamic_allowlist not found" >&2; exit 2; }

failures=0

is_repository_path() {
  case "$1" in
    */repo/* | */repository/* | */repositories/* | */repo.rs | */repository.rs | *_repo.rs | *_repository.rs) return 0 ;;
  esac
  return 1
}

in_sc_db() { case "$1" in src/shared/db/*) return 0 ;; esac; return 1; }
# The dev-only test database crate: its SQL provisions per-test databases. Exempt from the sql-text gate only.
in_testdb() { case "$1" in src/shared/testdb/*) return 0 ;; esac; return 1; }

# Prints "relative/path:line:text" of every line in ROOT/src/**/*.rs matching the ERE $1. With $2 = skip-comments,
# lines that start with // (comments, doc comments) are dropped.
rust_matches() {
  local pattern="$1" mode="$2" raw status=0
  raw="$(grep -rnIE --include='*.rs' --exclude-dir=target --exclude-dir=.git --exclude-dir=node_modules \
    -e "$pattern" "$root/src")" || status=$?
  if [ "$status" -gt 1 ]; then
    echo "$tag FAILED: grep exited $status" >&2
    return 2
  fi
  [ -n "$raw" ] || return 0
  awk -v root="$root/" -v mode="$mode" '
    {
      line = $0
      if (index(line, root) == 1) line = substr(line, length(root) + 1)
      body = line
      sub(/^[^:]*:[0-9]+:/, "", body)
      if (mode == "skip-comments" && body ~ /^[[:space:]]*\/\//) next
      print line
    }' <<<"$raw"
}

file_of() { printf '%s' "${1%%:*}"; }

report() {
  local gate="$1" hint="$2" hits="$3" count
  if [ -z "$hits" ]; then
    echo "$tag OK: $gate: 0 violations"
    return 0
  fi
  count="$(wc -l <<<"$hits")"
  echo "$hits" >&2
  echo "$tag FAILED: $gate: $count violation(s); $hint" >&2
  failures=$((failures + 1))
}

echo "$tag step 1/6: scope setting names only under src/shared/db/"
raw="$(rust_matches 'sunnycloud\.(scope|account_id)' keep-comments)" || exit 2
scope_hits=""
while IFS= read -r hit; do
  [ -n "$hit" ] || continue
  in_sc_db "$(file_of "$hit")" || scope_hits+="$hit"$'\n'
done <<<"$raw"
report "scope-names" "the scope settings belong to sc_db; call Db::run or Db::run_system instead" "${scope_hits%$'\n'}"

echo "$tag step 2/6: run_system call sites against $allowlist"
raw="$(rust_matches '(^|[^[:alnum:]_])run_system([^[:alnum:]_]|$)' skip-comments)" || exit 2
call_files=""
while IFS= read -r hit; do
  [ -n "$hit" ] || continue
  file="$(file_of "$hit")"
  in_sc_db "$file" || call_files+="$file"$'\n'
done <<<"$raw"
call_files="$(sort -u <<<"$call_files" | sed '/^$/d')"
listed="$(sed -e 's/[[:space:]]*#.*$//' -e 's/^[[:space:]]*//' -e 's/[[:space:]]*$//' "$allowlist" | sed '/^$/d' | sort -u)"
system_hits=""
while IFS= read -r file; do
  [ -n "$file" ] || continue
  grep -qxF -- "$file" <<<"$listed" || system_hits+="$file: calls run_system but is not on the allowlist"$'\n'
done <<<"$call_files"
while IFS= read -r entry; do
  [ -n "$entry" ] || continue
  is_repository_path "$entry" || system_hits+="$entry: allowlist entry is not a repository module"$'\n'
  grep -qxF -- "$entry" <<<"$call_files" || system_hits+="$entry: allowlist entry has no run_system call (stale)"$'\n'
done <<<"$listed"
report "run-system" "add the repository module to $(basename "$allowlist") in review, or drop the entry" "${system_hits%$'\n'}"

echo "$tag step 3/6: SQL text only in sc_db, sc_testdb, tests/ and repository modules"
# Three shapes: a sqlx query entry point, a string literal that opens with a SQL verb, a line that starts with one
# (the body of a multi-line literal). Verbs are upper case, so prose such as "Select a file" does not match.
verbs='SELECT[[:space:]]|INSERT[[:space:]]+INTO[[:space:]]|DELETE[[:space:]]+FROM[[:space:]]|UPDATE[[:space:]]+[A-Za-z_."]+[[:space:]]+SET[[:space:]]|TRUNCATE[[:space:]]|CREATE[[:space:]]+TABLE[[:space:]]|ALTER[[:space:]]+TABLE[[:space:]]|DROP[[:space:]]+TABLE[[:space:]]'
entry_point='sqlx::(\{[^}]*)?(query|query_as|query_scalar|raw_sql)([^[:alnum:]_]|$)|(^|[^[:alnum:]_])(query|query_as|query_scalar|query_file|query_file_as|query_file_scalar)!'
raw_entry="$(rust_matches "$entry_point" skip-comments)" || exit 2
raw_literal="$(rust_matches "\"[[:space:]]*($verbs)" skip-comments)" || exit 2
raw_start="$(rust_matches "^[[:space:]]*($verbs)" skip-comments)" || exit 2
sql_hits=""
while IFS= read -r hit; do
  [ -n "$hit" ] || continue
  file="$(file_of "$hit")"
  in_sc_db "$file" && continue
  in_testdb "$file" && continue
  case "$file" in */tests/*) continue ;; esac
  is_repository_path "$file" && continue
  sql_hits+="$hit"$'\n'
done < <(sort -u <<<"$raw_entry"$'\n'"$raw_literal"$'\n'"$raw_start")
report "sql-text" "move the query into a repository module (a repo/ or repository/ directory, repo.rs, *_repo.rs)" "${sql_hits%$'\n'}"

echo "$tag step 4/6: no sqlx and no blobs/ path in the operator CLI (src/server/src/)"
raw="$(rust_matches '(^|[^[:alnum:]_])sqlx([^[:alnum:]_]|$)|blobs/' skip-comments)" || exit 2
cli_hits=""
while IFS= read -r hit; do
  [ -n "$hit" ] || continue
  case "$(file_of "$hit")" in src/server/src/*) cli_hits+="$hit"$'\n' ;; esac
done <<<"$raw"
report "cli-boundary" "the CLI calls owner ports; queries and blob paths belong to the components" "${cli_hits%$'\n'}"

echo "$tag step 5/6: SQL text built at run time only in sc_db, sc_testdb, tests/ and $(basename "$dynamic_allowlist")"
raw="$(rust_matches '(^|[^[:alnum:]_])(AssertSqlSafe|QueryBuilder)([^[:alnum:]_]|$)|\.leak\(|Box::leak' skip-comments)" || exit 2
dynamic_files=""
sc_db_marker=0
while IFS= read -r hit; do
  [ -n "$hit" ] || continue
  file="$(file_of "$hit")"
  if in_sc_db "$file"; then
    sc_db_marker=1
    continue
  fi
  in_testdb "$file" && continue
  # A tests/ directory or a test module file (`mod tests;` in `tests.rs`) is test code.
  case "$file" in */tests/* | */tests.rs) continue ;; esac
  dynamic_files+="$file"$'\n'
done <<<"$raw"
dynamic_files="$(sort -u <<<"$dynamic_files" | sed '/^$/d')"
dynamic_listed="$(sed -e 's/[[:space:]]*#.*$//' -e 's/^[[:space:]]*//' -e 's/[[:space:]]*$//' "$dynamic_allowlist" | sed '/^$/d' | sort -u)"
dynamic_hits=""
while IFS= read -r file; do
  [ -n "$file" ] || continue
  grep -qxF -- "$file" <<<"$dynamic_listed" || dynamic_hits+="$file: builds SQL text at run time but is not on the allowlist"$'\n'
done <<<"$dynamic_files"
while IFS= read -r entry; do
  [ -n "$entry" ] || continue
  grep -qxF -- "$entry" <<<"$dynamic_files" || dynamic_hits+="$entry: allowlist entry builds no SQL text (stale)"$'\n'
done <<<"$dynamic_listed"
[ "$sc_db_marker" -eq 1 ] || dynamic_hits+="src/shared/db/: no AssertSqlSafe found; the marker was renamed, so this gate sees nothing"$'\n'
report "dynamic-sql" "use a constant query with bound parameters, or add the file to $(basename "$dynamic_allowlist") in review" "${dynamic_hits%$'\n'}"

echo "$tag step 6/6: SharedScope::from_share only in src/components/06_sharing/src/members.rs and tests"
raw="$(rust_matches '(^|[^[:alnum:]_])from_share([^[:alnum:]_]|$)' skip-comments)" || exit 2
scope_source="src/components/06_sharing/src/members.rs"
shared_hits=""
opens=0
while IFS= read -r hit; do
  [ -n "$hit" ] || continue
  case "$(file_of "$hit")" in
    "$scope_source") opens=1 ;;
    src/contracts/src/sharing/users.rs | */tests/* | */tests.rs) ;;
    *) shared_hits+="$hit"$'\n' ;;
  esac
done <<<"$raw"
[ "$opens" -eq 1 ] || shared_hits+="$scope_source: no from_share call found; the name changed, so this gate sees nothing"$'\n'
report "shared-scope" "get the scope from UserShareService::open" "${shared_hits%$'\n'}"

if [ "$failures" -gt 0 ]; then
  echo "$tag FAILED: $failures of 6 gates failed" >&2
  exit 1
fi
echo "$tag OK: 6 of 6 gates passed"
