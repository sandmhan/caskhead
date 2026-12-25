# Screen design and implementation status

This document records the screen design. Use the [Caskhead reference](../user/CASKHEAD.md#desktop-screens) for implemented controls and [Acceptance](../ACCEPTANCE.md) for qualification. A design target is not evidence of implementation or release readiness.

| Screen | Implemented | Design targets not documented as available |
| --- | --- | --- |
| Collection | Search, advanced filters, applied scope, pagination, card and shelf layouts, editable purchase and release controls, photos, print and CSV. | Separate catalog browser and table layout. |
| Bottle entry and history | Separate new-release and reuse forms, explicit review, save and add next on desktop; tasting history includes a purchase-date event when known. | A dedicated general bottle-detail page; card actions and selected-record panels serve those tasks today. |
| Dashboard | Status, currency totals, proof, recent entries, category and flavor summaries, and local insights. Numeric alternatives accompany charts. | Add/import guidance from all empty states; the dashboard offers add, while the collection may offer CSV import. |
| Phone | PIN, optional barcode and label capture/file selection, catalog choice or manual entry, purchase fields, review and save. | QR entry and physical Android/iOS qualification. |
| Private tools | Tasting notes and tags, wishlist conversion, blind flight score sheet and explicit reveal, infinity composition/ledger, collectible set slots and completion. | No separate participant device/session; the host controls the anonymous display. |
| Settings and transfers | Desktop disconnect, full backup and collector shortcuts; browser sign-out and conditional phone controls. CSV import has preview and explicit duplicate policy. Print omits private purchase fields by default. | A settings editor for data paths, units, currencies or theme and a GUI ZIP restore. Those paths and native launches are configured outside the UI; restore is CLI-only. |

Keep editor errors linked to their fields, preserve keyboard focus without stealing it on late replies, and require confirmation for destructive or durable changes. Keep configuration and sensitive actions out of phone entry. See the [design system](DESIGN_SYSTEM.md) and [accessibility procedures](ACCESSIBILITY.md).
