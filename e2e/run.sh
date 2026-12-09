#!/usr/bin/env bash
# One command: node image (if missing) -> kind cluster -> webhook -> cases -> teardown.
#   e2e/run.sh selftest                       harness self-test against the stand-in webhook
#   e2e/run.sh cedar --webhook-image IMG      the Cedar cases against the real webhook image
#   e2e/run.sh cedar                          validate the Cedar policies, list the pending cases
# Other flags: see `python3 e2e/harness/run.py --help`.
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
if [ "${1:-}" = "cedar" ]; then
  "$here/validate.sh"
  case " $* " in
    *" --webhook-image "*) ;;
    *) exec python3 "$here/harness/run.py" "$@" ;;
  esac
fi
"$here/build-node-image.sh"
exec python3 "$here/harness/run.py" "$@"
