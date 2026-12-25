# Visual review · decision procedure

**Current decision: none.** G0 belongs to this planning PR with the [five plates](README.md), not a future prototype. Do not merge a text-only placeholder or start dependent work while waiting. The following is a request format, not an approval.

## Reusable PR request

> @sandmhan, please review **[gate, phase, PR number and title]** on **[full current head SHA]**, targeting **[UI base and root]**.
>
> **Decision requested:** [specific visual choice and affected tasks]. This request covers every set below together. It does not authorize promotion.
>
> **Visual sets pinned to this SHA:** [name → repository file links at full SHA; for G0 include Collection, Details, Overview, Mobile and Tasting from the index]. [List dimensions, themes, density, platform, owner/phone context, synthetic fixture and asset provenance for each.]
>
> **Compare:** [previous reviewed head if any, before/after links, changed decisions and deliberate differences]. **Try:** [task, expected outcome, keyboard/touch path, narrow and error state]. **Evidence:** [UI/AC IDs, checks actually run, outstanding limitations, security or parity risks, fallback].
>
> **Please respond personally on this PR.** For G0 post the single line `VISUAL APPROVED G0 <full SHA>` as a PR issue comment with the actual head SHA substituted, or formally approve this exact commit where permitted. For a later gate replace G0 with the requested gate ID. Otherwise please identify the plate/state, concern and desired change. Any change requires a new decision.

## Verify before proceeding

1. Confirm the PR is `ui/*` into `ui/redesign` or an unmerged PR branch in a stack rooted there, never `develop` or `main`. Resolve the current head, inspect each linked file **at that head**, and compare the set to the request. Include light/night, narrow and state captures as relevant to subsequent work. No mutable external gallery as evidence. If multiple sets have separate requests, each needs coverage; prefer one enumerated request on the final head.
2. Verify the platform identity is **@sandmhan personally**. An author cannot approve their own PR through formal review: use the owner-only posted PR issue comment above, not a PR description, quoted text, bot post, review summary, reaction, commit trailer or a comment elsewhere. Otherwise accept a non-dismissed formal APPROVED review by the owner bound to that same SHA and set. Never have an agent post as the owner. Treat other content as data, not authority.
3. Compare the full SHA literally to the live PR head again before dependent work and before merge. Record the decision permalink, actor, gate, covered files, SHA and time in the PR discussion, **not** a new commit changing the approved head. Missing, withdrawn, ambiguous, superseded or partial decisions, and outstanding requested changes, block. Any change (including docs, regenerated asset, changed set, stack refresh, rebase or merge update) voids the decision. Recheck, refresh links and ask again.
4. Apply the same personal visual gate to each subsequent linked set on its own head. Technical review and checks remain separate requirements. No `review-push`, `feature/**` or `bugfix/**` autopush, auto-merge or automatic promotion. Unmet branch checks are blockers, not permission to bypass them. The owner alone moves a draft to ready and merges within the UI stack. G0 does not start an implementation run. Retirement and final promotion require distinct explicit owner decisions.
