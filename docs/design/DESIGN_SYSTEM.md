# Design system

The [redesigned owner UI](../user/OWNER_UI.md) uses the [Paper/Night design direction](../ui-redesign/SYSTEM.md) and the [embedded owner stylesheet](../../frontend/owner/owner.css). Check its actual controls and contrast rather than treating the G0 mockups as implementation. The styles and collection controls described below are the legacy baseline; specialist pages and the separate phone entry use their own local styles.

## Private cellar ledger

The owner interface should feel like a considered private ledger, not a retail storefront. Use warm ivory and ink in light mode and charcoal with amber in dark mode. Burnished copper is reserved for links, focus and actions. A small barrel-head mark is drawn with CSS beside the Caskhead wordmark; it is decorative and never conveys status. Do not use wood texture, external fonts or network assets for interface decoration. Saved bottle photos are private collection content, not UI assets.

The owner stylesheet (`src/web/owner/collection.css`) uses system sans-serif for controls, labels and body copy, and a restrained system serif for the wordmark and headings. Headings establish hierarchy through size, weight and spacing, rather than decoration. Layout follows a 4/8 px rhythm, with generous section spacing, 8 px card corners, quiet borders and consistent alignment. Collection cards retain distinct release and bottle identities. A shorter display must still expose the full value for copying and exact comparison; long values wrap and identifying whitespace is preserved. Controls and labels remain understandable without color. The compact header and wrapping navigation work across desktop and narrow screens; grids collapse to one column when needed. Dashboard tables, forms, dialogs and legacy unclassed owner markup share the same palette and typography.

Collection leads with search and the add link. Native disclosures group advanced filters, collector tools, print/export and specialist bottle actions; tasting is directly on the card. Check that summaries remain keyboard operable and that validation opens a closed disclosure before focusing its invalid field.

Shelf view can promote a saved photo without changing the applied scope or actions. Optional Christmas decorations must not cover controls or require motion. The native LAN entry router uses the same palette in its own local stylesheet (`src/web/mobile-entry.css`) for both pairing and bottle entry. The limited pairing-only router shows the shared wordmark text without loading entry assets.

## Tokens and interaction

| Token | Light | Dark | Purpose |
| --- | --- | --- | --- |
| `--background` | `#f8f4ec` | `#17191c` | Page |
| `--surface` | `#fffdf8` | `#22262b` | Cards and dialogs |
| `--text` | `#28231f` | `#f2eee8` | Body text |
| `--accent` | `#783d20` | `#e6b879` | Links, borders and focus |
| `--button-text` | `#ffffff` | `#17191c` | Text on filled accent buttons |

Use the semantic tokens rather than hard-coded colors for new owner components. Normal text and links target at least 4.5:1 against their actual background; large text and UI boundaries target 3:1. Controls have a preferred minimum 44 px touch target, visible keyboard focus, and no motion is needed to understand the interface. Keep focus outlines clear of clipping, and preserve the native `hidden` state. Empty, loading, error, success, disabled and conflict states must be expressed in text, not color alone. Charts need a textual or table alternative.

The source-level style tests check palette contrast and integration selectors, not rendered accessibility. Verify actual controls, boundaries, focus and both themes in a browser, including 320 CSS px and 200% zoom, as described in [Accessibility](ACCESSIBILITY.md). Human keyboard and screen-reader qualification remains separate.
