# Screen design and implementation status

This document records screen boundaries for the [default owner UI](../user/OWNER_UI.md). See the [Caskhead reference](../user/CASKHEAD.md#desktop-screens) for controls and [Acceptance](../ACCEPTANCE.md) for qualification. A design target is not evidence of implementation or release readiness.

| Screen | Implemented | Design targets not documented as available |
| --- | --- | --- |
| Collection | Search, applied filters and sort, paged Shelf, Cards and Table, a selected-purchase preview and drill-in details. Print and CSV use all applied matches, not just the open page. | A separate release catalog browser. |
| Bottle entry and history | New-release and reuse drafts, explicit review, save and add next for new releases. Detail actions distinguish the purchase from its shared release. Tasting history includes a purchase-date event when known. | A general-purpose standalone detail URL. The collection has a detail view; some editors remain separate guarded documents. |
| Overview | Status, currency totals, proof, recent entries, category and flavor summaries, and local insights from the unfiltered collection. Numeric alternatives accompany charts. The original Dashboard remains available. | Add/import guidance from all empty states. |
| Phone | PIN, optional barcode and label capture/file selection, catalog choice or manual entry, purchase fields, review and save. | QR entry and physical Android/iOS qualification. |
| Private tools | Tasting notes and tags, wishlist conversion, blind flight score sheet and explicit reveal, infinity composition/ledger, collectible set slots and completion. | No separate participant device/session; the host controls the anonymous display. |
| Settings and transfers | Window disconnect or browser sign-out, System/Paper/Night appearance and a separate Christmas option. Transfers links to CSV preview and full backup where files are supported; print omits private purchase fields. Pairing controls are conditional on the standalone opt-in phone listener, unavailable in containers and private windows. | A settings editor for data paths, default units or currencies, and a GUI ZIP restore. Restore is CLI-only. |

Keep editor errors linked to their fields, preserve keyboard focus without stealing it on late replies, and require confirmation for destructive or durable changes. Keep configuration and sensitive actions out of phone entry. See the [design system](DESIGN_SYSTEM.md) and [accessibility procedures](ACCESSIBILITY.md).
