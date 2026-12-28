# G1 · interactive cellar review

**Decision requested from @sandmhan:** review all sets below together on the exact G1 draft head. Does the paper shelf keep the labels legible, does night Overview read as a journal, and do purchase context and focus survive the move to narrow screens? G1 is not approved by these checks. No production, catalog, pairing or storage change. Later phases wait for personal exact-head approval.

[Compare the five approved G0 plates](../README.md) · [Run and test](../../../frontend/README.md) · [Dependencies and licenses](../../../frontend/DEPENDENCIES.md) · [Decision procedure](../REVIEW.md)

All images are actual WebKitGTK 2.54.3 viewport captures on Linux/Xvfb at 1×. Desktop 1440 × 1020, comfortable unless marked; narrow sizes below. Synthetic **owner** preview only, not paired entry. Fictional rows and original local portraits from [demo](../../../fixtures/demo/artwork/README.md); the front-end stages the authors' outlines on neutral fields. View photo preserves the full art. System-installed Liberation serif/sans, local Lucide line icons and original barrel and hills. No screenshot is used as UI.

Download `g1-gallery-<full head SHA>` from the **G1 synthetic review gallery** Actions run for #307. Extract, run `sha256sum -c SHA256SUMS` inside and open `index.html` offline. The links below show the same pinned originals. This one-off transfer checks the parent and unchanged frontend and demo inputs; it is not a new browser run. Artifacts expire, so retain a local copy.

Deletion removes captures from the current tree only. Owner: **squash merge** #307 after approval to keep the binary commits out of `ui/redesign` ancestry. This does not purge existing history or clones; pinned links depend on GitHub retaining the source commit.

## A · Night Overview

