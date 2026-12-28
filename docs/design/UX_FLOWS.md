# User experience flows

## Implemented paths

- **First owner launch:** Open the private Nix desktop window or [sign in to the loopback browser service](../user/OWNER_UI.md) → see Collection → review and save a bottle → return to Collection. File-capable modes link to the separate raw CSV import from **Transfers**.
- **Returning owner:** Search or filter → **Apply** → open the intended purchase from Shelf, Cards or Table → review and save → return to the same applied scope. An edit can exclude that purchase from the current scope. Use the full Bottle ID to distinguish matching purchases. A stale edit requires a fresh review; a lost response requires read-back, not another write.
- **Phone entry:** Start the explicit LAN service → sign in to the loopback owner page → open the printed URL on the phone → redeem the one-time PIN → scan, type or enter manually → review and save → check the collection. A known barcode can offer one or more catalog choices; an unknown barcode leaves manual entry available. Label reading is opt-in and proposals are editable. No QR code is displayed.
- **Portability:** Raw CSV picker → preview counts and errors → explicit duplicate policy → confirm → check report. Full backup → acknowledge privacy → prepare ZIP → save a new file → verify with CLI. Restore → verify and stage → recover into a new path (or explicitly replace a stopped collection) → reopen using the intended path.
- **Blind flight:** Host reviews eligibility and saves the order → shows anonymous numbered slots → scores privately → explicitly reveals → opens a separate results display. The anonymous sheet stays anonymous. The host can see the assignments; this is not cryptographic blindness.

## Design constraints

Keep unsaved forms in memory where possible; never silently retry a write. Review carries explicit target identity and revision when relevant. Preserve create identities and bind desktop CSV confirmation to the reviewed bytes. The original design called for idempotency keys for creates and imports; do not treat the current CSV preview token as a generic idempotency key. Check saved state after a lost response. On conflict, compare the reviewed and current values before reapplying; do not silently overwrite. Phone entry targets a single column without horizontal scrolling. If a pairing QR is introduced later, it must carry only the local URL, never the PIN. [Screen design and targets](UI_SPECIFICATION.md) · [Interface contracts](../architecture/API_CONTRACTS.md).
