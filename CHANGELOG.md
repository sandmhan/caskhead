# Changelog

## [Unreleased]

### Added
- Browse saved wishes with `wishlist list`. Continue to older wishes with `--before` or use `--json` for scripts. Prices, notes and references stay out of the summary.
- Run `collection stats` for a private summary of stock, costs by currency, proof, categories, distilleries, ratings and flavors. Add `--json` for scripts. Missing values stay separate from zero.
- Add a sealed bottle with `collection add --yes`, creating a release or reusing the active release and revision reviewed in `collection list --json` or `collection search TERM --json`. Each purchase has its own size, date, location and cost.
- Recover a verified ZIP to a new directory with `restore FILE --to-new DIR --yes` or the library’s `storage::restore_new`. Both preserve the backed-up schema and photo history without replacing any existing folder. Use `--json` for a machine-readable confirmation or `restore FILE --preview` to verify without saving.
- Browse an existing collection with `collection list` or `collection search TERM`. Combine filters, sort and page through results, or add `--json` for scripts. Costs, locations and notes stay out of the results.
- Use `export --format json --output FILE` for a private, versioned snapshot with IDs, relationships and history. The unencrypted file includes blind flight assignments but no photos. Import version 1 into an existing empty collection with `import FILE --format json --yes`. Add `--json` for a machine-readable confirmation. Use a full ZIP for recovery.
- Preview raw CSV from the desktop collection, review record errors and choose whether to reject or skip existing bottle IDs. Confirmation requires the same file and a fresh preview. No phone import.
- Confirm a raw CSV import with `import FILE --yes --duplicates reject` or `--duplicates skip`. The CLI and library import atomically without overwriting existing records and report inserted and skipped counts after commit.
- Preview a raw Caskhead CSV with `import FILE --preview`. Get record numbers for invalid rows and bottle or release conflicts, with optional JSON output. Preview does not import data or choose how to handle duplicates.
- Choose **Collectible sets** on native desktop to create ordered slots, review bottle links and track completion. The same sets are available in the library. Archiving a bottle keeps the link but excludes it from completion. Schema 12 keeps a pre-upgrade snapshot, and full ZIP backups include the sets. No phone or CLI set editor yet.
- Choose **Print catalog** on native desktop to print all bottles matching the applied collection filters, in collection order. Only release name, brand, type and alcohol by volume are shown; costs, notes and filter text are omitted.
- Save private infinity bottles in the library. Transfer liquid from an opened bottle and record its source label and strength in the same transaction; withdraw from the blend without changing its sources. Full ZIP backups include the ledger, and the schema 11 upgrade keeps a rollback snapshot. No phone entry or CLI ledger commands yet.
- On native desktop, choose **Set up a blind flight** to filter opened bottles, review and save a draw of 2–24, check the private pouring order and show an anonymous score sheet in a separate tab. Record or clear scores privately. Confirming reveal closes scoring and unlocks a separate display of names and scores.
- Read private collection analytics in the library: bottle counts, recent entries, acquisition totals by currency, proof, catalog groups, ratings and flavor counts. Missing values stay separate from zero. No phone access.
- From the native desktop collection, review and save a private wish by name or for an active release without adding an owned bottle. Choose **View wishlist** to check saved wishes by ID, including retired releases and wishes already converted to bottles. Manual references appear as text only.
- Open **View dashboard** in the native desktop owner session to read bottle counts, recent entries, separate currency totals, proof, catalog groups, ratings and flavor tags. The dashboard shows unknown values without treating them as zero and ignores collection filters.
- Browse private tasting history from a desktop bottle card, including archived bottles. Check a tasting ID after an interrupted save.
- From the desktop collection, review and save a private dated tasting for one bottle, with an optional rating, observations and flavor tags.
- Save and read private wishes in the library. A wish can refer to an active catalog release or a draft name, with optional target price, rarity, date, notes and manual references. Full ZIP backups include saved wishes. Caskhead does not open references.
- Convert a saved wish to one owned bottle in the library or choose **Convert wish to a sealed bottle** on native desktop. The wish and actual purchase details stay separate, and full ZIP backups retain their link. There is no phone or CLI conversion.
- Choose **Save and add next** after reviewing a sealed bottle on desktop. After a successful save, it opens a blank form for a new release, not another bottle of the same release.
- Enter and review an optional purchase date and price when adding a sealed bottle to a new or existing release on desktop.
- Enter and review an optional price and currency on a paired phone, with or without a barcode match. Leave the price unknown and add it on desktop if you don’t want to send it over unencrypted HTTP.
- Print synthetic barcode and label cards and follow a [phone testing guide](docs/development/PHONE_CAPTURE.md) that checks camera capture separately from saved files. Android and iOS qualification is still pending.
- Build a separate native Nix package for optional label OCR with `nix build .#ocr --out-link result-ocr`. Supply your own trusted Tesseract and English model; the default package still runs without OCR.
- Enter and review an optional purchase date on a paired phone, whether entering a new release manually or adding a bottle to a barcode match.
- Enter and review optional age and ABV when adding a new release on a paired phone. Adding a bottle to a barcode match still leaves the existing release unchanged.
- Export spreadsheet-safe CSV to a new private file with `caskhead export --format csv --output FILE`. Optionally filter by a current tag or include archived bottles.
- Create an unencrypted ZIP with `caskhead backup --output FILE` without upgrading the collection or overwriting an existing backup.
- Verify a backup ZIP with `caskhead restore FILE --preview` without replacing the live collection.
- Add library checks for single-use phone PINs, rate limits and matching Host, Origin and CSRF values on entry writes. Reject duplicate or malformed phone credentials in request headers. Revoking phone access also cancels any pending PIN. The library’s separate phone router serves a PIN entry page and exchanges a PIN for a session cookie and a separate CSRF token. On the opt-in loopback router, the signed-in owner can generate a PIN or revoke access from the account page. On the optional entry router, a paired phone can review, edit and explicitly save a new release and sealed bottle together. Native `serve --owner --lan IP:PORT --accept-plaintext` enables phone entry on trusted private Wi-Fi only. HTTP is unencrypted. The desktop stays on loopback and phone access is off by default.
- Choose **Infinity bottles** on the native desktop to create a blend, review and confirm pours, and check its strength, composition and private ledger.
- Jump directly to collection results or page controls without tabbing through every filter and bottle action.
- See which filters and non-default sort order are applied to the desktop collection and its CSV export, separately from edits you have not applied yet.
- Review and save a barcode and package size for an active release from the desktop collection without changing any purchase.
- Replay infinity-bottle additions and pours in the library to calculate the exact remaining blend and weighted strength.
- Retire or restore a shared release in the desktop collection without hiding your bottles or changing their histories.
- Edit shared release details from the native collection. Review how many purchases will change, including archived and filtered-out bottles, before saving.
- Review and update a bottle’s purchase date, price, currency and location. Prices stay off the collection list.
- Archive and restore individual bottles in the native collection without changing other purchases of the same release.
- Review and correct a bottle’s capacity, remaining volume and status in the native collection. A stale edit cannot overwrite a newer change.
- Download all matching bottles from the native collection or export from the library as UTF-8 CSV, with spreadsheet formula protection by default and an explicit raw mode for data transfer.
- Edit tags and typed custom fields on individual bottles in the desktop collection. Review changes before saving and filter by the current tags.
- Validate UPC-A, UPC-E, EAN-8 and EAN-13 in the library without losing leading zeros or guessing the format of eight-digit codes.
- Decode axis-aligned UPC-A, UPC-E, EAN-8 and EAN-13 from grayscale pixels offline in the library.
- Try **Scan JPEG** on the paired phone. The browser converts the photo locally and sends only a scaled PNG to check the barcode. Android and iOS capture still need verification.
- Choose a still PNG on the paired phone and select **Scan PNG** to check a barcode against the local catalog. Scanning does not save the image or a bottle. You can still type the code or enter a release manually.
- Check typed UPC-A, UPC-E, EAN-8 and EAN-13 codes against the local catalog in the paired phone preview. Review a matching release and package size before saving a sealed bottle, or switch back to your manual draft.
- Match barcodes against supplied catalog entries offline in the library. Keep different releases and package sizes as separate choices and preserve the original scan for manual entry.
- Save confirmed barcode mappings in the local catalog and look them up offline in the library. Retiring a release hides its mappings without deleting them.
- Look up active releases and package sizes for a typed code through the paired phone entry API. The desktop pairing page explains this access.
- Search the collection by name or brand in the library, combine filters and page through bottles in a predictable order.
- Create, edit, archive and restore catalog releases in the library. Stale changes are rejected instead of overwriting a newer edit.
- Add another sealed bottle from a collection card without copying the first bottle’s purchase details. A changed release requires a fresh selection.
- Save a new release and its first bottle together in the library. An invalid purchase or a reused ID leaves both records unchanged.
- Prepare local storage for shared releases and separate bottle histories, with a rollback snapshot before upgrading existing databases.
- Add and duplicate individual bottles in the library and look up any saved revision. Each bottle keeps its own price, location and history. Invalid pours and conflicting edits leave it unchanged.
- Scan a still PNG for UPC-A, UPC-E, EAN-8 or EAN-13 offline in the library and paired phone API, without saving the image.
- View, save and replace a still PNG on an individual bottle from the native desktop collection. The library and native owner API strip embedded metadata and keep the earlier version in private history.
- Download a full, unencrypted ZIP from the native owner page, including archived bottles, earlier photos and each purchase’s own history of tags and custom fields regardless of filters (64 MiB browser limit).
- Make a temporary copy of the collection and its photo history in the library, even while edits continue. Save it to a new, unencrypted ZIP with a checksum for each file. Restore into temporary storage without replacing your collection. Both backup and restore check each photo’s link to its bottle history.
- Run the server with Docker Compose on loopback and keep data in a private `./data` folder across container replacements.
- Build and run the local server with Nix flakes and keep the built package for offline restarts.
- Keep a local SQLite database across restarts. Startup saves a checked snapshot before a schema upgrade and refuses newer databases.
- Sign in and out on a trusted desktop with `serve --owner` and a private one-time code. Browse bottles 25 at a time, including their status, remaining volume and location. Sign-in and collection pages share larger controls and visible keyboard focus.
- Review and save a new release and sealed bottle together on the native desktop. Replaying the same draft cannot add a second bottle.
- Search, combine filters, include archived bottles and change sort order in the desktop collection. Filter choices stay in the current session, out of URLs. Overlong entries show a linked error instead of applying a shortened filter.
- Save and read multiple dated tasting notes per physical bottle in the library. Ratings use exact tenths from 0 to 10, and unrated notes stay distinct from zero. Full backups include the notes and their flavor tags. Phone and CLI entry are not yet available.
- Run a local-only health check with `caskhead serve` and select a data directory by flag or environment.
- Established a phased issue queue, independent automated review, PR evidence and CI-gated develop integration.
- Initial project specification.
- Extract tentative name, age, alcohol percentage and package size from label text in the library. An explicitly configured native OCR build also offers a paired PNG label API using a locally installed Tesseract and English model. The API returns conflicting readings with their sources and saves nothing. On a paired phone, compare the suggestions and choose a name, age, ABV or capacity to copy into the editable draft. Reading a label never saves a bottle.
- Compare UPC/EAN decoders offline with synthetic barcodes. Check for incorrect readings under simulated blur, glare and obstruction, and test a PNG through photo validation.

