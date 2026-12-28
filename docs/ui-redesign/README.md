# Caskhead · a personal cellar

**Historical G0 planning dossier.** The redesign became the default in [PR #324](https://github.com/sandmhan/caskhead/pull/324). See the [current owner UI and fallback](../user/OWNER_UI.md) for launch instructions. The [G1 prototype](g1/README.md), [G2 embedded read](g2/README.md) and [G8 qualification record](g8/README.md) describe their respective review builds, not the current support matrix.

The original baseline was `ui/redesign` = `origin/develop` at `ddc6ee545b44ea40949e2ecd0c033bd2eceb4d40`. The requests, decisions and pending statuses in the G0–G8 records apply to those milestones only. For current work follow [development PR review](../development/AGENT_WORKFLOW.md#development-pr-review).

Find a bottle by sight, distinguish two purchases of the same release, and record an impression before it fades. Collection opens first. The photograph and the name get the most space; software controls step back until needed. Overview is for reflection, not the price of entry. The quiet rail and barrel mark belong to the owner window, not to a paired phone.

## G0 · one set, five required plates

Review all five static design mockups **on this draft PR's exact head**, not a working copy or an earlier discussion. They are not screenshots of the app or evidence of browser behavior.

| Plate | What to decide |
| --- | --- |
| [Collection](mockups/collection.png) | Paper desktop shelf. Is there room for labels, search, a clear Add action and two distinct Starlit Rye purchases? Cards and Table are shown as selectors; the shelf order and eight-per-page composition are illustrative. |
| [Bottle details](mockups/details.png) | Paper desktop detail. Does the photo lead while the opened Tasting Shelf purchase, its volume, cost and notes remain distinct from the shared release? |
| [Overview dashboard](mockups/dashboard.png) | Night desktop. Do inventory, flavor bars, recent tastings and separate currency totals read like a cellar journal rather than a sales dashboard? |
| [Mobile](mockups/mobile.png) | Paper narrow **authenticated owner** view, not paired LAN entry. Is search, add and layout selection usable at this width? |
| [Tasting](mockups/tasting.png) | Paper desktop editor. Is bottle context clear and is the optional rating subordinate to the notes? This depicts a possible edit of an existing note, not an available operation. |

The desktop plates are 2160 × 1530 pixels (1440 × 1020 composition); the narrow plate is 828 × 1816 (414 × 908). They use [fictional demo records](../../fixtures/demo/generate.py) and [original local bottle illustrations](../../fixtures/demo/artwork/README.md), clipped to stage the portraits on soft backgrounds in the artwork only. The barrel and rail line art are decorative. No real bottle photos, external assets, credentials, or font files are included. The colors and system-font stand-ins illustrate direction; production layout, contrast, and interaction still require qualification. See [plate-to-product boundaries](EXPERIENCE.md#plate-to-product-boundaries).

**Original G0 gate.** This milestone required the owner to review the complete visual set on the exact draft head before dependent work or merge. The [historical procedure](REVIEW.md) preserves the request format and decision criteria. For current branch routing and promotion boundaries see [UI redesign execution](../development/AGENT_WORKFLOW.md#ui-redesign-execution).

## Reading order

1. [Experience](EXPERIENCE.md) — information architecture, layouts, journeys and wireframes for states beyond the plates.
2. [Visual system](SYSTEM.md) — paper and night tokens, type, density, input, accessible behavior and localization.
3. [Requirements and acceptance](REQUIREMENTS.md) — what exists, what changes and how to judge parity against F01–F18 and N01–N07.
4. [Technical proposal](TECHNICAL.md) — React boundary, existing Axum contracts, proposed gaps, native policy and offline builds.
5. [Delivery and rollback](PHASES.md) — phases 0–9, evidence and stop conditions.

The [charter](../PROJECT_CHARTER.md), [requirements](../PRODUCT_REQUIREMENTS.md) and [roadmap](../ROADMAP.md) still govern the product. Compare [implemented controls](../user/CASKHEAD.md), [screen targets](../design/UI_SPECIFICATION.md) and [qualification gaps](../ACCEPTANCE.md). This proposal does not change those records. All examples, fixtures, captures and review evidence must be synthetic; no real cellar, secrets or third-party runtime content.
