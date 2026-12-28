# From shelf to journal

Historical G0 behavior proposal, not screenshots or an inventory of shipped features. See the [current owner UI guide](../user/OWNER_UI.md). “Field No. 7”, its purchases ending `12ac81` and `12ac82`, and all values below are synthetic. Short references help recognition; the full identity is always accessible. See [system rules](SYSTEM.md) and [contract boundaries](TECHNICAL.md).

## Where things live

| Owner destination | Contents and route back |
| --- | --- |
| Barrel + Caskhead / Collection (launch) | Search, applied scope, view, Add bottle, results and pages. Select a purchase → Bottle details → History or Add tasting. Back to results restores the originating control, scroll, page and layout if still valid. |
| Overview (today's Dashboard) | Whole-cellar summary, recent entries, insights, then breakdowns. Go to collection does not silently replace existing filters. |
| Wishlist | Wishes, details, next page, Add wish by name, Convert. A release can start a linked wish from Collection. |
| Collector tools | Blind flights and saved orders, Infinity bottles, Collectible sets. Each child has a named parent and explicit return. |
| Transfers | Import CSV and full backup where supported. Print and filtered CSV stay beside applied scope in Collection, not beside backup. |
| Rail foot: Desktop settings or Owner session | Appearance, shortcuts, access state, disconnect or sign out, conditional phone controls. Preserve existing backup entry here too. No editable paths or GUI restore implied. |

Preserve purchase-bound history and Add tasting first. Until there is a separately approved journal-wide read, begin with a purchase. Narrow owner window: Menu opens the same grouped navigation in a sheet with Close; header keeps title and primary action. Paired `/mobile` is a different entry-only application, **not** a collapsed owner rail. Never display owner navigation in it, even on a wide phone or tablet. Anonymous flight sheets, sign-in, disconnect and printed pages also stand outside the rail.

## Plate-to-product boundaries

- The [shelf](mockups/collection.png) stages eight of 14 fictional bottles. It does not propose replacing 25-item server pages or changing sort semantics. `Sort by` is shown closed. A star marks or toggles the proposed purchase `favorite` tag, not Wishlist membership; if enabled, the write goes through affordances that preserve metadata review. The two Starlit Rye purchases have different short Bottle ID references. Focus, the full IDs, applied filters, and Add tasting shortcuts still need interactive evidence.
- The [detail](mockups/details.png) shows the private purchase facts in a loaded state; obtain those from authorized reads, never the collection projection. `Update volume` means a contents correction, not recording a pour; `View release` is a separate object. On missing or unavailable purchase facts, omit controls that cannot work and show the appropriate state rather than copying values from the release.
- The [Overview](mockups/dashboard.png) uses a dark, collection-wide fixture projection. The chart groups exact style labels and shows the remainder as Other styles; its list of flavor counts counts tastings per tag, not preference. Recent tastings and the rail's global **Tastings** destination, **View all** link and standalone **Catalog** destination are optional explorations, not commitments to new reads. Retain the current dashboard snapshot and purchase-bound journal when an authorized contract for broader views is unavailable. Show named numerical alternatives to charts.
- The [mobile plate](mockups/mobile.png) illustrates a two-up owner shelf at 414 CSS px with four primary destinations. Secondary destinations may move into Menu. Collapse to a single shelf column sooner if content, zoom or translation requires it; paired entry is always a separate single-column flow.
- The [tasting plate](mockups/tasting.png) illustrates editing a saved note, with the detail history pencils as entry points. This would require a separately approved, revision-safe update contract. The current API can add a note and read history, not edit a saved note; reproduce add and history first without pencils or an edit action. The optional score keeps an exact numeric input and a Clear action in the interactive design; the depicted slider cannot be the only way to enter a score. Review precedes an explicit save.

## One collection, three readings

```
(barrel) Caskhead  │ Collection                         [Add bottle]
  Collection       │ [ Search name or brand       ] [Filters] [Apply]
  Overview         │ Applied: Opened · Type Rye       [Clear filters]
  Wishlist         │ Results · page 2   Sort: Name    [Shelf|Cards|Table]
  Collector tools  │ ───────────────────────────────────────────────
  Transfers        │                  results
                   │ [Previous page]                       [Next page]
  Owner session    │ [Print catalog] [Download CSV]   All applied matches
```

Search is literal. Advanced filters: exact Type, Location, Tag and full Bottle ID, status, Include archived, sort by name / newest purchase / least remaining. Label dirty controls “Not applied”; Apply and Clear are explicit session changes returning to page one. Until then results and downloads reflect only the labeled applied scope. Show any mismatch before exporting; reset raw consent on every edit. Layout or density changes are local and keep page, selection, drafts and sort. Display at most 25 purchases, never collapse by release. Use the server's order and paging, not client sorting of one page. No fabricated total.

| Layout | Visual and interaction contract |
| --- | --- |
| Shelf (proposed initial view) | Auto-fit desktop tracks ≥200 px with a 24 px gap; use the [narrow sizing and reflow rules](SYSTEM.md#density-and-reflow) below desktop widths. A contained portrait well above name, brand, reference, status and mL adapts to available width. Keep a quiet baseline rule rather than wooden planks. Title opens details, Add tasting and More stay visible. Only load visible verified previews; text wins if slow. |
| Cards | Auto-fit ≥320 px or full width, 16 px gap. Small contained portrait beside identity, then type, ABV when known, location, remaining/capacity and status; action row below. Purchase cost and notes do not leak into summaries. Good for comparing two copies. |
| Table (new) | Native table with row header name + reference, Type, status, remaining/capacity, location and labeled actions. Align measures right. Sort via the same form, not invented columns. At limited width move secondary facts into row disclosure, then use a labeled stacked row list with the same order/controls at phone widths. No horizontal page scrolling or ARIA spreadsheet keyboard model. |

```
Shelf                        Cards
┌──────────────┐             ┌─────────────────────────────────┐
│ [photo area] │             │ [photo] Field No. 7   …12ac82   │
│              │             │         Rye · East shelf         │
└──────────────┘             │ Sealed · 750 / 750 mL            │
Field No. 7 …12ac81          │ [Add tasting] [More actions]     │
Opened · 210 mL              └─────────────────────────────────┘
[Add tasting] [More]

Table · compact
Bottle                  Type   Status   Remaining     Location      Actions
Field No. 7 …12ac81 ▾   Rye    Opened   210 / 750 mL  West shelf    Taste  More
Field No. 7 …12ac82 ▾   Rye    Sealed   750 / 750 mL  East shelf    Taste  More
```

Never nest buttons in a clickable card. Label each repeated action with its purchase context. Expand suffixes on collision; expose full 32-hex Bottle ID with Copy and manual selection fallback, and separate Release ID. More groups “This bottle” vs “Shared release”. Archived is explicit text with Restore and readable history, no editing. Retirement blocks new release use, not visibility of purchases. Missing optional fields read Unknown.

## Select, review, return

**First run.** After existing sign-in or private launch, an empty Collection offers Add bottle and, where available, Import raw CSV. Add asks first for name and capacity (whole mL), then optional brand, editable Type suggestions, purchase date, currency before price, and location. Nothing assumes whiskey. Conditional label reading is opt-in: inspect proposals individually, apply or discard; retain only an explicitly requested thumbnail with a confirmed new release. Start an additional sealed purchase from an active release instead of matching a name; never copy its old price. Review exact values and IDs → Back to edit or Save bottle. Save and add next creates a fresh blank draft only after confirmed success on supported entry paths.

**Details.** A reading page within the collection context, not a modal stack. Portrait left, identity and facts right, timeline below. At narrow widths Back precedes title and bounded photo, then actions, facts and history. Read private sections on demand. Keep the title, status and full ID available during editing. Show separate text for retired release and archived purchase. If a new direct detail read is unavailable, start from the selected row rather than exposing IDs in URLs.

```
[Back to results · page 2]                       [Add tasting]
┌────────────────┐   Field No. 7   /   Brand unknown
│                │   Opened · 210 of 750 mL · West shelf
│ verified photo │   This bottle …12ac81 [Full ID] [Edit purchase]
│                │   [Contents] [Tags & fields] [Archive]
└────────────────┘   Shared release [Full ID] [Release actions]
[View / replace]     [Show purchase details]
Bottle timeline     04 May 2025  Tasting · Unrated   [Read]
                    19 Apr 2025  Purchased           [Older notes]
```

**Correct this bottle.** Review contents as sealed/full, opened/nonzero or finished/zero; fill estimate resolves to explicit mL before confirmation. This is a correction, not a pour. Purchase replaces date, amount, currency and location together; clear amount before switching currency. Metadata replaces tags and typed text/integer/flag fields together. View current photo before choosing a replacement on an active purchase; explain PNG limits and retention of earlier versions in backup. Archive asks “Hide this bottle from the active collection?” with full target and how to restore. After save refetch; if no longer a match say so and offer Include archived or Clear filters explicitly, not silent scope changes.

**Change a release.** Display linked count including archived at review and again beside Save. Keep name, brand, type, batch, mash bill, cask, age, year, ABV and release notes separate from bottle metadata. No distillery reassignment. Retire / restore are named actions; preview effects on new purchases and wishes. Barcode mapping reviews format, exact digits and package mL; show Check saved mapping only when supported.

**Tasting.** From a specific active purchase open a quiet single-column form. Date required; rating blank means Unrated, numeric 0–10 in tenths with a Clear control. Nose → Palate → Finish → Notes are optional, expandable text areas. Enter adds a flavor tag after composition ends; named controls rename/remove, announce duplicates and limit (32). Review preserves newlines, tags and bottle context → Save tasting once. Return to that purchase's refreshed history. Multiple notes on one date remain distinct. Timeline marks the current purchase date if known, never invents events for missing dates. Older pages work for archived bottles too.

**Wishlist.** Name or selected active release → priority, optional target/currency, rarity, date, notes, up to 16 inert references → review → Save wish. Details show conversion state. Convert once: enter actual capacity and purchase fields from blank, review target and sealed status, save, then verify linked Bottle ID. Do not carry over wish price/date. Explain disabled conversion on retired or converted entries.

**Overview.** First line: collection scope and status counts. Follow with recent entries, one recommendation with its reason, then low levels, costs grouped by currency, proof, categories, distilleries, ratings and flavor frequency. Use restrained bars with values and adjacent tables, not decorative gauges. Distinguish highest score from average, missing from zero and frequency from preference. Never let collection filters silently scope this page. For an insight, offer Copy full ID and Go to collection, explaining any filters that may hide it.

## Small screens and restricted surfaces

```
Narrow owner                Paired phone · entry only
[Menu] Collection [Add]     Caskhead · Private Wi-Fi only
[Search             ]       [Jump to bottle details]
[Filters (2)] [Apply]       [Type code] [Scan JPEG] [Scan PNG]
[View: Table       ▾]       Matches for reviewed code
Field No. 7 …12ac81         ( ) Field No. 7 · 700 mL
Opened · 210 / 750 mL       ( ) Field No. 7 · 750 mL
[Details] [Taste] [More]    [Use selection] [Enter manually]
                            [Review bottle]   (not Save yet)
```

Owner session with explicit LAN enabled → acknowledge plaintext risk → Generate PIN → use printed local URL → enter eight digits once; no QR. Expiry or lockout explains how to obtain a fresh PIN. Preserve leading zeros. Camera denial, HEIC, scan failure or unknown code leads to typed UPC/EAN or manual entry. Clear or mark previous matches stale; never confirm one for a different code. Even one match requires choice and package review. Optional manual label OCR is editable, separate from barcode lookup; explain PNG metadata before upload. Review locally then Save once. Owner can revoke pairing independently of sign-out. On interrupted save check desktop first; no phone browse link.

**Specialist paths.** Flights: filter eligible opened purchases → review count → draw and save → private host scores by numbered glass → anonymous sheet → return privately → explicitly reveal permanently → separate results. Never carry the private shell into the sheet. Infinity: create with capacity → select eligible source → review debit or proportional withdrawal and resulting volume → confirm → read composition, weighted ABV and immutable ledger. Sets: create ordered slots → choose purchase → review link, replace or clear → show completion and archived links. Transfers and settings retain their platform-specific behavior in [acceptance cases](REQUIREMENTS.md).

## State wireframes and recovery

```
First use                     No matches                    Page now empty
Your shelf is empty.          No bottles match Type Rye.    Nothing on page 3.
[Add bottle] [Import CSV]     [Edit filters] [Clear]        [Try first page]

Loading                       Offline from local service    Read failed
Reading page 2…               Can't reach this cellar.      Couldn't load history.
[reserved space, aria-busy]   Draft here until you leave.   [Try reading again]
                              [Check connection]            [Back to bottle]

Edit purchase · 1 error       Review shared release          Saved
[Go to amount]                Changes 3 purchases.          Bottle archived.
Amount [   ]                  Before     → After            No longer in results.
Choose currency first.        [Edit] [Save shared release]  [Review filters]

Changed elsewhere · …12ac81                 Save outcome unknown
                 Reviewed   Current   Draft  Check the collection before saving again.
Location         West       Upper     East   Bottle ID [full digits] [Copy]
[Discard draft] [Compare and reapply]        [Check saved state]   Save disabled
```

- Show first-use empty only after a successful read of the unfiltered first page; distinguish a filtered no-match result or out-of-range page. If loading over prior results, label them stale and disable actions dependent on freshness. Do not announce each skeleton. A broken photo never blocks a text result.
- Internet absent is normal. Local listener unreachable is different: retain unsent edits in the live view only, no retry queue. Check connection performs a fresh authorized read, not a health-only success. Expiry, sign-out, disconnect or revocation clears sensitive state and points to the appropriate sign-in, reopen or re-pair path.
- Field rejection keeps the draft. A changed filter version reloads applied scope; a stale record requires a fresh authorized snapshot and explicit re-review. Where a field cannot be reread, show “Unavailable”, not a guessed comparison. A reused create identity is a reconciliation case, not permission to mint another ID. A timeout after submit is **not** a failed save. Keep the recovery identity while authorized; require read-back, never auto-replay. Back from review permits editing only before submission or after a definite rejection.