### Changed
- Verify a format 1 backup from schemas 5 through 12 with `caskhead restore FILE --preview`, without upgrading the copy or touching the live collection.
- Choose a JPEG or PNG for **Read label** on paired phones when local OCR is enabled. The phone converts JPEGs locally and sends only a scaled PNG. Label reading still saves nothing.
- Run Linux Nix and Compose in parallel after Rust checks. Both must pass before integration. Verify macOS Nix on release tags before publication.

### Fixed
- Running out of space while extracting a backup now reports a storage failure rather than suggesting the ZIP is corrupt.
- Bring clipped desktop collection filter fields and their focus outlines into view when tabbing or returning to an invalid field.
- Preserve line breaks in a barcode match’s release name and brand on the paired phone form, before and during review.
- Keep line breaks and repeated spaces visible in desktop release names, brands and bottle locations on collection cards and in action summaries. Long values wrap instead of running off the page.
- Preserve line breaks in desktop search, type and location filters so they can match multiline collection data. Apply the filters before downloading CSV.
- Filter the desktop collection by an entire current tag with line breaks. CSV downloads still wait until tag edits are applied.
- Keep an open desktop editor or photo selection when a filter update finishes late. After closing the photo dialog, use **Reload the collection** to see the new results.
- The desktop rejects CSV downloads that do not match the requested mode, so a raw attachment is not offered as `caskhead.csv`.
- **Scan PNG** on a paired phone rejects an invalid or unreadable PNG signature before sending the file. You can still use **Scan JPEG**, type the barcode or enter the release manually.
- Reject CSV and ZIP destinations reached through a second mount of the collection directory, including folders below that mount.
- Keep desktop bottle, purchase, contents and shared release errors linked until corrected. Changing the currency or bottle capacity updates related warnings without moving focus or opening the review.
- Keep phone PIN format and bottle-entry errors linked to their fields until corrected. Correcting a field does not pair the phone or save a bottle.
- Refuse hard-linked SQLite database files and sidecars on Unix so opening a collection cannot rewrite another file through a shared-memory link.
- Ignore late photo previews and save results after closing the bottle photo dialog.
- Require fresh confirmation for each full desktop backup and reject downloads that fail the byte-count or basic ZIP structure checks.
- Keep linked errors visible while correcting invalid filters, tags and custom fields. Changing a field’s type or resolving a duplicate name now updates the warning without moving focus.
- Keep collection actions and the photo dialog’s buttons legible when the browser uses dark mode.
- Keep all collection sort choices readable on narrow screens with enlarged text. Use the arrow keys to change the selected order.
- Show sign-in instructions instead of a blank page when returning to the account or collection without a valid session. Offer a way back to the first page or owner session if a collection read fails or times out.
- Allow browsers to check `/healthz` on port 80 when they omit the default port from the Host header.
- Prevent intermittent “Text file busy” failures when running the OCR transport tests in parallel.

### Security
- Recheck the owner session when the browser restores a collection or account page from history, rather than displaying the old content after sign-out.
- Limit concurrent HTTP connections, request headers and time spent waiting for slow clients on the local server. Reduce connection resets when returning an oversized-header error.
