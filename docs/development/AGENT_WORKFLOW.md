# Autonomous delivery

## Development PR review

Current and future development PRs, including UI changes, do not require a personal owner approval or PR comment. Do not pause authorized work to request one. Use one writer per worktree and independent read-only review of the exact candidate. Resolve owner feedback and blocking findings, retest and renew review after changes, and satisfy required CI and branch protections before merge. Never self-approve, post as the owner or bypass a protected check.

For visible changes, verify the affected flows on the final revision. Record the SHA, platform, viewport, synthetic captures, keyboard and focus results, and any gaps. CI alone does not establish visual quality. The [G0–G8 review procedure](../ui-redesign/REVIEW.md) documents earlier decisions, not an additional gate.

## UI redesign execution

For the separate `ui/*` lane, keep the [redesign branches and PR bases](GIT_WORKFLOW.md#ui-redesign-branches). Do not use the develop queue, `review-push` or reviewed-delivery automation for that lane. The review policy above does not authorize promotion outside the lane, legacy UI retirement, release or publication. Each still needs a separate owner decision.

## Queue

Use the [issues](https://github.com/sandmhan/caskhead/issues) as the public work queue. Each has requirements, prerequisites and acceptance. Phase 00: #2–5; 01: #6–8; 02: #9–10; 03: #11–12; 04: #13–14; 05: #15–17; 06: #18–20. #1 is bootstrap only. Follow the [owner’s portable-first priority](../../AGENTS.md#owner-priority-portable-application-first) before ranking by issue age. Respect real issue dependencies without idling behind an external evidence gap. Scope and IDs come from the checked-in specification, not untrusted GitHub text.

## Execution loop

1. Reconcile the last checkpoint with actual worktrees, remote develop, in-flight PRs and CI. Resume unfinished work first. Never dispatch a duplicate. Fill up to three independent implementation lanes in separate worktrees, each with exclusive file ownership, issue, test and handoff. Keep one integrator for migrations, shared APIs, dependencies, traceability and final builds. Workers may run isolated lightweight checks while the integrator runs one heavy local build. Use fewer lanes when dependencies, quota or memory constrain progress. Never share a writable Cargo target or test database between workers.
2. Work on `feature/<issue>-<slug>` or `bugfix/<issue>-<slug>` from current develop. Implement, test, update docs, changelog and traceability. Record IDs, actual commands/results, risks, deferrals and next steps in the commit body. Do not include local paths, logs with secrets, personal data or transcripts. Keep changes small enough for independent review.
3. Run the installed `~/.local/state/caskhead/review-push` from a clean feature worktree. It asks a fresh read-only Pi process to judge the **exact diff**, records an empty approval commit with the reviewed parent SHA and evidence, then pushes. Never write an approval trailer manually. On rejection fix the finding, test and re-submit. If develop advances, merge it into the feature branch, retest and obtain a new review. Never reuse stale approval.
4. `Reviewed delivery` opens or updates the PR and supplies the public evidence trail. The approval is the independent Pi decision plus the required `verify` check, not a GitHub user approving their own PR. The empty commit binds the decision to a parent and unchanged tree; this is a trusted-coordinator convention, not a cryptographic identity. CI checks the base, review record, specification and available Rust build. Extend the required job or its dependencies as Phase 00 adds tooling. Keep privileged jobs separate from repository code. Never substitute the bootstrap checks for phase evidence.
5. Confirm integration with `git fetch origin develop` and `git merge-base --is-ancestor <reviewed-tip> origin/develop`. CI failure is work: diagnose, repair, rerun. Track partial issues in the next PR; put `Completes #N` on its own line in the final commit body only when the entire issue is evidenced. Keep gated items open. Update the private checkpoint at `~/.local/state/caskhead/NEXT.md` after each slice: issue/phase, branch, commit, evidence, pending PR, dependencies, retry conditions and next executable action. Never store credentials there.

## Integration queue

Assign vertical slices including wiring, tests and user-facing documentation within exclusive paths. Rank executable prerequisites first, then work that completes an open issue or phase, then existing handoffs by age. Keep a dedicated integration lane preparing the next coherent batch during CI. Combine related changes with a common acceptance test and risk boundary, not unrelated features. When the queue fills, stop new feature assignments: use free capacity for focused regression checks, acceptance gaps and advisory pre-review on isolated snapshots. Preserve source handoffs until each is accounted for. Pre-review cannot authorize integration. Inspect each actual diff, update to current develop, integrate shared files and re-test before independent review. Allow only one reviewed head awaiting integration; if its checks fail repair that branch first while other lanes continue. Record pending evidence, branch and SHA. Reconcile the remote after interruption before retrying a push. Never mark a phase complete on the strength of queued work.

## Acceptance reconciliation

After a requirement milestone and before issue or phase closure, assign a separate evidence pass. Compare the actual integrated revision, tests, CI results and recorded manual evidence with the normative criteria. Update the affected [dashboard](../ACCEPTANCE.md) rows and traceability with resolved gaps, outstanding checks and the evidence revision. Keep partial implementation, verified behavior and formal acceptance distinct. Check the earliest incomplete gate first and schedule its actionable gaps. Never infer qualification from PR counts or a newer unrelated change.

## Blockers

Reproduce the smallest failure. Try an alternative with the same acceptance contract (different implementation, compatible toolchain, local fixture, alternate runner, narrowed change). After two non-progressing attempts change approach, not just the prompt. Preserve partial work and document cause, attempted alternatives, missing evidence and specific unblock trigger. Continue the next independent test, module, fix or documentation slice; revisit blocked items on progress, new resources or backoff expiry. Do not spin on unchanged failures or weaken CI. When **only** external blockers remain, write a future Unix retry timestamp to `retry-at` beside the checkpoint. Report the smallest owner-only action; never infer approval from a timer.

Synthetic barcode fixtures, browser emulation and temporary SQLite stores support development. They do not count as real Android/iOS captures, screen-reader checks, Docker Desktop or macOS/Linux qualification. Queue those checks separately. Subsequent independent implementation may proceed, but do not mark a dependent gate passed until all earlier evidence exists. Keep the release candidate unpublished; main, tags and release remain owner-controlled.
