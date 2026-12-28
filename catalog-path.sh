#!/usr/bin/env bash
# Print only the canonical path. Never relabel the reference file or expose a
# second writable alias via the private collection mount. Linux launchers only.
set -euo pipefail
fail() {
    echo 'CASKHEAD_CATALOG needs an absolute readable Linux file outside ./data (no symlink, hard links, colon or control characters).' >&2
    exit 1
}
[[ $(uname -s) == Linux && ${CASKHEAD_CATALOG:-} == /* &&
   ! $CASKHEAD_CATALOG =~ [[:cntrl:]:] && ! -L $CASKHEAD_CATALOG &&
   -f $CASKHEAD_CATALOG && -r $CASKHEAD_CATALOG ]] || fail
catalog=$(realpath -e -- "$CASKHEAD_CATALOG" 2>/dev/null) || fail
data=$(realpath -e -- data 2>/dev/null) || fail
[[ ! $catalog =~ [[:cntrl:]:] && $catalog != "$data/"* &&
   $(stat -c %h -- "$catalog" 2>/dev/null) == 1 ]] || fail
printf '%s\n' "$catalog"
