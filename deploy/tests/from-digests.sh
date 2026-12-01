#!/usr/bin/env bash
# Sourced by lint.sh and check-from-digests.sh (needs lib.sh: pass, fail).
#
# check_from_digests <Dockerfile>...: every `FROM` names an image by digest. Accepted: `image@sha256:...`; the alias of an
# earlier stage of the same file (it is not an image); `${ARG}` (or `$ARG`) whose `ARG NAME=default` line in the same file
# has a default that is itself accepted, i.e. a digest-pinned image or an earlier stage. A caller may override such an
# ARG, but only the default is checked: the one caller today (scripts/ci/decoder-suite.sh) passes a decoder image it
# built from the same Dockerfile. `FROM image:tag`, and `${ARG}` with no default or an unpinned one, fail.
check_from_digests() {
  local f line img alias stages name default
  for f in "$@"; do
    stages=" "
    while IFS= read -r line; do
      img="$(awk '{print $2}' <<<"$line")"
      alias="$(awk 'tolower($3)=="as"{print $4}' <<<"$line")"
      if [[ "$img" =~ ^\$\{?([A-Za-z_][A-Za-z0-9_]*)\}?$ ]]; then
        name="${BASH_REMATCH[1]}"
        default="$(sed -n -E "s/^ARG ${name}=//;T;p;q" "$f" | tr -d "\"'")"
        if [[ -z "$default" ]]; then fail "FROM \${$name} has no ARG default: $(basename "$f"): $line"
        elif [[ "$stages" == *" $default "* ]]; then pass "FROM ARG $name defaults to an earlier stage: $(basename "$f"): $default"
        elif [[ "$default" == *@sha256:* ]]; then pass "FROM ARG $name defaults to a digest: $(basename "$f"): $default"
        else fail "FROM ARG $name default without digest: $(basename "$f"): $default"; fi
      elif [[ "$stages" == *" $img "* ]]; then :
      elif [[ "$img" == *@sha256:* ]]; then pass "FROM digest: $(basename "$f"): $img"
      else fail "FROM without digest: $(basename "$f"): $line"; fi
      if [[ -n "$alias" ]]; then stages="$stages$alias "; fi
    done < <(grep -E '^FROM ' "$f")
  done
}
