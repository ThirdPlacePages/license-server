# Decisions for review

Critical decisions taken without the product owner during the unsupervised run that started on 2026-12-25. Each one can be reversed; "If you disagree" says what it costs.

| # | Phase | Decision taken | Why | If you disagree |
|---|---|---|---|---|
| R1 | all | Proposals, plans and integration branches are merged into local `main` without a per-merge approval. | `AGENTS.md` asks for your yes, and you asked for an unsupervised run. There is no remote, so nothing has left this machine. | Reset `main` to the commit before the merge you reject; each task is one `--no-ff` merge. |
| R2 | 0 to 1 | Implementation starts without your review of the Phase 0 architecture. | The idea (Phase 0, §11) asks for a stop and a review before Phase 1. The unsupervised run goal overrides it. | Review `docs/architecture/architecture-proposal.md` first; later phases follow it. |
