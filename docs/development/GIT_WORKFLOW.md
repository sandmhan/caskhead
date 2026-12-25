# GitFlow

## Standard delivery

main = released; develop = integration. feature/<issue>-slug and bugfix/<issue>-slug from develop, PR back to develop. release/X.Y.Z from develop, stabilization only, PR to main then merge main back into develop. hotfix/X.Y.Z from main, PR main then merge main into develop and active release if applicable. Use merge commits for release/hotfix/backmerge to preserve ancestry; feature squash permitted with Conventional Commit title. No direct pushes or force pushes to main/develop. Protect branches. Feature and bugfix PRs to develop use independent Pi approval and mandatory CI rather than human review. The delivery job integrates the reviewed SHA automatically. Release and main remain owner-controlled. Small PRs with requirement IDs and evidence. SemVer annotated vX.Y.Z tags on main release commit only; never retag. Pre-release v0.x or rc tags allowed with documented semantics. Conventional Commits feat/fix/docs/test/refactor/build/ci/chore, breaking change footer. Do not commit generated data or secrets.

## UI redesign branches

`ui/redesign` is the separate redesign integration branch. Incremental `ui/*` redesign PRs may target only `ui/redesign` or a still-unmerged PR branch in a stack rooted at `ui/redesign`. After a stack base merges, retarget to `ui/redesign` or another qualifying unmerged base before proceeding. Never target `develop` or `main`, use `feature/*` or `bugfix/*` delivery branches, or invoke `review-push` for this lane. Redesign integration is by PR only, with no direct pushes to the redesign base. The owner alone moves drafts to ready and merges. Any later promotion outside this lane requires separate owner authorization; standard develop delivery is unchanged.

Start with the [G0 proposal and mockups](../ui-redesign/README.md) in a docs-and-visuals-only draft PR. Follow the [redesign execution procedure](AGENT_WORKFLOW.md#ui-redesign-execution) for exact-head owner approval, including when GitHub prevents self-review.
