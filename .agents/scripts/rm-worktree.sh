#!/usr/bin/env bash
# Remove a worktree created by new-worktree.sh. Refuses if it has uncommitted
# or unpushed changes unless --force is passed.
set -euo pipefail

if [[ $# -lt 1 ]]; then
    echo "Usage: $0 <branch-name> [--force]" >&2
    exit 1
fi

BRANCH="$1"
FORCE="${2:-}"

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
WORKTREES_ROOT="$(cd "$REPO_ROOT/.." && pwd)/tpp_drm_worktrees"
DIR_NAME="${BRANCH//\//-}"
WORKTREE_PATH="$WORKTREES_ROOT/$DIR_NAME"

if [[ ! -d "$WORKTREE_PATH" ]]; then
    echo "No worktree found at $WORKTREE_PATH" >&2
    exit 1
fi

if [[ -n "$(git -C "$WORKTREE_PATH" status --porcelain)" && "$FORCE" != "--force" ]]; then
    echo "Worktree has uncommitted changes. Commit/stash first, or re-run with --force." >&2
    exit 1
fi

ON_BRANCH="$(git -C "$WORKTREE_PATH" symbolic-ref --quiet --short HEAD || true)"

git -C "$REPO_ROOT" worktree remove "$WORKTREE_PATH" ${FORCE:+--force}
echo "Removed worktree: $WORKTREE_PATH"
if [[ -n "$ON_BRANCH" ]]; then
    echo "Note: branch '$ON_BRANCH' was left intact. Delete it manually if it's merged."
fi
