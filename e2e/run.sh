#!/usr/bin/env bash
# One command: node image (if missing) -> kind cluster -> webhook -> cases -> teardown.
#   e2e/run.sh selftest                       harness self-test against the stand-in webhook
#   e2e/run.sh cedar --webhook-image IMG      the Cedar cases against the real webhook image
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
case " $* " in *" cedar "*) case " $* " in *--webhook-image*) ;; *) exec python3 "$here/harness/run.py" "$@";; esac;; esac
"$here/build-node-image.sh"
exec python3 "$here/harness/run.py" "$@"