![Overview: inventory strip, styles, flavors, recent tastings and separate currencies](https://raw.githubusercontent.com/sandmhan/caskhead/31faeb47200c9c6675618730fadaf4b9039aea07/docs/ui-redesign/g1/overview.png)

The unfiltered fixture snapshot keeps four currencies separate, an unknown cost distinct from zero, and a numeric key beside the ring. Open a recent tasting to see its purchase. View all explores the synthetic journal only. The summary is fixed, not derived from the visible shelf. No unsupported writes or invented API.

## B · Collection

![Paper shelf](https://raw.githubusercontent.com/sandmhan/caskhead/31faeb47200c9c6675618730fadaf4b9039aea07/docs/ui-redesign/g1/collection.png)
![Night shelf](https://raw.githubusercontent.com/sandmhan/caskhead/31faeb47200c9c6675618730fadaf4b9039aea07/docs/ui-redesign/g1/night.png)
![Paper cards](https://raw.githubusercontent.com/sandmhan/caskhead/31faeb47200c9c6675618730fadaf4b9039aea07/docs/ui-redesign/g1/cards.png)
![Paper table](https://raw.githubusercontent.com/sandmhan/caskhead/31faeb47200c9c6675618730fadaf4b9039aea07/docs/ui-redesign/g1/table.png)

Compare the two Starlit Rye suffixes, locations and quantities. Search `Starlit`, use Filters → Opened, clear and switch layouts with arrow keys. Demo search is immediate; sort and eight-row pages use all 14 local fixtures, not a proposed change to server ordering or page size. Filled stars denote existing favorite tags, not toggles. No placeholder ellipsis menus, catalog or unavailable rail destinations. Add bottle opens a read-only sample purchase review, not entry. No Add action on Overview.

## C · Purchase and journal (paper)

![Opened Starlit Rye purchase and history](https://raw.githubusercontent.com/sandmhan/caskhead/31faeb47200c9c6675618730fadaf4b9039aea07/docs/ui-redesign/g1/details.png)
![Complete synthetic portrait](https://raw.githubusercontent.com/sandmhan/caskhead/31faeb47200c9c6675618730fadaf4b9039aea07/docs/ui-redesign/g1/photo.png)
![New tasting with optional rating, tags and notes disclosure](https://raw.githubusercontent.com/sandmhan/caskhead/31faeb47200c9c6675618730fadaf4b9039aea07/docs/ui-redesign/g1/tasting.png)
![Frozen tasting review](https://raw.githubusercontent.com/sandmhan/caskhead/31faeb47200c9c6675618730fadaf4b9039aea07/docs/ui-redesign/g1/review.png)

Open the first purchase, Tab to View photo, press Enter then Escape, Tab to Add tasting. The photo control and its focus ring now sit below the well rather than over the image. Unlike G0, there is no edit-saved-note contract or pencil. The example typed during testing echoes an existing note to compare typography. Exact rating plus Clear replaces the slider. Try `10.1`, follow the error, clear to Unrated or enter `0`, add tags with Enter, review, then Keep editing. Cancel a dirty draft to see the discard prompt. Finish preview makes no write. Back returns to the chosen result. Full purchase ID is visible; editing volume, releases and metadata is outside this step.

## D · Narrow navigation and reflow

| Paper | Night |
| --- | --- |
| ![414 × 908 owner shelf](https://raw.githubusercontent.com/sandmhan/caskhead/31faeb47200c9c6675618730fadaf4b9039aea07/docs/ui-redesign/g1/paper-414.png) | ![414 × 908 owner shelf](https://raw.githubusercontent.com/sandmhan/caskhead/31faeb47200c9c6675618730fadaf4b9039aea07/docs/ui-redesign/g1/night-414.png) |
| ![390 × 908 owner shelf](https://raw.githubusercontent.com/sandmhan/caskhead/31faeb47200c9c6675618730fadaf4b9039aea07/docs/ui-redesign/g1/mobile.png) | ![390 × 908 owner shelf](https://raw.githubusercontent.com/sandmhan/caskhead/31faeb47200c9c6675618730fadaf4b9039aea07/docs/ui-redesign/g1/night-mobile.png) |

![Night menu at 390 × 908](https://raw.githubusercontent.com/sandmhan/caskhead/31faeb47200c9c6675618730fadaf4b9039aea07/docs/ui-redesign/g1/menu.png)

At 390 px the gutter between portraits tightens to keep two 176 px tiles. Below that minimum the shelf stacks. Menu contains the theme shortcut. Settings replaces the unimplemented Wishlist tab. The editor hides fixed bottom navigation to keep controls accessible. At 320 × 820 the table scrolls inside a focusable region; dialog contents scroll independently.

| Paper · 320 × 820 | Paper · 320 × 820 |
| --- | --- |
| ![Single column shelf](https://raw.githubusercontent.com/sandmhan/caskhead/31faeb47200c9c6675618730fadaf4b9039aea07/docs/ui-redesign/g1/small.png) | ![Table](https://raw.githubusercontent.com/sandmhan/caskhead/31faeb47200c9c6675618730fadaf4b9039aea07/docs/ui-redesign/g1/small-table.png) |
| ![Purchase](https://raw.githubusercontent.com/sandmhan/caskhead/31faeb47200c9c6675618730fadaf4b9039aea07/docs/ui-redesign/g1/small-detail.png) | ![Unrated review with mixed scripts](https://raw.githubusercontent.com/sandmhan/caskhead/31faeb47200c9c6675618730fadaf4b9039aea07/docs/ui-redesign/g1/small-review.png) |

## E · Token and control sheet

[Role map](../SYSTEM.md) → [implemented variables](../../../frontend/style.css). Canvas / surface / ink: `#f8f6f1` / `#fffefa` / `#252722` and `#20221f` / `#2a2d29` / `#f5f2ea`. Copper action and focus `#914720` / `#f2b686`. The slightly deeper rail, larger desktop title and distinct control borders prioritize G0 composition and contrast. System follows the OS unless overridden; theme and density live only in memory. This is not seasonal mode.

![Paper comfortable](https://raw.githubusercontent.com/sandmhan/caskhead/31faeb47200c9c6675618730fadaf4b9039aea07/docs/ui-redesign/g1/Paper-Comfortable.png)
![Paper compact](https://raw.githubusercontent.com/sandmhan/caskhead/31faeb47200c9c6675618730fadaf4b9039aea07/docs/ui-redesign/g1/Paper-Compact.png)
![Night comfortable](https://raw.githubusercontent.com/sandmhan/caskhead/31faeb47200c9c6675618730fadaf4b9039aea07/docs/ui-redesign/g1/Night-Comfortable.png)
![Night compact](https://raw.githubusercontent.com/sandmhan/caskhead/31faeb47200c9c6675618730fadaf4b9039aea07/docs/ui-redesign/g1/Night-Compact.png)

## F · State samples (night compact)

Settings → Collection states opens each specimen. These are explicit previews, not network simulations. The search no-match state is also reachable by typing an absent name.

![Loading](https://raw.githubusercontent.com/sandmhan/caskhead/31faeb47200c9c6675618730fadaf4b9039aea07/docs/ui-redesign/g1/Loading.png)
![Empty](https://raw.githubusercontent.com/sandmhan/caskhead/31faeb47200c9c6675618730fadaf4b9039aea07/docs/ui-redesign/g1/Empty.png)
![Error](https://raw.githubusercontent.com/sandmhan/caskhead/31faeb47200c9c6675618730fadaf4b9039aea07/docs/ui-redesign/g1/Error.png)
![Filter conflict](https://raw.githubusercontent.com/sandmhan/caskhead/31faeb47200c9c6675618730fadaf4b9039aea07/docs/ui-redesign/g1/Conflict.png)

## Validation and limits · AC-01, prototype portions of AC-19 and AC-22

- `npm ci --offline --ignore-scripts` with primed cache, `npm run build`, `npm test` with gallery output and `npm audit --ignore-scripts` (zero reported advisories). No Rust, production renderer or packaging changes. Exact commands and browser setup in the [frontend guide](../../../frontend/README.md).
- Real browser keyboard paths through sample Add, status filter, radio layouts, detail/photo, tasting validation and review; pointer interactions, Escape, modal cycling, opener and result focus, discard protection, tag entry and mixed Arabic/CJK/combining text. Resized a draft to 720 × 510; checked document width at captured sizes. Table rows measured 56/48 CSS px. Calculated minimum text and edge contrast across tested CSS token pairs: paper 5.02:1 and 3.55:1, night 6.60:1 and 4.40:1. Not a full rendered contrast or screen-reader audit.
- Header matches `src/web/owner.rs`; private MiniBrowser with non-loopback proxy pointed at a closed port, local resource assertions and CSP checks. WebKit attempts its own favicon, blocked as intended. No injected style nodes or attributes at capture. Not a host network namespace test or native owner authentication test.
- Remaining: physical touch, actual 200% browser zoom, forced colors, reduced-motion OS preference, assistive technology, localization and other platforms. No motion effects, persistence, real drafts, saved notes, restore, delivery or performance claims. The prototype does not implement every field, byte limit, failure recovery or history rule. Revert by stopping the local preview and returning to the unchanged application. No migration.
