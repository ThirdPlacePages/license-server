#!/usr/bin/env bash
# Create a worktree at ../tpp_drm_worktrees/<branch, / -> -> ->
# per AGENTS.md parallel-work convention. Branch created off latest origin/main
# unless it already exists. With --detach the worktree has no branch: <label>
# only names the directory, and the worktree starts at <ref>.
set -euo pipefail

DETACH=false
if [[ "${1:-}" == "--detach" ]]; then
    DETACH=true
    shift
fi

if [[ $# -lt 1 ]]; then
    echo "Usage: $0 <branch-name> [base-ref]" >&2
    echo "       $0 --detach <label> [ref]" >&2
    echo "Example: $0 task/epub-encryption/integration" >&2
    exit 1
fi

BRANCH="$1"
BASE_REF="${2:-origin/main}"

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
WORKTREES_ROOT="$(cd "$REPO_ROOT/.." && pwd)/tpp_drm_worktrees"
DIR_NAME="${BRANCH//\//-}"
WORKTREE_PATH="$WORKTREES_ROOT/$DIR_NAME"

if [[ -e "$WORKTREE_PATH" ]]; then
    echo "Worktree already exists: $WORKTREE_PATH" >&2
    exit 1
fi

mkdir -p "$WORKTREES_ROOT"

git -C "$REPO_ROOT" fetch origin

if [[ "$DETACH" == true ]]; then
    echo "Creating detached worktree $BRANCH at $BASE_REF."
    git -C "$REPO_ROOT" worktree add --detach "$WORKTREE_PATH" "$BASE_REF"
elif git -C "$REPO_ROOT" show-ref --verify --quiet "refs/heads/$BRANCH"; then
    echo "Branch $BRANCH exists locally, reusing it."
    git -C "$REPO_ROOT" worktree add "$WORKTREE_PATH" "$BRANCH"
elif git -C "$REPO_ROOT" show-ref --verify --quiet "refs/remotes/origin/$BRANCH"; then
    echo "Branch $BRANCH exists on origin, checking it out."
    git -C "$REPO_ROOT" worktree add "$WORKTREE_PATH" -b "$BRANCH" "origin/$BRANCH"
else
    echo "Creating new branch $BRANCH from $BASE_REF."
    git -C "$REPO_ROOT" worktree add "$WORKTREE_PATH" -b "$BRANCH" "$BASE_REF"
fi

echo "Worktree ready: $WORKTREE_PATH"
