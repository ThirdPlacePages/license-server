---
name: task-complete
description: Stage 5 of the task workflow. After /task-review has merged a task into main, remove the task's worktrees and branches. Use once /task-review has merged a task, or when invoked as /task-complete <task>.
argument-hint: "<task>"
---

# Complete

Leave no trace of the task behind except the code, the docs and its row in `.tasks/completed.md`, which `/task-review` added in the task's last commit.

## 1. Check

1. The task must be merged: `git merge-base --is-ancestor task/<task>/integration main` succeeds. If it does not, stop and send the user back to `/task-review <task>`.
2. On `main`, `.tasks/completed.md` must have the task's row and `.tasks/<task>/` must be gone. If not, stop and report what is missing.

## 2. Clean up

1. List the task's worktrees with `git worktree list`. Remove each one with `.agents/scripts/rm-worktree.sh <branch>`. If a worktree has uncommitted changes, look at them before doing anything else. Unexpected work is something to report, not something to force away.
2. Delete the task's branches with `git branch -d task/<task>/...`. Never use `-D`: a branch that `-d` refuses is not merged, so report it and ask the PO what to do with it.
3. Run `git worktree prune`. Remove anything else the task left under `../tpp_drm_worktrees/`.

## 3. Report

Report the worktrees and branches removed, and anything left behind and why.
