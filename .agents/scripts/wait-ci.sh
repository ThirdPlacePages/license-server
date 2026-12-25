#!/usr/bin/env bash
# Waits for the CI result of a pull request's head commit on Forgejo, through fj.
# Usage: .agents/scripts/wait-ci.sh <pull request number> [timeout in seconds, default 5400]
# Exits 0 when every check is green, 1 when one failed (the failed checks are listed) and 2 when
# the wait timed out or Forgejo could not be asked. A head commit with no check yet is waited for:
# the run starts a moment after the push. Set TPP_WAIT_CI_INTERVAL to change the 30-second poll
# and TPP_FORGE_REPOSITORY (owner/name) to name the repository instead of reading it from origin.
set -uo pipefail

pull_request="${1:-}"
timeout="${2:-5400}"
interval="${TPP_WAIT_CI_INTERVAL:-30}"

if [[ ! "$pull_request" =~ ^[0-9]+$ || ! "$timeout" =~ ^[0-9]+$ ]]; then
    echo "Usage: .agents/scripts/wait-ci.sh <pull request number> [timeout in seconds]" >&2
    exit 2
fi

repository="${TPP_FORGE_REPOSITORY:-$(git remote get-url origin 2>/dev/null | sed -E 's#\.git$##; s#.*[:/]([^/:]+/[^/]+)$#\1#')}"
if [[ ! "$repository" =~ ^[^/]+/[^/]+$ ]]; then
    echo "Cannot tell the repository from the origin remote. Set TPP_FORGE_REPOSITORY to owner/name." >&2
    exit 2
fi

ask() {
    fj api "repos/$repository/$1" -q "$2"
}

SECONDS=0
while true; do
    head="$(ask "pulls/$pull_request" .head.sha)" || head=""
    if [[ -z "$head" ]]; then
        echo "Could not read pull request #$pull_request of $repository." >&2
        exit 2
    fi

    state="$(ask "commits/$head/status" .state)" || state=""
    total="$(ask "commits/$head/status" .total_count)" || total=0

    if [[ "$total" == "0" || -z "$state" ]]; then
        echo "#$pull_request at ${head:0:9}: no check has reported yet."
    else
        echo "#$pull_request at ${head:0:9}: $state."
        case "$state" in
            success)
                exit 0
                ;;
            failure | error | warning)
                ask "commits/$head/status" '.statuses[] | select(.status != "success") | "  \(.context): \(.status)"' >&2 || true
                exit 1
                ;;
        esac
    fi

    if ((SECONDS >= timeout)); then
        echo "Timed out after ${timeout}s waiting for CI on #$pull_request." >&2
        exit 2
    fi
    sleep "$interval"
done
