---
name: task-complete
description: Stage 5 of the task workflow. After /task-review has merged a task into main, remove the task's worktrees, local and remote branches and leftover PRs. Use once /task-review has merged a task, or when invoked as /task-complete <task>.
argument-hint: "<task>"
---

# Complete

Leave no trace of the task behind except the code, the docs and its row in `.tasks/completed.md`, which `/task-review` added in the task's last commit.

## 1. Check

1. `git fetch origin --prune`. The task's PR must be merged: `fj pr list -H task/<task>/integration -s closed --paginate` names it, and `fj api repos/<owner>/<repo>/pulls/<number> -q .merged` must print `true` (`<owner>/<repo>` is the path of the `origin` remote). If it is not, stop and send the user back to `/task-review <task>`.
2. On `origin/main`, `.tasks/completed.md` must have the task's row and `.tasks/<task>/` must be gone. If not, stop and report what is missing.

## 2. Clean up locally

1. List the task's worktrees with `git worktree list`. Remove each one with `.agents/scripts/rm-worktree.sh <branch>`. If a worktree has uncommitted changes, look at them before doing anything else. Unexpected work is something to report, not something to force away.
2. Delete the task's local branches with `git branch -d task/<task>/...`. Use `-D` only for a branch whose PR Forgejo shows as merged, because squash merges make `-d` refuse.
3. Run `git worktree prune`. Remove anything else the task left under `../tpp_drm_worktrees/`.

## 3. Clean up remotely

1. List the task's branches with `git ls-remote --heads origin 'task/<task>/*'`.
2. Delete a branch only when its PR is merged, or when its tip is an ancestor of `origin/main` (`git merge-base --is-ancestor`). Use `git push origin --delete <branch>`.
3. Do not delete a branch that is neither. Report it, with its open PR if it has one, and ask the PO what to do with it.

## 4. Report

Report the worktrees and branches removed, and anything left behind and why.
