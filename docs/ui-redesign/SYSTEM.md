# Visual system · paper and charcoal

Historical proposal for the new surface only; the [legacy ledger](../design/DESIGN_SYSTEM.md) stayed intact during comparison. Use the [embedded CSS](../../frontend/owner/owner.css) for implemented values. Names below denote semantic roles, not Tailwind palette numbers. Map once to CSS custom properties and theme utilities, including shadcn foreground/background, primary, ring and destructive pairs. Never inherit a component's demo colors or its default density.

| Role | Paper | Night | Use |
| --- | --- | --- | --- |
| canvas | `#F8F6F1` | `#20221F` | Continuous page, including rail |
| surface | `#FFFEFA` | `#2A2D29` | Input, raised sheet, selected reading area |
| ink | `#252722` | `#F5F2EA` | Titles, labels, values |
| quiet ink | `#606259` | `#BEC1B6` | Captions, units, hints; never lower opacity |
| action / focus | `#914720` | `#F2B686` | Primary fill, underlined links, focus outline |
| on action | `#FFFFFF` | `#252722` | Filled button text and icon |
| selected wash | `#EFE6DB` | `#39362E` | Current row or rail item, paired with ink and marker |
| hairline | `#DEDAD1` | `#434740` | Decorative separators only |
| control edge | `#797970` | `#999E93` | Required field/button boundaries |
| problem | `#962F32` | `#FFADAB` | Error text/icon on canvas or surface |
| confirmed | `#356048` | `#ABD7B6` | Text confirmation with check, not a status dot alone |

Start with system color preference. Proposed System / Paper / Night control affects this window only; optional session storage for non-sensitive appearance choices, safe in-memory fallback. Follow OS changes only in System. Use matching native color scheme for controls, opaque backgrounds for menus, paper/black for print. Never invert or tint photos. Check actual hover, selected, disabled, error and focus states independently in both themes; don't use a decorative hairline to identify a control. Hover adds an underline or ink outline, pressed adds an inset edge, disabled includes an explanation. Use an offset 3 px ring with 3 px separation on solid ground, never directly on a photograph. Forced colors: keep system colors, borders and native outlines, not box shadows alone.

## Type, rhythm and materials

- Use local system fonts only. Display: `ui-serif`, Georgia, serif, normal or medium, natural spacing. UI: `system-ui`, sans-serif; 400 text, 500 labels, 600 actions. Reserve serif for the wordmark, screen title and bottle names. No uppercase paragraphs or faux small type. Tabular numerals for measures, monospaced wrapping for full IDs.
- At a 16 px root, title 40/48 desktop → 32/40 narrow; section 26/32 → 24/30; bottle 20/26; body and inputs 16/24; labels and table 14/20; caption 13/20. Implement in rem, permit text overrides and ascent differences. Reading width 62–70 characters. A second title line expands the row; never hide a distinguishing batch with ellipsis.
- Spacing scale 4, 8, 12, 16, 24, 32, 48, 64 px. Group label and value by 4, related controls by 8, fields by 16, groups by 24, chapters by 48. One fine vertical rule at the rail and horizontal rules between rows. Corners 6 px controls, 10 px sheets, round only small removable tags. Shadow only on overlays. No gradients, glass, faux wood, badge walls, metric tiles everywhere or floating action over text.
- Barrel: decorative 28 px outline with two hoops and curved staves drawn locally in CSS alongside the text Caskhead, hidden from assistive technology. Icons 18–20 px, consistent stroke, accompanying verb outside the icon. A single filled copper action per task region; secondary actions use ink text and a border. Destructive changes say exactly what changes, with a separate confirmation, never a color-only distinction.
- Let the label breathe: upright contained photograph, generous neutral surround, baseline shared across a shelf row, no cropping text or stock bottle substitutions. Soft fields and shadows in the demo illustration are not an instruction to mask or retouch user photos. Keep required actions and focus indicators off the photograph itself. A missing photo uses a small line silhouette and “No photo”; unchecked/failed previews say “Preview unavailable” instead. Caption the canvas with the purchase name and an accessible View photo control; supply text equivalents for relevant known label content. Opening a larger image is optional, never necessary to identify a record.

## Density and reflow

| Available CSS width | Composition | Behavior at the boundary |
| --- | --- | --- |
| ≥1200 px | 224 px rail; 40–64 px gutters; content up to 1440 px | 12 tracks with 24 px gaps; detail photo 5, text 7; keep forms ≤44 rem |
| 900–1199 | 184 px rail; 24 px gutters | 8 tracks, 16 px gaps; wrap toolbar before truncating text; stack detail when columns won't fit |
| 600–899 | Menu button replaces rail; 24 px gutters | 2 tracks where possible, filters in a sheet; actions follow summary |
| 320–599 | One reading column for forms and details; 16 px gutters | Narrow owner shelf can use two-up tiles with at least 176 px per tile and readable wrapping; use one column when that minimum is not met, including at 320 px. Paired entry is always one column. |

Break earlier for zoom or translation. Grid count follows **usable** content width, never a fixed device model. Comfortable default: table rows ≥56 px and cards padded 24 px. Compact table: ≥48 px with reduced whitespace, not smaller type or hit targets. Touch/coarse pointer defaults to comfortable. Reserve 44 × 44 CSS px minimum interactive area, including tag remove, disclosure and paging. Keep a gap between neighboring targets. Avoid pinned footers under virtual keyboards; respect safe areas. No gesture-only commands, drag requirement, parallax, automatic carousel or hover-only disclosure. Optional 120 ms color transitions; disable transitions, shimmer and decorative motion for reduced motion. Seasonal decoration stays opt-in, independent and non-obstructing.

## Interaction and language contract

Target WCAG 2.2 AA: 4.5:1 body text, 3:1 large text and essential non-text boundaries, clearly visible unobscured focus. Use landmarks, one h1, ordered headings, skip links for content/results/paging and a current-page marker. Navigation is links, not a menu widget. Use real labels and descriptions, native details, radio groups for mutually exclusive layouts, semantic table with caption and scope. Tab advances groups; arrows choose radio options; Enter follows links or reviews a form; Space operates a button. No global single-key shortcuts; preserve platform zoom, print, text editing and IME composition. Never bind Enter in notes to Save.

A dialog names its target, makes the background inert, starts at the heading or safest control, cycles Tab, closes with Escape or visible Cancel and restores its opener. Unsaved changes prompt Keep editing / Discard before leaving; default Keep. On navigation move focus to the destination heading; on updates announce a concise status without moving a user who has continued typing. Use a linked error summary and field hints with `aria-invalid` and `aria-describedby`; expand an invalid collapsed section first. One live region per task, polite for progress/success, alert for blocking errors. No important content only in a toast. Prefer native controls over custom primitives that inject styles or alter focus unexpectedly.

Start with English, extract all copy including accessible names, plurals, validation and unknown states as complete messages. Set document language and direction, use logical spacing, isolate bidirectional IDs and codes, mirror directional arrows only. Test +50% pseudo-localized strings, RTL, CJK, combining marks and byte limits. Preserve user text, whitespace and stored line endings; wrap, don't silently normalize. Localize display dates and numbers, not payloads: parse calendar dates without timezone shifts, label UTC instants, keep decimal strings exact, show currency code and explicit unit. USD dollars/cents and other currencies' **minor units** follow current controls. Unknown, none, 0 and not applicable are distinct. Validate against [accessibility procedures](../design/ACCESSIBILITY.md) with real input and readers as well as automated checks.
