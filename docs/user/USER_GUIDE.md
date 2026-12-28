# Use Caskhead for the first time

This tutorial takes a fictional bottle from first launch to recovery in a separate collection. Use a graphical Linux session with [Nix and flakes enabled](INSTALLATION.md#linux-desktop). Nix is the only app tool you need for this tutorial. You don't need a separate browser, server, checkout, phone or OCR engine. The first run needs internet access to obtain the app. For [Docker Compose, rootless Podman or Nix browser launch](OWNER_UI.md), follow the owner launch guide, then use the same Collection steps. Browser downloads use your browser; for container recovery use the [engine-specific instructions](CONTAINERS.md#back-up-verify-and-recover).

1. In a terminal, create a private practice folder and start Caskhead. Keep the same terminal open for the later commands. For a walkthrough that keeps a fixed build and uses the terminal for backup, follow [Start here](../../START_HERE.md) instead.

   ```sh
   umask 077
   practice=$(mktemp -d "${TMPDIR:-/tmp}/caskhead-first-run.XXXXXXXX") &&
     printf 'Practice folder: %s\n' "$practice" &&
     nix run github:sandmhan/caskhead/develop#desktop -- --data-dir "$practice/cellar"
   ```

2. In **Collection**, choose **Add bottle**. Enter `Winter Rye` as **Name**, `Frost Valley` as **Brand**, `750` for **Capacity · mL**, and `Practice shelf` for **Location**. Choose **Review**, check the details, then choose **Save bottle** once. Check the saved purchase and choose **Return to collection**.
3. Enter `Winter` in **Search name or brand** and choose **Apply**. Select **Winter Rye** to open its details. Under **This purchase**, choose **Correct contents**. Set **Status** to `opened` and **Remaining · mL** to `720`. Choose **Review** → **Confirm save**, then **Return to collection** after checking the result. The bottle should show 720 of 750 mL remaining.
4. Open **Winter Rye** again and choose **Add tasting**. Enter a date such as `2024-02-29`, a rating such as `8.5`, and a fictional **Notes** entry such as `Orange peel and toasted oak`. Choose **Review** → **Save tasting**. Check the saved entry in **Tasting history**. To open it later, choose **History** in the bottle details. A purchase date, if recorded, appears in the same [bottle timeline](TIMELINE.md).
5. Close Caskhead. Reopen the same practice collection from the same terminal, then check the bottle and its tasting again. Filters start fresh; the saved bottle and note remain.

   ```sh
   nix run github:sandmhan/caskhead/develop#desktop -- --data-dir "$practice/cellar"
   ```

6. Choose **Transfers** → **Backup settings**. In **Full backup**, check **I will keep this backup private**, then choose **Download full backup**. In **Save private export**, save a new file called `practice.zip` directly in the practice folder printed in step 1 (not in `cellar`). Confirm the ZIP exists and close the app. The ZIP is not encrypted.
7. Verify the ZIP, restore into a new directory, then open that recovered copy. If a command fails, the next one won't run. Leave the original `cellar` directory and ZIP untouched.

   ```sh
   nix run github:sandmhan/caskhead/develop -- restore "$practice/practice.zip" --preview &&
     nix run github:sandmhan/caskhead/develop -- restore "$practice/practice.zip" --to-new "$practice/recovered" --yes &&
     nix run github:sandmhan/caskhead/develop#desktop -- --data-dir "$practice/recovered"
   ```

8. In the recovered copy, check the bottle, 720 mL remaining, and its tasting. Changes you make here stay in the recovered collection. To return to the practice original, close the window and launch again with `--data-dir "$practice/cellar"`. When finished, close Caskhead before discarding only the temporary folder you created.

Next: browse the [illustrated demo](DEMO.md), look up controls and commands in the [Caskhead reference](CASKHEAD.md), or read [backup and restore](BACKUP_RESTORE.md) before upgrading or moving a real collection.

## Christmas decorations

In the redesigned **Collection** or on the settings page, select **Christmas mode** (or focus it and press Space or Enter). The switch starts off. Select it again to stop the snow and remove the greenery without changing the **System**, **Paper** or **Night** appearance setting. Reduced motion keeps the snow still. The on/off preference carries between supported pages in this tab when session storage is available. The separate original **Add bottle** form also has the switch.

## More tasks

- **Inventory:** [Open the Linux app](#open-the-linux-app), [add another purchase of a release](#add-a-sealed-bottle), [find bottles](#finding-bottles), or [save a photo](#bottle-photos).
- **Tastings and wishes:** [Record a tasting](#add-a-tasting), [read its history](#view-tasting-history), or [convert a wish to a purchase](#convert-a-wish-to-a-sealed-bottle).
- **Collector tools:** [Set up a blind flight](#set-up-a-blind-flight), [blend pours](#manage-infinity-bottles), or [track a set](#manage-collectible-sets).
- **Other launch modes:** [Sign in to the separate browser preview](#sign-in-to-the-browser-preview) or [pair a phone](#pair-a-phone-native-preview). Typed barcodes and manual entry remain available if camera capture is unavailable. Physical Android and iOS scanning remains unverified.
- **Recovery and sharing:** [Back up and restore](BACKUP_RESTORE.md), [export CSV](#exporting-a-collection), or [print a catalog](#print-a-catalog). Keep private data and unrevealed flight assignments out of shared copies.

## Original collection and shared pages

The redesigned **Collection** is the default. To follow steps labeled **Original collection**, use **Open original collection** at the bottom of **Collection**, or **Edit, tasting and history in original view** in the selected bottle’s details (**History and restore in original view** for an archived purchase). This is the authenticated original page for the same collection; it is not a different data directory. Its **Cellar menu**, **More actions**, **Advanced filters** and **Shelf view** labels do not apply to the redesigned page. **Original entry form** opens the separate bottle form. For a temporary whole-app fallback, see [restart with the original renderer](OWNER_UI.md#temporary-fallback).

Collector tools, CSV import, print and settings still open separate shared pages. Follow their own labels after leaving the redesigned navigation. A shared page’s **Collection**, **View collection** or **Return to collection** link leads back to the default renderer, not necessarily the original page you came from.

## Open the Linux app

After [installation](INSTALLATION.md#linux-desktop), open **Caskhead** from your applications menu. The app uses the same [data directory](CLI_REFERENCE.md) as the CLI. Your OS account controls access; lock your screen when away. **Collection** opens directly without a code or a browser tab. Open **Window settings** → **Desktop access** and choose **Disconnect desktop** to end access in this window, then close it. If Caskhead cannot confirm the disconnect, close the window to end access. Other open Caskhead windows stay connected. Check each for unsaved work and close them before leaving your computer. You can also close the window directly; choose **Keep open** if you still have a draft. If a save was interrupted, reopen Caskhead and check the collection before trying again. The window does not sign out on idle. Opening the app does not enable [phone pairing](#pair-a-phone-native-preview). If the collection fails to load, use **Reload page one** or **Open original collection** when offered. The original collection’s error page instead offers **Try the first page** and **Desktop settings**.

## Zoom the native window

- **Linux:** press **Ctrl+=** or **Ctrl++** to zoom in, **Ctrl+−** to zoom out, or **Ctrl+0** to return to 100%. The range is 50%–250%.
- **[macOS 14 preview](INSTALLATION.md#macos-desktop-preview) (synthetic data only):** choose **View** → **Zoom In**, **Zoom Out** or **Reset Zoom (100%)**. The shortcuts are **Command+=** or **Command++**, **Command+−** and **Command+0**. The range is 50%–200%.

Zoom changes the size of the current page in 25-point steps without reloading or submitting a draft. It applies only to the current window. In the separate browser preview, use your browser’s zoom controls.

<a id="desktop-sign-in-native-only"></a>

## Sign in to the browser preview

The separate `serve --owner` browser preview opens the same redesigned workspace after sign-in. For Docker Compose or rootless Podman, follow [the launch guide](OWNER_UI.md) rather than running a second server. Use a trusted computer, dedicated browser profile and private data directory; browsers share cookies across ports on the same host.

1. Start `caskhead serve --owner`. Open the printed `127.0.0.1` sign-in URL in a browser with JavaScript and cookies enabled. Do not substitute `localhost` or another address.
2. Use **Choose your sign-in file** to select the newest `owner-PORT-*.txt` matching the printed port in your [data directory](CLI_REFERENCE.md). The browser reads the file on this device; nothing is sent until you choose **Sign in**. If you prefer to paste, open the file and copy just the code into **One-time code**, then clear your clipboard. Choose **Sign in** within five minutes of launch. Never share, copy to another device, back up or put the code in a URL. The file is normally removed on sign-in.
3. Sign-in opens **Collection**. If the reply is uncertain, reload the sign-in page to check: a still-active session goes straight to **Collection** without another code. A fresh session shows up to 25 unarchived bottles per page in release-name order. **Next page**, **Previous** and **First page** appear when available. A new collection has no bottles. If a read fails, try **Reload page one** when offered. Keep your data directory intact.
4. From redesigned **Collection**, open **Owner settings** (in the original collection, **Cellar menu** → **Owner session**). **View collection** and **Sign out** appear before the cellar tools, phone pairing (when enabled) and full backup. Choose **Sign out** before leaving the computer. Close all collection tabs. Going Back to a saved page may prompt a fresh request, but signing out cannot erase already visible tabs or screenshots. Your session also ends on server restart, after 30 idle minutes or after eight hours. If you see **Sign-in required** after signing out or after your session expires, restart with `--owner` for a fresh code and open the newly printed URL. Old codes cannot be reused, even if a file remains after a crash.

If you [install the browser app](INSTALLATION.md#install-the-browser-app), the same sign-in and session limits apply. Closing the app is not signing out.

## Set up a blind flight

1. Open **Collector tools** → **Set up a flight**. This opens the shared blind-flight form. In the original collection, use **Cellar menu** → **Blind flights**, or choose **Set up a blind flight** under **Cellar tools** on the settings page. Pick 2–24 glasses. The optional filters apply together, independently of your collection view. Only opened, nonarchived bottles with liquid left qualify. Two bottles of the same release can both qualify.
2. Select **Review draw** to move focus to **Review before saving** without drawing or saving. Select **Edit choices** to return to the form or **Draw and save flight** to confirm. If there are too few matches, reduce the count or broaden the filters. Narrow the filters if more than 10,000 bottles qualify. If the save is uncertain, follow [native flight recovery](#if-a-native-flight-save-is-not-confirmed) or use **Check for this private flight** in the browser preview. Do not resubmit blindly.
3. Keep the private page to yourself. Use [Saved flights](#reopen-a-saved-flight) to find the same order later. Match each ID and current location before pouring into numbered glasses. An archived bottle stays in the saved order. Saving neither reserves a bottle nor deducts liquid.
4. Choose **Show anonymous score sheet**. In the native window, it replaces the private page; use **Back to private flight** when ready. In the browser preview, it opens a new tab. Share only the sheet, not your whole desktop. Keep control of the device and do not send the link or share backups, which contain the private order.

5. On the private page, select a slot, enter a rating from 0 to 10 (for example, `8.5`) and choose **Score**. Review the slot and value, then **Save score**. Use **Clear score** to return a slot to **Not scored**, which is different from 0.0. Reopen the sheet in the native window or refresh its browser tab to show saved changes.
6. To finish, choose **Reveal**, then **Reveal flight**. This permanently closes scoring, even for unscored glasses. Choose **Show revealed names and scores** to show the current release names in slot order. The original sheet stays anonymous.

On flight setup, the saved-flight list and the private host page, use Tab then Enter on **Skip to content** to move to the main content. **Collection** and **Desktop settings** (**Owner session** in the browser preview) remain available during review and [warn before leaving a draft](#leaving-a-desktop-draft). The same navigation is available on the infinity bottle and collectible set lists and details, but not on the anonymous sheet or the revealed results.

After **Draw and save flight**, focus moves to **Review before saving** while Caskhead waits. A confirmed save opens the private flight. If the draw is rejected or the save is unconfirmed, the page shows what to do next without pulling focus back from a navigation link or moving focus in an inactive window.

The same applies to warnings after confirming a score, clearing a score or revealing a flight, and when saving infinity bottles or collectible sets. If you're still on the review heading in the active window, the warning receives focus. If you choose **Leave page** during a save, a late success won't override your chosen destination.

If a score or reveal change conflicts or you lose its response, use **Reload flight** if available and check the saved state before deciding whether to make another change. Nothing is retried automatically. Paired phones cannot access flights. The local CLI can [draw an unsaved pouring order for the host](CLI_REFERENCE.md#generate-a-private-flight), but cannot open or score a saved flight or show an anonymous sheet.

### If a native flight save is not confirmed

1. The locked review keeps the draw’s **Proposed Flight ID** and filters, or the **Saved Flight ID** and the action you reviewed for scoring, clearing a score or revealing. Note the full ID privately before leaving. **Stay here** or Escape keeps the review and returns focus to the link. **Leave page** does not cancel or repeat the request.
2. If still connected, choose **Check for this private flight** for a draw or **Reload flight** for a host change. If you see **Desktop disconnected**, note the ID and reopen Caskhead with the same collection instead. In [**Saved flights**](#reopen-a-saved-flight), find the exact ID in **Open private flight**. Check the original pouring order, or the saved score or reveal state for a host change. These are read-only checks.
3. If you see **Record not found**, choose **check the saved list**. A missing ID does not prove the save failed. Do not resubmit an unconfirmed draw or change.

## Reopen a saved flight

After reopening Caskhead with the same collection, go to **Collector tools** → **Saved flights**. In the original collection, use **Cellar menu** → **Blind flights** → **Saved flights**. Use the same steps after opening a collection recovered from a full ZIP; it lists the flights saved at backup time.

The list shows up to ten flights at a time, newest first, with the saved time (UTC), number of glasses and reveal status. Use **Older flights** and **Newest flights** to navigate. Choose **Open private flight** with the matching Flight ID. This opens the original pouring order and saved scores; it does not draw again. Keep the list and private page away from participants. Paired phones cannot open either page.

## Manage collectible sets

Open **Collector tools** → **Manage sets** to open the shared collectible sets page. In the original collection, use **Cellar menu** → **Collectible sets**. Use JavaScript to review and save changes.

1. Enter a set name and one slot label per line, in order. Use 1–128 lines without blank lines. Names and individual labels can each use up to 512 UTF-8 bytes. Labels can repeat. Select **Review new set**, check the numbered list and choose **Confirm and save** or **Edit**.
2. Open a saved set to check its completion count. Choose a slot and a bottle, then **Review link or replacement**. Check the location and bottle ID to distinguish purchases of the same release. Confirming replaces any previous link in that slot. Choose the bottle page first; switching pages clears the selection.
3. To remove a link, select an occupied slot and choose **Review clearing the link**, then confirm. This does not remove or change the bottle.

Each purchase can fill one slot per set, including finished bottles and bottles from retired releases. Archiving a bottle keeps the link but stops it counting until restored. If a save conflicts or is uncertain, choose **Check saved set** and inspect the slots before making another change. No automatic retry. Paired phones and the CLI cannot edit sets.

### If a native set save is not confirmed

Do not resubmit. Note the full **Proposed Set ID** for a new set or **Saved Set ID** for a slot change. It stays in the review, not in the save warning. While the save is pending or unconfirmed, **Stay here** or Escape preserves the locked review and returns focus to the link you used. **Leave page** follows that link without canceling or retrying the save.

Use **Check saved set** when available to open the exact set without saving again. If the desktop disconnected, note the ID before closing and reopen Caskhead with the same collection. Find the exact ID under **Saved sets** on the collectible sets page; use **Next sets** if needed. Sets can share a name. For a slot change, compare the saved slot and bottle with what you reviewed. If you cannot find the proposed ID, that alone does not prove the save failed.

## Manage infinity bottles

Open **Collector tools** → **Open infinity bottles** to reach the shared blend page. In the original collection, use **Cellar menu** → **Infinity bottles**. To start an empty blend, enter its name and capacity in whole mL, then choose **Review new bottle**. For this and every pour, check the details and choose **Confirm and save** or **Edit**. Changes need JavaScript.

Open a saved blend to see its remaining volume, capacity, weighted ABV and revision. Composition shows what remains from each addition, in addition order. The ledger shows the newest additions and withdrawals first. Their page links work independently.

Source names and strengths are recorded at addition time. Renaming a release or changing its ABV does not rewrite the ledger. An empty blend has no weighted ABV; a nonempty blend can have 0% ABV. The display rounds strength and component volumes to two decimal places but the calculation does not. Independently rounded volumes may not sum to the displayed total.

- **Review addition**: select an opened, unarchived bottle with a known strength and enter whole mL. Check the location, ID and amount. Saving deducts this amount from that bottle and adds it to the blend.
- **Review withdrawal**: enter whole mL. Saving removes a proportional share of each contribution without crediting a source bottle.

Saved pours cannot be edited. If the blend or source changed, or you lose the response, do not submit again. Choose **Check saved ledger**, then check the source bottle in the collection before deciding whether another pour is needed.

The blend and ledger are private and not available on the paired phone. Do not share your signed-in browser or full collection backups.

### If a native infinity save is not confirmed

The review shows the **Proposed Infinity ID** for a new blend and the **Saved Infinity ID** for an addition or withdrawal. “Saved” identifies the existing blend; it does not confirm the pour. Note the exact ID from the review before leaving. If the departure warning is open, choose **Stay here** or press Escape to return to the page without losing the review. **Leave page** does not cancel the save. Do not resubmit it.

Use **Check saved ledger** if available, or reopen Caskhead with the same collection and go to **Collector tools** → **Open infinity bottles**. Match the exact ID in the saved list, not the name. For a new blend, check whether that exact blend exists. For a pour, inspect the ledger for the reviewed change; for an addition, also check the source bottle by its Bottle ID and compare its remaining volume. A missing blend or entry does not prove the save failed. These checks do not send another pour.

## View the collection dashboard

Open **Overview** for a read-only summary of all nonarchived bottles and their tastings, even when **Collection** is filtered. Finished bottles and purchases on retired releases still count. Use **Collection** to return without clearing filters. **Add bottle** here opens the separate entry form. The original collection links to **Dashboard**; you can also choose **Open original dashboard** at the foot of **Overview**.

- **Inventory:** Counts each physical bottle once. The dashboard shows USD totals in dollars and cents (for example, `$49.00`), JPY in whole yen, and other currencies in whole minor units. It totals each currency separately, without conversion. A free bottle counts as a known zero; missing costs are counted separately. Mean US proof uses only bottles with a known strength, using the current shared release, and is rounded to two decimal places. With no known strengths, the mean is unavailable.
- **Recent bottles:** Up to five entries, newest added first, not by purchase date. Bottle IDs distinguish purchases of the same release. Editing a bottle does not make it a new entry.
- **Categories and distilleries:** Counts bottles in the top ten known groups for each breakdown. **Other** counts bottles in the remaining known groups, and **Unknown** counts bottles without that value. Distillery IDs distinguish matching names.
- **Tastings:** Counts notes for those bottles. A rating of `0.0` is different from an unrated note. The table shows only ratings with at least one note, at their exact tenths. One note can count toward several flavor tags. The omitted flavor total counts tag occurrences outside the top ten, not separate notes.

The numeric tables give the exact values also shown by the category and flavor bars. [Collection insights](INSIGHTS.md) summarizes recorded flavors and identifies opened bottles you may want to revisit or check for low volume. The dashboard includes private acquisition totals. It is not available on the paired phone. For a local text or JSON summary without recent entries, use [`collection stats`](CLI_REFERENCE.md#collection-statistics).

With the keyboard, Tab to **Skip to content** and press Enter to jump to the report. If **Overview unavailable** appears, choose **Try again**. On the original dashboard, the error is **Dashboard unavailable**, with **Try the dashboard again**. No records were changed by the read.

## Pair a phone (native preview)

**Caskhead Capture** is the phone entry page, not the owner app. Its launch address is `/mobile`, without a PIN or token. The printed private-IP HTTP address is **not a secure context**. This preview does not provide HTTPS; do not count on browser installation. Use the printed link in a tab. A home-screen shortcut, if offered, still needs the running server at the same address and port and a valid pairing. Reopening Capture in a new page needs a fresh PIN because the pairing secret is held in page memory. Removing the shortcut does not revoke access.

**Pair only a phone you trust.** A paired phone can add bottles and look up active release names, brands, and package sizes by barcode. The [entry API](../architecture/API_CONTRACTS.md) also returns release identifiers and revisions, but not notes or purchase details.

**Only use trusted private Wi-Fi.** This preview uses unencrypted HTTP. People on the network could read the PIN and session, impersonate a phone or change traffic. Use desktop-only mode if unsure. Never use public Wi-Fi, port forwarding, an internet-facing proxy or host networking. Avoid other web services on the same IP: cookies are shared across ports. Real phone qualification is still pending.

1. Stop the existing server. Find your computer’s private Wi-Fi IPv4 address, not the router’s. Substitute it for `192.168.1.10` in `caskhead serve --owner --lan 192.168.1.10:8081 --accept-plaintext`. Keep the same private data directory. The desktop stays on loopback. This is not a Compose option.
2. [Sign in on the computer](#desktop-sign-in-native-only). On the phone, open the exact printed `http://…/mobile` address with cookies and JavaScript enabled. **Never put the desktop sign-in code on the phone.** If the page won’t load, check both devices are on the same trusted network. Guest networks may isolate clients. Check firewall access for the phone to the selected TCP port only; don’t disable the firewall.
3. Open **Owner settings** from redesigned **Collection** (or **Cellar menu** → **Owner session** in the original collection), confirm the network warning and choose **Generate a one-time PIN**. If focus is still on the result, Caskhead brings it and the separate PIN into view when both fit. Type all eight digits into **Pairing PIN** on the phone and choose **Pair phone**. A PIN lasts five minutes, works once and locks after five wrong attempts. If the phone asks for exactly eight digits, correcting the format clears that message without pairing. Generating a new PIN cancels the pending PIN, not the previous phone’s access. Redeeming it replaces the previous phone. If refused repeatedly, wait a minute before trying a fresh PIN.

   If pairing is declined or cannot be confirmed, the retry advice is linked to the cleared **Pairing PIN** field until you start typing again. A reply to an inactive page still shows the advice when you return but does not focus the field for you. Choose **Pair phone** to try the fresh PIN; nothing retries automatically.
4. When you see **Phone paired**, the PIN instructions disappear. The private Wi-Fi warning stays visible. Choose **Jump to bottle details** to skip optional scanning and label reading. It takes you to **Release name** for manual entry, **Purchase date** for a selected match, or the match chooser if you still need to decide. It does not change your draft, select a match, upload an image or save anything. The shortcut is hidden during review and returns when you choose **Edit bottle** or a save succeeds.

   Optionally [scan a JPEG](#scan-a-jpeg) or [type and check a barcode](#check-a-barcode) to use a matching release and package size. For manual entry, you can also [read a label](#read-a-label-optional) if enabled. Check the desktop collection before entering a name and whole mL capacity, and optionally a brand: manual entry creates a new release even if the name already exists. In either mode, you can enter a location and a **Purchase date** in `YYYY-MM-DD` format (for example, `2024-02-29`). Leave the date blank if unknown; the review shows **Not specified**. The date belongs to this bottle, not the release.

   For a new release, you can also enter age in whole years and ABV as a percentage, not as proof. Use a decimal point and up to two decimal places (e.g. `46.25`). Leave unknown values blank; `0` records an actual zero. These fields are not available when adding to a barcode match, which does not edit the existing release.

   In either mode you can enter an optional **Price** and choose a **Currency**. For USD 12.50, enter `12.50` and choose USD. For other currencies, enter whole minor units (for JPY 500, enter `500`). Use `0` with a currency for a free bottle, or leave the price blank and the currency **Unknown**. Clear the amount before switching currencies; Caskhead does not convert it. **Save bottle** sends any entered price over unencrypted HTTP. To keep the price off the network, leave it unknown and add it later under [desktop purchase details](#purchase-details).

   Choose **Review bottle** to move focus to the confirmation heading and bring it into view. Check the price and other details before saving. If needed, follow the error link to the field, correct it and review again. In the review, choose **Edit bottle** or **Save bottle**. If focus stays on **Saving…** in the active page, Caskhead brings the final result into view. If the collection changed or you lose confirmation, check the desktop before adding anything again. A submitted save may still finish. If access was denied, reload the phone page and ask the owner for a fresh PIN. Reloading discards unsaved details.
5. Back on the desktop, confirm cancellation and choose **Revoke phone access** before signing out. This cancels the PIN and disconnects the phone. **Desktop sign-out alone does not revoke access.** Phone access expires after 30 minutes idle or eight hours total. Stop the server to close both listeners and clear pairing. Restart without `--lan` and `--accept-plaintext` to stay desktop-only.

### Scan a JPEG

1. Under **Check a barcode (optional)**, choose **JPEG barcode photo**. The browser may open the rear camera or offer a file picker. Choose a JPEG up to 10 MiB and 20 million pixels; HEIC is not supported. If capture or conversion is unavailable on your phone, [type the barcode](#check-a-barcode) or enter the bottle manually. The feature is a preview, not yet qualified on Android or iOS.
2. Choose **Scan JPEG** to send a scaled PNG to your computer over unencrypted HTTP. The entire photo is visible in the PNG. Crop out private details first. Choosing a file alone sends nothing. Caskhead does not send the original JPEG or save the scan. Your phone may keep its own camera copy.
3. A readable code fills in the format and digits and checks your local catalog. Verify the digits against the label and review the result as for a [typed code](#check-a-barcode). A failed scan can leave a previous match on screen. Check the selected release and size before saving. If no code is found, try a clearer photo or type the code manually.

For practice without real collection data, the [phone testing guide](../development/PHONE_CAPTURE.md) has printable synthetic barcode and label cards for a separate test collection.

### Check a barcode

Under **Check a barcode (optional)**, verify the scanned code or choose the format shown on the label: UPC-A (12 digits), UPC-E (8), EAN-8 (8) or EAN-13 (13). Eight digits alone do not tell you which format to choose. Include all digits, including leading zeros, without spaces or punctuation, then choose **Check barcode**. A successful lookup shows the normalized 14-digit identifier (`GTIN-14`) and checks only your local catalog.

- **One match:** The form fills in the release and package size. Confirm that they match your bottle, or choose **Enter manually (new release)**.
- **Multiple matches:** Choose the right release and size, or choose **Enter manually (new release)**, before reviewing. If labels look alike, compare the release ID on the review screen with the ID shown when you open **Save barcode** in the desktop bottle details (or under **More actions** on the original card). Use **Edit bottle** to change your choice. If unsure, don’t save.
- **No match or lookup unavailable:** You can continue with manual entry. If the code is invalid, use the linked error to return to the field and correct it before checking again. If access is denied, reload and ask the owner for a fresh PIN before saving.

A selected match shows the catalog’s release name and brand as read-only text, with their line breaks intact. The package size is also read-only. Choose **Enter manually (new release)** or edit the barcode format or digits to clear the selection and restore your manual release details. A matched review shows the original format and digits, the GTIN-14, the release, the package size, the purchase date, the price and the location. Nothing is written until **Save bottle**. Saving a match adds a sealed bottle without editing the release or the barcode mapping.

### Check a saved PNG

Under **Barcode image (optional)**, choose a still, non-interlaced PNG up to 10 MiB and 20 million pixels. Use one clear barcode with horizontal or vertical bars and space around it. For JPEG, use [Scan JPEG](#scan-a-jpeg). For HEIC, convert a copy locally or type the code instead. Choosing a file does not send it.

When you choose **Scan PNG**, your phone checks the PNG signature locally before sending. A signature check does not validate the whole image; the computer checks the image too. If the signature passes, the entire original PNG, including any embedded metadata, is sent to your computer over unencrypted HTTP. Use only trusted private Wi-Fi. Crop out private details and remove sensitive metadata first. Caskhead does not save the image or attach it to a bottle. If the image is unsupported, try [Scan JPEG](#scan-a-jpeg) with a JPEG, type the barcode or enter the release manually.

A readable code fills the format and digits and checks your local catalog. Verify the digits against the label before using a match. Review the result as you would a [typed code](#check-a-barcode); scanning never saves a bottle. If scanning is unavailable, the image has no readable code, or the lookup fails, type the code or continue with manual entry.

**Scan PNG** and **Scan JPEG** read barcodes, not printed label text. You do not need to install Tesseract to scan a barcode, type bottle details or use the rest of the app.

### Read a label (optional)

This option appears in the paired manual draft only if the owner [enabled local OCR](CLI_REFERENCE.md#enable-the-optional-paired-ocr-api). It cannot edit an existing barcode match.

1. Choose a JPEG or a still, non-interlaced PNG up to 10 MiB and 20 million pixels. Choosing a file alone sends nothing. When you choose **Read label**:
   - For a JPEG, your phone converts it locally to a PNG with a longest side of at most 2048 pixels. It sends only the converted PNG (up to 10 MiB), not the original JPEG or its metadata.
   - For a PNG, it sends the entire original file, including any metadata.

   Both uploads go to your computer over unencrypted HTTP. Use trusted private Wi-Fi, crop out private details and remove sensitive PNG metadata first. Caskhead does not save the original upload. If JPEG conversion is unavailable, try a PNG or enter the details manually. HEIC is not supported; physical Android and iOS verification is pending.
2. Check the recognized text and source excerpts. **Use** copies just the selected name, brand, age, ABV or capacity into the editable draft. On unlabelled bottles, name and brand suggestions are guesses based on the first plausible text lines. Capacity is shown in mL, with the original unit beside it. A percentage could be a grain proportion, not ABV. Correct the details or enter them manually.
3. The thumbnail preview is metadata-free. **Attach this thumbnail when I save** is unchecked by default. Select it only if you want this preview saved as the bottle photo. **Discard scan** clears the image and suggestions but leaves any details you already applied or typed. A different scan always starts with attachment unchecked.
4. Choose **Review bottle** and check the details and whether a thumbnail will be attached. Nothing is written until **Save bottle**. To check a saved photo, open the bottle’s [photo dialog](#bottle-photos) on the desktop.

## Add a sealed bottle

1. In redesigned **Collection**, check whether the release already exists. Choose **Add bottle** for a new release; matching names are not merged. To reuse an active release, open a matching bottle by name and choose **Add another purchase** under **Shared release**. Verify its Release ID. It does not copy the other purchase’s details or history.
2. Enter **Name** for a new release, **Capacity · mL** in whole mL, and any known details. **Type** is free text and optional. For new releases, you can also enter age in whole years, ABV in basis points (`4525` for 45.25%), batch, release year, mash bill and cask, or [review suggestions from a local catalog](LOCAL_CATALOG.md). Leave unknowns blank. Enter an optional **Purchase date · YYYY-MM-DD** and **Location**. For a known price, enter the **Currency · ISO code** before the amount: USD uses dollars and cents; other currencies use whole minor units. Zero records a free bottle; leave the price blank if unknown. Clear an amount before changing currencies.
3. Choose **Review**, check the IDs, capacity and purchase terms, then choose **Save bottle** once. **Save and add next** opens a blank new-release draft after the save is accepted and the new bottle is found. **Back to edit** changes the review; **Cancel** can leave the draft. Check the current record before choosing **Return to collection**. Filters stay applied and may hide the saved purchase.

If the save is uncertain, keep the reviewed Bottle ID and use **Check again** to read the current record without saving. If access ended, reopen the same collection and [find the exact Bottle ID](#find-an-exact-bottle-id), including archived bottles. A missing result is not proof the save failed. Do not resubmit.

**Original entry and reuse forms.** Use **Original entry form** from redesigned **Collection**, **Add bottle** from **Overview**, or the following controls on the [original collection](#original-collection-and-shared-pages):

1. Check the collection first. On a matching bottle, open **More actions** and choose **Add another of this release** to reuse its catalog entry. Check the name, brand and Release ID against the card before saving. The new bottle does not inherit the old bottle’s capacity, purchase date, price, location or history. Retired releases do not offer this action. For a different release, choose **Add bottle** and enter a name and optional brand. This always creates a new release, even for a matching name.
2. Enter the full capacity in whole mL (for example, `700`). For a new release, optionally enter a [Type](DRINKS.md) or open **Type suggestions**; another purchase of an existing release uses its saved Type. The date, price, currency and location are grouped under **Optional purchase details**. Leave the optional brand or location empty if unknown; spaces alone are not valid. Leave the purchase date empty if unknown, or use `YYYY-MM-DD` (for example, `2024-02-29`). Name, brand and location accept up to 512 UTF-8 bytes each, not 512 characters; some characters use more than one byte.
3. To record a price, choose a currency and enter the amount. For USD, enter dollars and cents (for example, `12.50`); for other currencies, enter whole minor units. Use `0` with a currency for a free bottle. If the price is unknown, leave it blank and keep currency set to **Unknown**. Clear the price before switching currencies.
4. Choose **Review bottle** and check the purchase date, exact amount and currency, and other details. No data is saved yet. In either form, a warning appears beside the invalid field and puts focus on that field. Use the warning link to return to it. For an invalid name, brand or location containing a pasted invisible null character or broken character, clear and retype the affected value instead of pasting it again. Leave an optional field empty if you do not need it. Choose **Review bottle** again.
5. Choose **Edit** to correct the draft or **Return to collection** and **Discard draft** to leave without saving. To confirm, choose **Save bottle** to stay on the page and see **Bottle saved**, or **Save and add next** to open a blank form for a new release after a successful save. For another bottle of the same release, return to the collection and choose **Add another of this release** again.

Use Tab and Shift+Tab to move through either draft. At high zoom, the form scrolls to show the focused control and its outline when they fit. Tabbing does not change the draft or save it.

The header links to **Collection** and **Desktop settings** (**Owner session** in the browser service) stay available while entering and reviewing either kind of bottle. See [Leaving a desktop draft](#leaving-a-desktop-draft) for what happens when you activate them. Confirming a save puts keyboard focus on **Saving…**. If you Tab to **Return to collection** while waiting, the status update does not pull focus back. A successful **Save and add next** opens the new form unless you already chose **Leave page**. In that case, Caskhead follows the link you chose.

Each bottle starts sealed and full. Your previous filters still apply when you return to the collection. The collection list omits the saved price and date; open [**Edit purchase**](#purchase-details) to check them.

In the native app, both bottle forms show the **proposed Bottle ID** in the locked review as soon as you confirm the save. If you follow a collection or settings link while the save is pending or unconfirmed, choose **Stay here** to keep the review open and note the ID. **Leave page** does not cancel the save. If the connection drops or you do not see confirmation, **do not submit again**. Open a fresh Caskhead window on the same collection and [filter by the proposed Bottle ID](#find-an-exact-bottle-id), with archived bottles included. Compare the full ID on the result card, then use **Edit purchase** on an active match if you need to verify the saved date or price.

If no ID is shown (for example, in the browser preview), check the release and purchase details in the collection. Not finding the bottle on the first check does not prove the save failed: a request already sent may still finish after you leave or sign out. If the release changed, check the current release before starting a fresh draft. Reloading discards an unsaved draft.

### Scan a label on Linux desktop

[Launch the Linux desktop app with local OCR enabled](INSTALLATION.md#optional-local-label-reading), then choose **Add bottle**. In **Scan a label (optional)**, pick a clear PNG or JPEG and select **Read label**. The reader runs on this computer. Use and edit the proposed name, brand and capacity as needed. To keep the preview, select **Attach this thumbnail when I save**, then **Review** → **Save bottle** (in the separate original entry form, **Review bottle** → **Save bottle**). Caskhead does not save the original scan. Use **Discard scan** to clear the image without losing your form edits, or skip scanning and enter everything by hand. This is for new releases only; it does not change an existing release or its bottle photos.

## Add a wish

1. In redesigned **Collection**, choose **Wishlist** → **Add wish by name**. Or open a bottle by name and choose **Wish for release** if the release is active. That wish refers to the shared release, not the purchase.
2. Choose a priority and enter any target price, rarity, wish date, notes or manual references. Use USD dollars and cents or other currencies’ whole minor units; leave the price blank if unknown. Enter up to 16 HTTP or HTTPS references on separate lines; they are saved as text and not fetched.
3. Choose **Review** → **Save wish** and check the entry that appears in **Wishlist**. If not verified, keep the draft ID and use **Check again** or [check the saved list](#view-wishlist). Do not submit another draft to resolve uncertainty.

**Original wish form:**

1. On the original desktop **Collection** page, open **Cellar menu** and choose **Add wish by name** to enter a draft name, even when the collection is empty. Or open **More actions** on a card for an active catalog release and choose **Add wish for this release**. Check its name, brand and Release ID. The wish refers to the shared release, not the individual bottle.
2. Choose low, normal or high priority. Rarity, date, notes and target price are optional. For USD 12.50, enter `12.50` and select USD; enter whole minor units for other currencies. Use `0` with a currency for a known zero price. For an unknown price, leave the amount blank and the currency **Unknown**. Clear the amount before switching currencies.
3. Optionally enter up to 16 `http://` or `https://` references, one per line with no blank lines. Caskhead stores these as plain text, in order, and does not open or fetch them.
4. Choose **Review wish**. Follow any warning to correct the field and review again. Use **Edit** to revise or **Return to collection** and **Discard draft** to leave without sending the draft. Only **Save wish** submits it. This does not create or edit a release or bottle.

In the native window, the locked review shows the **Proposed Wish ID** when you choose **Save wish**, and **Saved Wish ID** only after confirmation. If this submission was rejected or the result is unconfirmed, **do not resubmit**. Note the proposed ID before leaving. Open a fresh Caskhead window on the same collection and choose [**View wishlist**](#view-wishlist). Match the exact Wish ID, not just the name. If an unconfirmed wish is absent on the first check, the request may still finish. For a rejected catalog wish, check the current release details before starting a new draft. In the browser service, note the wish ID from the status and follow **Return to collection** to open the wishlist. [Full ZIP backups](BACKUP_RESTORE.md) include wishes; collection CSV does not.

## Add a tasting

1. In redesigned **Collection**, open the bottle by name, check its full Bottle ID and choose **Add tasting**. On an archived purchase, **History** is read-only and **Add tasting** is unavailable.
2. Enter **Date · YYYY-MM-DD**, optional **Rating · 0–10 or unrated** (up to one decimal place), and any observations. Blank means unrated, not zero. Type each flavor tag and choose **Add tag** or press Enter. Use **Rename** and **Update tag** to change one, **Remove** to delete one, or **Cancel tag** to clear a pending change. Add or cancel unfinished tag text before review. You can save up to 32 flavor tags, separate from the bottle’s own tags.
3. Choose **Review** → **Save tasting**. Check the saved note in **Tasting history** before adding another. If you lose confirmation, follow [the read-only checks below](#if-a-tasting-save-is-not-confirmed).

**Original tasting form:**

1. On the original desktop collection card for the bottle you tasted, choose **Add tasting**. Check the contents, location and full Bottle ID so you record it against the right purchase. The Bottle ID stays visible during review. Open **Release ID and location** to check the shared catalog entry or shelf. Archived bottles do not offer this action.
2. Enter the date. Optionally enter a rating from 0 to 10 with at most one decimal place (for example, `7.5`). Leave an unknown rating blank; `0` records zero. Each observation (nose, palate, finish or notes) allows up to 16 KiB of UTF-8 text. Type a flavor and choose **Add tag** or press Enter. Select a chip to rename it, press Enter to update or Escape to cancel, or use × to remove it. Review also includes valid text still in the field. You can add up to 32 flavor tags (64 UTF-8 bytes each). These do not change the bottle’s tags.
3. Choose **Review tasting**. Follow any linked error to correct the field and review again. **Edit tasting** returns to the draft; **Return to collection** leaves without sending it. Only **Save tasting** sends the reviewed note. You can add more than one note for the same bottle and date by opening a new draft after a confirmed save.

The top navigation keeps **Collection** and **Desktop settings** (**Owner session** in the browser service) available while entering or reviewing a tasting. Tab or Shift+Tab to **Skip to content** and press Enter to return focus to the **Add tasting** heading. Before saving, choose **Discard draft** when prompted to confirm leaving.

If you switch tabs or windows while a tasting saves, the result appears when you return without jumping to it.

### If a tasting save is not confirmed

In the redesigned journal, use **Check again** to read the saved list, and **Older tastings** if needed. Keep the draft Tasting ID and Bottle ID before leaving an unverified review. In a fresh window or session on the same collection, find the exact bottle (include archived purchases if needed), choose **History**, and compare the full Tasting ID. A missing match does not prove rejection. Do not resubmit.

**Original tasting form:** In the native app, choosing **Save tasting** locks the review and shows the full **Bottle ID** and **Proposed Tasting ID** while **Saving…** is displayed. The IDs stay in the review if the save is not confirmed. The bottle details are from when you opened the form and may be out of date.

If you choose **Collection**, **Return to collection** or **Desktop settings** while saving or after an unconfirmed result, choose **Stay here** or press Escape to keep the locked review open. Wait for the result if the save is still pending, or note both IDs before leaving. **Leave page** does not cancel the save. If the result arrives while the warning is open, the warning closes; follow the link again if you still want to leave.

**Do not resubmit.** The request may still complete after you leave the page.

Reopen Caskhead with the same collection and [filter by the exact Bottle ID](#find-an-exact-bottle-id), not the release name. Include archived bottles if needed. Open [Tasting history](#view-tasting-history) for that bottle and compare the full tasting ID and observations, paging to older notes if needed. Not seeing the ID is not a reason to resubmit; the original request may not have finished.

In the separate browser service, keep the tasting ID from the status message when shown and check the same bottle’s history.

## View tasting history

In redesigned **Collection**, open the bottle by name and choose **History**. Compare the full Bottle ID; where two bottles share a release, each has its own history. For archived purchases, use **Filters & sort** → **Include archived** → **Apply** first. Use **Older tastings** to load older notes and **Newest** to start again when offered. A recorded purchase date appears among the events. Use **Read current purchase** if the selected purchase changed, or reopen history from refreshed results. See [the bottle timeline](TIMELINE.md).

**Original tasting history:** Choose **Tasting history** on the original desktop card for the purchase you want. Check the bottle name, location and full Bottle ID in the selected bottle summary to distinguish purchases of the same release. Open **Release ID and location** to check the shared catalog entry and shelf. To find an archived bottle, select **Include archived bottles** and apply the filters.

The [bottle timeline](TIMELINE.md) shows the purchase date, if recorded, and up to ten tasting notes per page. Notes appear by tasting date, newest first; notes on the same date are ordered by tasting ID, not time of entry. **Show next page of tastings** replaces the current events with older ones. The top navigation has **Skip to content**, **Collection** and **Desktop settings** (**Owner session** in the browser service). To check for newly saved notes, return to the collection and reopen the bottle’s history.

If the native history view reports **Bottle changed**, the selected details are marked as earlier information and the old notes and paging control are cleared. Open a fresh Caskhead window with the same collection, apply filters with **Include archived bottles** selected, and reopen history for the same Bottle ID. The app does not repeat the read automatically. In the browser service, return to the collection and reopen the current bottle’s history.

If you switch tabs or windows during a read, the notes or error still update without jumping to the status message. A missing rating appears as **Unrated**, not zero. This screen is read-only. Note text stays off the collection list and out of collection CSV. [Full ZIP backups](BACKUP_RESTORE.md) include tasting notes and tags.

## Convert a wish to a sealed bottle

1. In redesigned **Collection**, choose **Wishlist** and open **Private details** to verify the Wish ID. Choose **Convert to bottle** if the wish is unconverted and its release is not retired.
2. Enter whole mL capacity and the actual purchase details. The target price and wish date aren’t copied. A wish by name creates a new release; a catalog wish reuses its release.
3. Choose **Review**, note the Wish ID and **New bottle** ID, then choose **Confirm conversion** once. Check for the linked **Bottle ID** in **Wishlist**. If unverified, use **Check again** and compare both IDs before changing anything. A different linked ID is not the purchase you just reviewed. Do not resubmit an uncertain conversion.

**Original conversion form:**

1. In the original **Collection**, choose **View wishlist**. Check the wish ID and choose **Convert wish to a sealed bottle**. Already converted wishes and wishes for retired releases do not offer this action.
2. Check the name. A draft name creates a new release with that exact name. A catalog wish adds the bottle to the existing release. Enter the capacity in whole mL and any known purchase details. Enter the actual price in dollars and cents for USD or in whole minor units for other currencies, as in [Add a sealed bottle](#add-a-sealed-bottle). Leave unknown values blank. The target price and wish date are not used as the actual purchase price and date.
3. Choose **Review bottle**. Use **Edit** to correct the details or **Return to collection** and **Discard draft** to cancel. **Save bottle** creates one full, sealed bottle and keeps the wish linked to it, even if you later archive the bottle.

In the native window, the review shows the **Wish ID** and the **Proposed Bottle ID**. Only a confirmed save changes the label to **Saved Bottle ID**. If this submission was rejected or the result is unconfirmed, **do not resubmit**. Note both IDs before leaving. Open a fresh Caskhead window on the same collection, choose [**View wishlist**](#view-wishlist), then find the exact Wish ID:

- A matching **Bottle ID** identifies this purchase, even if the bottle was archived.
- A different **Bottle ID** means another purchase is linked to the same wish.
- **Not converted** on the first check does not prove an unconfirmed save failed. A sent request can still finish after you leave.

If the catalog changed, check the current release before reviewing a new purchase. In the browser service, keep the Wish ID from the status and use **Return to collection** to check its conversion link in the wishlist.

## View wishlist

For a read-only summary in a local terminal, use [`caskhead wishlist list`](CLI_REFERENCE.md#list-saved-wishes). Use the desktop view for prices, notes and references.

In redesigned **Collection**, choose **Wishlist**. Expand **Private details** to see the Wish ID, notes and references. Use **Older wishes** when offered, or **Newest** to start again. A converted wish shows its linked Bottle ID even after that bottle is archived. The list works even if Collection is empty or filtered.

**Original wishlist:** On the original **Collection**, choose **View wishlist**. Expand **Wish details** for the full Wish ID and references. It works even when the collection has no bottles or its filters match none. Viewing wishes does not change them. The list is independent of collection filters. It shows up to ten wishes at a time, newest saved first. Choose **Show next page of wishes** for older entries, or **Return to collection** to leave and start again from the newest page.

The wishlist, wish editor and conversion editor all have **Collection** and **Desktop settings** (**Owner session** in the browser service) links at the top, even during review. With a keyboard, use **Skip to content** to focus the current view’s heading. These links do not submit a draft. Wishlist reads, wish saves and conversions still report their results if you switch tabs or windows, without jumping to the status message.

A wish shows its draft name or the catalog release’s current name, brand and retirement status. USD target prices are displayed in dollars and cents (for example, `$12.50`); other currencies are shown in whole minor units. A known zero such as `$0.00` is not an unspecified price. A converted wish shows the linked bottle ID even if the bottle was later archived. References appear as plain text; Caskhead does not open them or fetch previews.

If a save was interrupted, compare the wish ID before doing anything else. A save can still complete after the first read, so not seeing the ID is not a reason to resubmit. The wishlist is not available to paired phones. Collection CSV still does not include wishes; use a [full ZIP backup](BACKUP_RESTORE.md).

## Leaving a desktop draft

In redesigned Collection dialogs, **Back to edit** returns from review without saving. If you leave after making changes, **Keep editing** preserves them and **Discard** drops the unsaved draft. A journal with an unverified result offers **Keep checking** or **Leave recovery**; record the IDs before leaving. Closing or disconnecting does not undo a write already sent. Use the read-back or look up the exact record before trying another save.

**Separate original forms and shared collector/transfer pages:** When you activate **Collection**, **Return to collection**, or **Desktop settings** (**Owner session** in the browser service) in the current tab or window, Caskhead asks before leaving an edited or reviewed draft. This applies when adding a bottle, recording a tasting, adding or converting a wish, editing a shared release, saving a barcode mapping or editing a bottle’s purchase, contents, tags or custom fields. Choose **Keep editing** or **Stay here**, or press Escape, to keep the draft or review open and return focus to the link. **Discard draft** follows the link without saving. Untouched forms and confirmed saves do not prompt.

The same warning covers **Collection** and **Desktop settings** (**Owner session**) when setting up or scoring a private flight, creating or changing an infinity bottle, or creating a set or changing a slot link. It also covers paging and opening another record or flight view in the same window. A score sheet that opens in a new tab leaves your draft in place. After an unconfirmed save, the recovery link takes you directly to the saved record so you can check it before trying again.

In the native window, modifier-clicking or middle-clicking these links also asks before leaving. The browser service leaves those clicks to your browser.

After you confirm a CSV import, bottle archive or restore, or shared release retirement or restore, the links also warn you if the save is pending or unconfirmed. Opening an archive, restore or retirement review alone does not prompt.

For bottle or release status changes in the native app, **Stay here** keeps the locked review. If you choose **Leave page**, first note the [Bottle ID for archive or restore](#archive-and-restore-bottles) or the [Release ID for retirement or restore](#retire-or-restore-a-release). Check that exact record in a fresh Caskhead window on the same collection without resubmitting.

While a save is pending or its result is unconfirmed, choose **Leave page** to continue. Leaving does not cancel a request already sent. Check the saved state before trying again. For collector changes, reopen the saved flight, blend ledger or set; the shelf cards do not show those changes. For pending or unconfirmed native flight, blend, set, barcode, tasting, shared release and bottle saves, **Stay here** keeps the locked review and returns focus to the link. For a new bottle, [note the proposed Bottle ID before leaving](#add-a-sealed-bottle). For purchase, contents, tags or fields, [note the Bottle ID before leaving](#if-a-native-bottle-edit-save-is-not-confirmed). For a shared release edit, [note the Release ID instead](#if-a-native-shared-release-save-is-not-confirmed). [Note the Flight ID before leaving a flight review](#if-a-native-flight-save-is-not-confirmed). [Note the Infinity ID before leaving a blend review](#if-a-native-infinity-save-is-not-confirmed). You can [check the reviewed mapping in the native app](#if-a-barcode-save-is-not-confirmed) before leaving, without a phone. If invalid barcode input reopens the editor, the warning offers **Keep editing** or **Discard draft**. If the native app rejects the mapping because the release changed or is unavailable, it offers **Stay here** or **Discard draft** instead. The prompt does not cover browser Back, reload, closing a tab or window, or opening links in another tab. It does not save or recover drafts.

### If the desktop disconnects

If you see **Desktop disconnected** in the native app, note any IDs shown in the review before closing the window and reopening Caskhead with the same collection. There is no sign-in step, and unsaved drafts do not carry over. An interrupted save may still finish, but Caskhead does not retry it. Before repeating a save, check the affected bottle or release, [check the original tasting ID in **Tasting history**](#if-a-tasting-save-is-not-confirmed), compare the [wish ID](#add-a-wish) or [wish and proposed bottle IDs](#convert-a-wish-to-a-sealed-bottle) in **Wishlist** (**View wishlist** in the original collection), [find the exact blend and check its ledger](#if-a-native-infinity-save-is-not-confirmed), or reopen the [exact flight](#if-a-native-flight-save-is-not-confirmed) or [exact set](#if-a-native-set-save-is-not-confirmed). For an unconfirmed CSV import, follow the [read-only checks below](#desktop-csv-import). A confirmed save is still saved if a later check fails.

On a shared collector page, if checking a new flight, blend or set shows **Record not found**, note the ID and choose **check the saved list**. No match yet does not prove the save failed. Do not resubmit.

If the separate `serve --owner` browser preview reports an expired session, restart that service and sign in again. A message that a change was not authorized is not a desktop disconnection.

## Navigate desktop editors

In redesigned **Collection**, select a result’s name to see its details. **This purchase** groups purchase-specific actions; **Shared release** groups catalog actions. Before editing, apply or clear any draft filters. Check the Bottle ID for a purchase edit and the Release ID and linked purchase count for a catalog edit. **Review** displays the proposed change; **Back to edit** does not submit it. After a save, use the read-back and **Return to collection**; use **Back to results** to leave the detail view without changing the search. If the save is uncertain, keep the IDs, use **Check again** when offered, and do not replay the write.

**Separate original editors:** In the shared release, tags and fields, purchase, contents and barcode editors, the top navigation stays available during editing and review. It’s also available when reviewing bottle archive or restore and release retirement or restore. Use Tab or Shift+Tab to reach **Skip to content**, then press Enter to focus the heading. Use **Collection** to return to your bottles or **Desktop settings** to manage the window. The browser service has **Owner session** instead.

In **Edit purchase**, **Edit contents** and **Edit tags and fields**, compare the full **Bottle ID** in the selected bottle summary with the card before saving. It stays visible during review. Open **Release ID** separately if you need the shared catalog reference. Opening or closing it does not change the draft or save anything.

On review screens for bottle entry, purchase, contents, tags and fields, tasting, wish entry and wish conversion, the buttons move onto another line if space is tight. Tab still reaches **Edit** before the save buttons. On both bottle entry forms, the **Save and add next** hint stays below the buttons.

In **Edit purchase**, **Edit contents** and **Edit tags and fields**, the [draft warning](#leaving-a-desktop-draft) also covers **Return to collection**. Adding or removing a tag or field counts as an edit. Leaving discards unsaved changes. A save you already confirmed may still finish; follow the [native recovery steps](#if-a-native-bottle-edit-save-is-not-confirmed) if the app cannot confirm it.

## If an editor cannot open

In the redesigned editor, follow the error message. Use **Refresh collection** when offered, or close the editor and reopen the exact purchase from refreshed results. If access ended, reopen the window or sign in again. Opening the editor writes nothing.

**Separate original editors:** **Edit purchase**, **Edit tags and fields** and **Edit shared release** check the selected record before showing the form. If the details cannot load, the form stays hidden. The message gets focus only if the tab is active and you haven't moved focus from the opening heading. If access ended, follow the [recovery steps for your mode](#if-the-desktop-disconnects). Otherwise, choose **Collection** or **Return to collection** and check the current bottle and release IDs before opening the editor again. Opening an editor does not save changes.

## If the app rejects a purchase or metadata save

If the redesigned editor reports a revision or identity conflict, choose **Refresh collection** when offered, find the same Bottle ID and compare the current values before starting a new review. A lost response is different from a confirmed rejection; use **Check again** without sending the change again.

**Separate original editors:** If the Caskhead app says your changes were not saved because the bottle changed or is no longer editable, keep the review open. It shows what was loaded when you opened the editor, which may now be out of date, and what you proposed. The app does not retry the save.

Open a fresh Caskhead window with the same collection and find the same **Bottle ID**, not just the same release name. Clear filters or include archived bottles if needed. If the bottle is active, open **Edit purchase** or **Edit tags and fields** to check the saved values before making a fresh review.

Note your proposal before leaving. **Stay here** keeps the locked review open for comparison; **Discard draft** removes it. The draft does not carry over to the new window. An [unconfirmed save](#if-a-native-bottle-edit-save-is-not-confirmed) is different: it may have succeeded.

## If a native bottle edit save is not confirmed

If the redesigned editor shows **Outcome uncertain**, record the full Bottle ID and use **Check again**. If the app disconnected, reopen the same collection, find that exact ID (including archived bottles if needed) and compare the saved values. A newer revision or missing match doesn't establish the outcome. Do not resubmit.

**Separate original editors:** If **Edit purchase**, **Edit contents** or **Edit tags and fields** shows **Save not confirmed**, do not resubmit. The save may already have succeeded or may still finish. The locked review keeps the **Bottle ID** and your proposal visible and labels the earlier values **When opened (may be out of date)**.

Keep that review open and open a fresh Caskhead window on the same collection. [Filter by the exact Bottle ID](#find-an-exact-bottle-id), not the release name. Include archived bottles if needed. For an active bottle, open the matching editor to compare the saved values without saving again. If the bottle is archived, check its status on the card; the editors are unavailable. A first check that doesn’t show the proposed values does not prove the save failed.

While saving or after an unconfirmed result, **Stay here** or Escape keeps the review open and returns focus to the link. **Leave page** follows the link without canceling or retrying the save. Note the Bottle ID before leaving.

## While a desktop catalog save is pending

The redesigned dialog shows **Saving once…** and then reports its outcome. Check the current record before leaving an uncertain result. **Check again** reads it without submitting another change.

**Separate original editors:** When you confirm tags and fields, shared release changes, retirement or restoration, keyboard focus moves to **Saving…**. Press Tab to reach the return link while you wait. When the result arrives, it does not move your focus. A save already sent may still finish after you return to the collection. If you don’t see confirmation, check the current bottle or release before trying again.

## Edit a shared release

1. In redesigned **Collection**, open a bottle by name and choose **Shared release** → **Edit shared release**. Verify the Release ID and linked purchase count. All linked bottles, even archived ones, share the edit; their purchase details and distillery link do not change. Retired releases cannot be edited.
2. Keep **Name**; clear optional fields to remove their values. In this editor **ABV · basis points (4500 = 45%)** takes a whole number: enter `4525` for 45.25%, not `45.25` or proof.
3. Choose **Review**, compare the release and count, then **Confirm · N linked** (where N is the displayed count). Check the current record. For an uncertain result, use **Check again** and compare the full Release ID; don't resubmit.

**Original shared release editor** (ABV is entered as a percentage here):

1. Choose **Edit shared release** on a bottle. Compare the name, brand and full **Release ID** under **Selected release** with the card, and check the number of purchases affected. The change applies to **every bottle of this release**, even archived bottles and those outside your filters. Open **Source purchase** to check the Bottle ID, contents summary or location of the originating bottle. Toggling it does not change the draft or save anything. Retired releases cannot be edited. To change just one bottle, use its purchase, contents or tags controls instead.
2. Keep a name. To remove an optional value, clear the entire field. Spaces and line breaks alone trigger a warning, even when pasted from another application. Text fields accept up to 512 UTF-8 bytes each, except release notes (16 KiB). Enter ABV as a percentage, for example `45.25`, not proof. The distillery link and individual purchases stay unchanged.
3. Choose **Review changes**. If a field is invalid, it gets focus and a warning appears directly below it. Use the link in the warning to return to that field, correct it and review again. Compare current and proposed details and check the Release ID and purchase count again. Choose **Edit** to revise, **Return to collection** and then **Discard draft** to leave without saving, or **Save shared changes** to confirm.

If the native app reports **Stale shared release review** after you confirm, your proposal was not saved. The old details and purchase count are marked as possibly out of date and the unsaved proposal stays visible, but you cannot save it from that review. To compare without discarding it, open another Caskhead window on the same collection. Find the same **Release ID** and check the saved details and current purchase count before making a fresh review. Clear filters or include archived bottles if you cannot find a linked bottle. In the stale review, **Return to collection** → **Stay here** keeps the locked proposal open for comparison. **Discard draft** leaves without saving.

If the editor cannot load the release, or the browser service reports that the release or purchase count changed, return to the collection and select it again. If a save is not confirmed in the browser service, check what was saved before trying again; a lost reply does not mean rejection.

### If a native shared release save is not confirmed

In the redesigned dialog, keep the **Release ID** and use **Check again**. If disconnected, reopen the same collection and locate a linked bottle by exact Release ID; check the saved details without saving. Do not resubmit.

**Original shared release editor:** **Shared release save not confirmed** means the change may have been saved. The locked review keeps your proposal and full **Release ID** under **Selected release**, and labels the details and purchase count from when you opened the editor as possibly out of date. **Do not resubmit.** If you follow a collection or settings link while the save is pending or unconfirmed, **Stay here** or Escape keeps the review open and returns focus to the link. Note the Release ID before choosing **Leave page**; leaving does not cancel the save.

Open a fresh Caskhead window on the same collection. Find a bottle with the exact **Release ID**, not just the same name or brand. Clear filters or include archived bottles if needed. On an active release, open **Edit shared release** to compare the saved details and purchase count without saving. If the proposal is not reflected on the first check, the original save may still finish. Check again without resubmitting. Caskhead does not retry the save.

## Save a barcode for a release

1. In redesigned **Collection**, open a bottle from an active release and choose **Shared release** → **Save barcode**. Check the Release ID. Choose the format on the package (`UPC_A`, `UPC_E`, `EAN_8` or `EAN_13`), enter all digits including leading zeros, and set **Package · mL** to the label size, not the remaining amount.
2. Choose **Review** and check the digits, format and size. **Check saved mapping** is a read-only exact check in the native app. Choose **Confirm save** to store the reviewed mapping. It applies to the catalog release and can coexist with another mapping for the same code. There is no mapping list or delete control. If unconfirmed, keep the reviewed details and use [an exact mapping check](#if-a-barcode-save-is-not-confirmed), not another save.

**Original barcode form:**

1. On a bottle card for an active release, choose **Save barcode**. Check that the release is the one on the package. Compare the full **Release ID** with the card if names and brands match. This adds a mapping for the shared release, not for that individual purchase.
2. Choose the format printed on the package: UPC-A (12 digits), UPC-E (8), EAN-8 (8) or EAN-13 (13). Eight digits do not tell you which format to use. Enter all the digits, including leading zeros, with no spaces or punctuation. Enter the package size on the label in whole mL, such as `750`, not the bottle's remaining amount.
3. Choose **Review barcode** and check the Release ID, format, digits and size. In the native app, **Check saved mapping** tells you whether that exact mapping is already stored without saving it. Choose **Edit barcode or size** to correct the draft, **Return to collection** and then **Discard draft** to leave without saving, or **Confirm save barcode** to save. If a linked error appears, correct the indicated field and review again.

Warnings appear beside the invalid field. Confirmation focuses **Saving…**. If the server rejects the barcode, the draft reopens with a linked warning beside **Barcode digits**. Focus returns to that field only if you’re still on **Saving…** in the active tab or window. If you’ve moved to **Return to collection** or the top navigation, the warning appears without taking focus.

Saving the same barcode key, release and size again does not create a duplicate. A different release or size adds another choice rather than replacing an earlier one. This does not change any release details or purchases. The desktop form does not list or remove saved mappings. The paired phone can [look them up by code](#check-a-barcode).

If the native app says the release changed or is unavailable and shows **Proposed mapping (not saved)**, this submission was rejected. Keep the review open and look for the same **Release ID** in a fresh Caskhead window on the same collection. Clear filters or include archived bottles if needed. If the release is still active and you want to save the mapping, start a fresh review there. The old review cannot be submitted again. If you follow a collection or settings link, choose **Stay here** or press Escape to keep the locked review and return focus to the link. **Discard draft** follows the link without saving. In the separate browser preview, return to the collection to check the current release.

### If a barcode save is not confirmed

**Save not confirmed** is not a rejection. The request may still finish after you leave. Do not resubmit it. In the native app, the locked review keeps the **Release ID**, format, original digits and package size together. Choose **Check saved mapping** to check just that mapping without writing or using a phone. A match means it was stored when checked, even if the release is now retired; it may have been saved earlier. No match does not prove the save failed. A failed check does not tell you whether a mapping exists.

You can leave without checking. Note the reviewed details privately if you need them later: the review does not carry over to a new window, and the collection does not list saved mappings. If the desktop disconnects, reopen the same collection. If the release is still active, start a fresh barcode review with the same details and choose **Check saved mapping**, not **Confirm save** (**Confirm save barcode** on the original form). In the redesigned receipt, **Check again** also reads the mapping without writing.

The separate browser preview does not have **Check saved mapping**. If you already have a phone paired to the same collection, [**Check barcode**](#check-a-barcode) can show an active mapping. Enter the original format and digits and use **Review bottle** on a matching choice to compare the **Release ID** and package size without choosing **Save bottle**. The phone does not show retired releases.

## Retire or restore a release

Retiring a release stops new purchases against it and prevents edits to the shared details. It does **not** hide your bottles, change their histories or prevent individual bottle edits. To hide a purchase instead, choose **Archive bottle**.

In redesigned **Collection**, open a linked bottle by name and choose **Shared release** → **Retire release** (or **Restore release** for a retired one). Choose **Review**, verify the Release ID and linked purchase count, then **Confirm · N linked**. Verify the current record before leaving. To find a linked archived purchase, use **Filters & sort** → **Include archived** → **Apply**. Restoring the release does not restore archived purchases. If the outcome is uncertain, use **Check again** or reopen the same release to compare its current state before changing it again.

**Original retirement and restoration forms:**

1. On any linked bottle, choose **Retire shared release**. Check the name, brand, full **Release ID** and total purchases, including archived bottles and those outside your filters. Open **Source purchase** if you need to identify the originating bottle. This does not confirm retirement. Choose **Return to the collection** to cancel or **Confirm retirement** to proceed.
2. To reverse it, find a linked bottle (select **Include archived bottles** and apply filters if necessary). Choose **Restore shared release**, check the Release ID and purchase count again, and choose **Confirm release restore**. Archived bottles stay archived.

If Caskhead cannot check purchases when you open a review, confirmation stays disabled. The message gains focus only if the tab or window is active and you haven’t moved focus from the opening heading. If you see **Cannot check purchases** or **Release or purchase count changed**, choose **Return to the collection**, find the release again and review the current count. If access ended, follow the [recovery steps for your mode](#if-the-desktop-disconnects).

If the native app reports **Retirement rejected** or **Restoration rejected**, that confirmation did not save. **Save not confirmed** means the reply did not establish the outcome; the change may have saved. In either case the native review keeps the earlier details and labels the reviewed count as possibly out of date. It does not retry. To compare without closing the review, open a fresh Caskhead window on the same collection and find the same **Release ID**. In the browser service, return to the collection to check the current release.

On a linked bottle, **Restore shared release** means the release is retired; **Retire shared release** means it is active. Open that action to read the current purchase count without confirming. [Clear filters or include archived bottles](#finding-bottles) if you cannot find a linked bottle. Check what was saved before making another change.

## Finding bottles

1. In redesigned **Collection**, enter part of the name or brand in **Search name or brand** and choose **Apply**. `%` and `_` are literal; text matches ignore ASCII case. Under **Filters & sort**, combine exact **Type**, **Location** or **Tag** with **Status**, **Bottle ID** or **Include archived**. Under **Sort**, choose `name`, **Newest purchase** or **Least remaining**. Unknown purchase dates sort last for **Newest purchase**; Bottle ID breaks ties.
2. Check the **Applied** line above the results. Pending edits don't change the results or print scope; apply or clear them before paging, editing bottles or exporting CSV. Choose **Clear** to reset to the first unarchived page. Use **First page**, **Previous** or **Next page** when offered. If another tab changed the session’s filters, use **Refresh and keep edits** to inspect both the current scope and your unapplied changes, or **Discard edits and reload**.
3. Choose **Shelf**, **Cards** or **Table** without changing the result set. Select the bottle’s name for details; **Focus** only changes the **In focus** preview. Check its location and select **Copy Bottle ID** to copy the full purchase ID. If clipboard access fails, copy the selected field manually. **Release ID** identifies the shared catalog entry, not the purchase. Choose **Back to results** to return to the list.

**Original collection:** **Add bottle** is next to the **Collection** heading. Use **Dashboard** or **View wishlist** directly. On a page with results, select [**Shelf view**](SHELF.md#original-shelf-view) to put photo previews first without changing the result set. Open **Cellar menu** for collector tools, CSV import and **Desktop settings** (**Owner session** in the browser service). **Add tasting** (active bottles) and **Tasting history** are shown directly on the card. Open **More actions** on the card to see the full Release ID and find purchase or release edits, duplicates, barcode mappings, photos and archive or restore actions.

Collection cards and desktop action summaries show saved line breaks and repeated spaces in release names, brands and locations. Check these details before confirming an action. This does not change which values the filters or add form accept.

Two catalog entries can have the same name and brand. Compare the full **Release ID** on the card with the one shown when adding another bottle or a catalog wish. All purchases linked to that entry share the same Release ID.

Use **Bottle ID** to distinguish purchases even when release, status and location match. Use **Release ID** for the shared catalog entry. For an exact match or recovery, use the full ID, not its short suffix. Expand **Bottle ID** on the card and choose **Copy full Bottle ID**. If automatic copying fails, copy the selected digits with Ctrl+C (Command+C on macOS), or select the 32 digits manually first. The short form can lengthen to distinguish similar purchases in the displayed results; the stored ID never changes. The name-or-brand search does not search IDs.

At the top of **Collection**, press Tab to reveal **Skip to results** and use it to move past the filters and export controls. When more than one page is available, choose **Skip to page controls** to bypass the bottle cards. With a keyboard, press Enter on the shortcut, then Tab to reach the first available action there.

Search for part of a release name or brand. `%` and `_` are ordinary characters, not wildcards. Open **Advanced filters** to narrow by type, location, bottle status, a current tag or [exact Bottle ID](#find-an-exact-bottle-id), change sort order or include archived bottles. Use Tab or Shift+Tab to move to **Search name or brand**, **Type**, **Location** and **Tag**; the page scrolls if needed to show the focused field. Press Enter in these fields to add a line break. Choose **Apply filters** to run the search. Text matches ignore capitalization for ASCII letters only. Archived bottles are hidden unless requested. Retiring a release does not hide the bottles you own.

Under **Sort by**, choose **Release name**, **Newest purchase** (unknown dates last) or **Least remaining** (volume left). With a keyboard, Tab to the selected order and use the arrow keys to change it. Ties use bottle ID. Choose **Apply filters** to see up to 25 matches per page. For example, enter a storage location and choose **Opened** to find open bottles there. Use exact type and location names. Leave unused fields empty. Line breaks matter: `Oak` followed by `Rye` on the next line matches a different tag from `OakRye`. Tag accepts up to 64 UTF-8 bytes. Search, Type and Location accept up to 512 UTF-8 bytes each. Each line break counts as one byte. Some characters use multiple bytes. If an entry is too long, contains only whitespace or has an invisible null or incomplete character, the applied scope and results stay unchanged. Focus moves to the invalid field, with a linked warning just below it. Tab to the link and activate it to return to the field. For invalid characters, clear and retype the affected value rather than pasting it again. The error stays until the entry is valid or you leave the field empty. Choose **Apply filters** again to update the results, or **Clear filters** to discard the draft.

**Applied filters**, above the form, lists the selections used for the current results, including a non-default sort order or archive setting. Editing the form does not change that list until you apply the edits and the page reloads. If the filters haven’t changed, the list stays the same as you page through the matches.

**Clear filters** removes the summary and returns to the first unarchived page in name order, even when nothing matched. If the collection times out or is unavailable, choose **Try the first page**.

Separate native windows each have their own filters, even when they open the same collection. A fresh launch starts with default filters; it does not change saved bottles or another open window’s selection.

In the separate browser service, tabs in the same session share filters. Page links use the current filters, not the ones in effect when the links were created. If you apply, reapply or clear filters in another tab while the page loads, you may see **Collection filters changed**. Choose **Try the first page** and check **Applied filters** and the results. Reload older tabs to see the latest selection. Signing out or restarting clears the filters. If you sign out while the page loads, you’ll need to sign in again instead.

The collection list omits individual prices and notes. Use **More actions** → **Edit purchase** or **Tasting history** on the selected card.

While the request is pending, **Apply filters** moves focus to **Applying filters…** and **Clear filters** moves it to **Clearing filters…**. You can still tab to other collection actions. If the request fails, the form keeps what you typed. Focus moves to the error only if you’re still on the progress message in the active tab. If Caskhead can’t confirm the change, choose **Reload collection** in the desktop app or reload the browser tab. This discards unapplied edits without applying or clearing filters again. Check **Applied filters** and the results before trying again. If the app reports **Desktop disconnected**, close and reopen it instead.

If an **Apply filters** or **Clear filters** request succeeds after you open an editor or the **Bottle photo** dialog, it won’t reload the page and discard your work. When you return from an editor, the collection uses the updated filters. If you see a notice by **Results** after closing the photo dialog, choose **Reload the collection** there to see the updated results.

### Find an exact Bottle ID

1. In redesigned **Collection**, choose **Clear** if other filters could hide the purchase. Open **Filters & sort** and paste the full **Bottle ID** from the detail view or the save review: 32 lowercase hexadecimal characters (`0`–`9`, `a`–`f`), including leading zeros. Do not use a Release ID, suffix, spaces or hyphens.
2. Select **Include archived** if needed and choose **Apply**. Check the **Applied** line and open the result to compare the full ID. The filter stays in the private session, not the page URL. CSV downloads, where available, use the applied scope.

**Original collection:** Use **Advanced filters** → **Bottle ID**, **Include archived bottles** if needed, and **Apply filters**. Check **Applied filters** and the full ID on the card. **Clear filters** removes the ID along with the other selections.

For an unconfirmed save, this check does not replay the write. No match does not prove the save failed; it may still finish.

## Tags and custom fields

1. In redesigned **Collection**, open an active bottle by name and choose **This purchase** → **Tags & fields**. Check the full Bottle ID.
2. Choose **Add tag** or **Add field**, and enter each value. Use **text** for identifiers like `001`, **integer** for a signed whole number, and **flag** for `true` or `false`. Remove unwanted rows; field names must be unique. Keep at most 32 tags and 32 fields.
3. Choose **Review** → **Confirm save**, then compare the current values before returning. Removing all rows clears current tags and fields; historical values are retained. A changed tag can move the bottle out of your results. If the save is uncertain, keep the Bottle ID, use **Check again**, and don't resubmit.

**Original tags and fields editor:**

1. Choose **Edit tags and fields** on an active bottle. Check its size and location. Only that purchase will change.
2. Choose **Add tag** or **Add field** for each new row. Match the number in each label to the row and its **Remove** button. Removing a row leaves the other numbers unchanged while you edit. These numbers are not part of the saved data. Keep up to 32 tags and 32 fields. Tags and field names can each use 64 UTF-8 bytes. Spaces at the ends are trimmed. `Gift` and `gift` become one tag, `gift`. Field names are case-sensitive and must be unique.
3. Choose **text** for values like `001` (up to 1024 UTF-8 bytes), **integer** for a signed whole number without leading zeros, or **flag** for `true` or `false`. Remove unwanted rows rather than leaving them blank. Adding a row focuses its first field. Removing one focuses the next row in that list, or the corresponding **Add** button if there is no next row.
4. Choose **Review changes**. If an entry is invalid, its field gets focus and the warning appears directly below it. Use the warning link to return to the field. For a null or incomplete character, clear and retype the affected tag, field name or text value. Correct the entry or remove the row, then review again. Compare the current and proposed sets, then **Edit**, **Save changes** or **Return to collection** without saving. Saving with no rows clears both lists. If a tag filter hides the bottle, clear filters. If the result is uncertain, reopen the editor to check the saved values before making another change. In the native app, follow the [Bottle ID recovery steps](#if-a-native-bottle-edit-save-is-not-confirmed).

After a JSON import, editing just a tag preserves the stored types, values and line endings of untouched fields. The browser displays CR, CRLF and LF as line breaks. If you change the displayed text of a field, the editor saves its line breaks as LF.

A duplicate starts without tags or fields. Archiving and restoring keeps them. Clearing a set hides it from current searches but does not erase it from private history. Read the set for a specific bottle revision with `bottle_metadata`. Only current tags, not custom fields, are included in CSV.

## Exporting a collection

To keep IDs, links, custom fields and history, use the [local JSON export](CLI_REFERENCE.md#export-the-collection-as-json). It includes archived purchases and **reveals blind flight assignments**, regardless of current filters. Keep the unencrypted file private. Photos are excluded. To move the collection, [initialize an empty destination and import the JSON file](CLI_REFERENCE.md#import-a-json-collection). This does not merge records or replace a collection.

For recovery, [make a private ZIP backup](BACKUP_RESTORE.md#download-a-full-backup-native-desktop) of the whole collection, including photo history, instead of relying on a filtered CSV.

CSV downloads are unavailable in the macOS native preview. Close the app before starting `caskhead serve --owner --data-dir PATH` on the same collection, [sign in](#desktop-sign-in-native-only), and apply your filters again.

1. In redesigned **Collection**, choose **Apply** and check the **Applied** line. **Transfers** → **Review collection scope** gets you to the same Collection page. Select **Include archived** before applying if needed. Pending filter edits block a CSV download.
2. Open **Export all matches · CSV** and choose **Download CSV**. It includes private purchase details and release notes across all pages, in applied order. No matches gives a header only. The default uses spreadsheet protection. **Never open raw CSV in a spreadsheet:** formulas could run. For machine transfer only, check **Raw text for machine use only** and choose **Download raw CSV**. Consent resets after each attempt; check scope and mode again before retrying.
3. In Linux, finish **Save private export** with a new filename outside the data directory; in a browser, check its download location. Confirm the file exists and keep it private. If the transfer is busy, wait. For a stale scope, reopen **Collection** and check the applied filters; for a time or size limit, narrow and apply the scope before requesting a new download. CSV import has its own limits (64 MiB, 128 KiB per record, 10,000 records) even when a larger record count exports successfully.

**Original collection export:** In the Linux app or the browser service, choose **Apply filters** and check **Applied filters** and the results. Open **Print and export** and choose **Download CSV** to export **all matching bottles**, not just the current page. It uses the current data and applied sort order. Unapplied edits block the download. To include archived bottles, select **Include archived bottles** before applying. No matches means a header only. If the download reports that filters changed or suggests reloading, choose **Reload collection** in the Linux app or reload the browser tab. This reads the current collection without starting another download. Check **Applied filters** and the results before requesting another download. If the app reports **Desktop disconnected**, close and reopen it instead.

The download result reports a count of data records across all matching pages. The count excludes the header; it is not a count of physical lines, because a quoted record can contain line breaks. A result with more than 10,000 records still includes every match, but shows a warning: CSV import accepts at most 10,000 data records. To prepare a smaller file, narrow the filters, choose **Apply filters**, check **Applied filters**, then start a new download. The count alone does not prove the file can be imported: import also limits the file to 64 MiB and each encoded record to 128 KiB, and checks fields and conflicts. See [format and limits](../architecture/DATA_PORTABILITY.md#read-only-preview) and [Desktop CSV import](#desktop-csv-import).

If the download reports a busy transfer, wait for the other CSV preview, import, download or backup to finish. Check the applied filters and request the download again. It defaults to spreadsheet-safe CSV, even after a blocked raw request.

In the Linux app, **CSV prepared** or **Raw CSV prepared** does not confirm a save. For either CSV mode or a [full ZIP backup](BACKUP_RESTORE.md#download-a-full-backup-native-desktop), choose a new filename in a private local folder outside the data directory when **Save private export** opens. The completed new file is owner-only (`0600`). If that protection cannot be established, keep your prior files and choose a different private location. Existing copies are unchanged; review their access separately. Canceling or seeing no dialog means no new copy was saved. Check the completed file at the path you chose before relying on it.

The separate browser service manages downloads through your browser instead; the native Linux file protection does not apply. Check the browser’s download location and file access. Keep CSV private: it includes costs, locations and release notes. Signing out does not delete downloads. The [CSV columns](../architecture/DATA_PORTABILITY.md) do not include photos, history or custom fields. CSV is not a backup.

If export timed out, preparation took longer than five seconds. If the file was too large, it exceeded the 64 MiB limit. In either case, narrow the filters, choose **Apply filters**, then review **Applied filters** and the results before downloading again. The new file covers only that subset. A retry defaults to spreadsheet-safe CSV.

For a local file without a browser, [command-line export](CLI_REFERENCE.md#export-bottles-as-csv) can filter by tag and optionally include archived bottles, but also has a 64 MiB limit. It does not use browser filters or offer raw CSV. The [local CSV preview](CLI_REFERENCE.md#preview-a-csv-import) checks raw Caskhead CSV against the current collection without importing anything.

The normal `caskhead.csv` download is spreadsheet-safe: it prefixes formula-like text with an apostrophe, so it does not preserve that text exactly. **Never open raw CSV in a spreadsheet:** formulas could run. Only for a machine transfer requiring exact text, first settle and apply the filters, check **Applied filters** and the results, then select **Raw text for machine import only** and choose **Download raw CSV** for `caskhead-raw.csv`.

Raw consent is for one download attempt. It resets on any filter edit, any **Apply filters** or **Clear filters** attempt, and any download attempt, including blocked attempts. For the next raw download, settle the filters and select raw again. If the applied filters in this session changed since the page loaded, reload the collection and check the current scope before selecting raw again; do not rely on the older selection. A separate native window’s filter changes do not change this window’s CSV scope. If the response does not match the requested format or mode, Caskhead shows an error and does not offer a file to save. A retry uses spreadsheet-safe mode unless you select raw again.

Choose `CsvMode::SpreadsheetSafe` (the default) for spreadsheets. It prefixes formula-like text with an apostrophe. Import columns as text to preserve leading zeros and long numbers. **Never open `CsvMode::Raw` output in a spreadsheet:** cell contents could run as formulas. Use raw only for machine transfer when exact text is required. If the export fails or is interrupted, discard the incomplete file.

### Preview a raw CSV

Run `caskhead --data-dir PATH import FILE --preview` to check fields and find conflicting bottle or release IDs. The report gives record numbers without echoing collection text. Count the header as record 1 and each multiline entry only once. An existing bottle ID is reported even when that bottle is archived. See the [format and limits](../architecture/DATA_PORTABILITY.md#read-only-preview). Preview saves nothing.

When ready, [confirm in the CLI](CLI_REFERENCE.md#confirm-a-csv-import) with `caskhead --data-dir PATH import FILE --yes --duplicates reject`. Choose `skip` instead to leave existing bottles alone while importing valid new ones. Confirmation checks the file and collection again before saving. Keep the raw CSV private and never open it in a spreadsheet.

### Desktop CSV import

The macOS desktop preview cannot pick files. **Transfers** does not offer **Preview CSV** there, and the import page shows an unavailable message if reached directly. To import, close the app first, then [sign in to the separate browser service](#desktop-sign-in-native-only) with the same data directory or [use the local CLI](CLI_REFERENCE.md#confirm-a-csv-import).

Make a [full backup](BACKUP_RESTORE.md#download-a-full-backup-native-desktop) first. CSV does not restore photos, custom fields, archive state or history. Use only raw Caskhead CSV. The spreadsheet-safe download can introduce extra apostrophes in imported text.

If **Preview** or **Confirm import** reports a busy transfer, this attempt did not import anything. Wait for the other CSV transfer or backup to finish, then choose **Preview** again and review the duplicate policy before confirming. A busy message cannot tell you whether an earlier import succeeded. If you lost an earlier confirmation, check the collection as described below before deciding whether to import.

In the Linux app or the separate browser service, choose **Transfers** → **Preview CSV** to open the shared **Import CSV** form. From the original collection, choose **Cellar menu** → **Import CSV**. At the top of the import page, **Collection** returns to your bottles and **Desktop settings** (**Owner session** in the browser service) opens settings. If you’re using the keyboard, activate the first link, **Skip to import**, to bypass those links; then Tab to **CSV file**.

Select the file and choose **Preview**. Review the counts and record issues. Fix invalid rows, repeated bottle IDs within the file and conflicting release details before trying again. For IDs already in the collection, choose whether to reject the whole import or skip those records. Neither option overwrites existing purchases. The choice applies to the collection at confirmation time, including archived bottles.

When a file is selected or previewed, following a collection or settings link asks before leaving. **Keep editing** keeps the selection and any completed preview. **Discard draft** clears the selection and preview without changing the CSV file or importing anything.

Choose **Confirm import** and check the inserted and skipped counts. Confirmation sends the same file again; preview again if the file changes, five minutes pass or you preview another file in a different tab.

In the Linux app, if you follow a collection or settings link while an import is pending or unconfirmed, choose **Stay here** or press Escape to stay on the import page. **Leave page** follows the link without canceling a request already sent.

If confirmation times out or its reply is lost, **do not blindly retry**. The request may still finish after the first check. In the Linux app, **Earlier import not confirmed** stays visible on that import page even if you change the selected file, run another preview, or get a result for a later import. Neither another preview nor a later result establishes what happened to the earlier request. If the desktop disconnected, reopen Caskhead with the same collection before checking. Keep the original file unchanged and private.

1. Return to the collection. Choose **Clear**, then **Filters & sort** → **Include archived** → **Apply** (original collection: **Clear filters**, **Include archived bottles**, **Apply filters**). Check all pages and compare full bottle IDs and available details with the file. Ignore the hyphens in CSV IDs when comparing them with the app. Clearing filters alone hides archived bottles again.
2. Reopen the import form and **Preview** the same file with unchanged bytes. This is read-only and saves nothing. Use the record numbers to find existing IDs and other issues in your file. Preview reflects the collection at the time it runs, not the final outcome of a request that may still be running.
3. Even if all bottle IDs are reported as existing, that is not proof the import succeeded: some or all may have existed beforehand. Existing IDs also do not prove that their field data match the file. Compare saved details independently; preview does not verify existing purchase fields. If the outcome or the data remain uncertain, do not confirm another import until you have resolved the discrepancy.

The desktop request has a five-second deadline; the CSV limits remain 64 MiB per file, 128 KiB per encoded record and 10,000 data records. For a large file, the [local CLI](CLI_REFERENCE.md#preview-a-csv-import) offers another read-only preview. Only after resolving an uncertain outcome should you consider a [CLI confirmation](CLI_REFERENCE.md#confirm-a-csv-import) with an explicit duplicate policy. Skip leaves existing purchases untouched; it does not verify or repair their fields.

## Print a catalog

1. In redesigned **Collection**, choose **Apply** and check the **Applied** line and results. Select **Include archived** first if you want archived purchases included. In the original collection, use **Include archived bottles**, **Apply filters** and **Applied filters** instead.
2. Choose **Print all matches** (**Preview all matches** in the macOS native preview). In the original collection, use **Print and export** → **Print catalog**. Both open the shared print page using the applied filters and sort order, not edits you haven’t applied. It lists one entry per matching bottle across all pages, so a release can appear more than once. If filters changed in another tab, return to the collection and check them before opening the print view again. If more than 10,000 bottles match, narrow the filters; Caskhead does not print a partial catalog.
3. In the Linux desktop window, wait for the catalog to load, then press **Ctrl+P**. Check the destination before printing or choosing PDF output if your system offers it. Cancel to return without printing. If you see **Catalog not printed**, check the destination before trying again. In the [separate browser service](#desktop-sign-in-native-only), use your browser’s **Print** command instead. The macOS native preview can display the catalog but cannot print it; close the app before switching to the browser service.

The black-and-white print layout lists release name, brand, type, and alcohol by volume. It omits the Caskhead wordmark, navigation, instructions, costs, notes, locations, and filter text. Review the preview if available. In the browser service, turn off browser headers and footers if you don’t want the local URL or date on paper or in a PDF. The app cannot remove private details typed into a label field. Signing out does not erase copies you printed or saved.

## Bottle photos

A missing preview does not prove a photo is missing. In redesigned **Collection**, open the bottle by name and choose **This purchase** → **Bottle photo** to check the saved image. Archived purchases and the macOS native preview are view-only. To add a photo on macOS, close the native app and [sign in to the separate browser service](#desktop-sign-in-native-only) with the same data directory.

1. Verify the Bottle ID. For an active bottle with file selection, choose a still, non-interlaced PNG under **Replacement PNG**. The dialog shows the existing photo, not your proposed replacement. Keep your original file.
2. Choose **Review**, check the filename and bottle, then choose **Confirm save**. Compare the current saved image before choosing **Return to collection**. The app re-encodes the image without metadata and retains older versions in full ZIPs.
3. If the result is uncertain, do not resend. Use **Check again** or reopen **Bottle photo** for the exact Bottle ID to compare the saved image. A failed read or late save can leave the outcome uncertain.

**Original photo dialog:**

1. In the original collection, open **More actions** on the purchase you want and choose **Bottle photo**. Check the name, capacity, location and full Bottle ID in the dialog. Open **Release ID** if you need to check the shared catalog entry. The dialog shows the current saved image or **No photo saved**. Archived bottles are read-only.
2. Choose a still, non-interlaced PNG. Selecting a file does not upload it. Check the filename and the bottle, then choose **Save photo** or **Replace photo**. The image shown before saving is the existing photo, not a preview of your file.
3. After **Photo saved**, check the image. Choose **Reload collection** when offered in the app before making another edit, or close the dialog and reload the browser tab. Choose **Close** if you just want to return to the bottle.

Saving focuses **Saving…**. If you move focus to **Close** while the upload or photo check is pending, the result leaves focus there. If the file is rejected while you are still on the status in the active tab or window, focus returns to the picker. If the reply arrives while the tab or window is inactive, the dialog still updates but does not move focus or scroll to the result. Use the linked correction if the file was rejected.

- If the photo service is **busy while checking**, wait for the other transfer to finish, then close and reopen **Bottle photo** to check again. A failed check does not mean the photo is missing. After a confirmed save, do not resend the photo because the follow-up check is busy.
- If the upload reports **busy** (429), that attempt did **not** save the photo. The dialog keeps your selection and shows the previously loaded image, if any. Wait for the other transfer to finish, check the bottle and filename, then choose **Save photo** or **Replace photo** again. Nothing retries automatically.
- For a size rejection (HTTP 413), resize the image locally and save a smaller PNG. The processed PNG can exceed 10 MiB even when the original fits.
- For an invalid image (HTTP 422), re-export it locally as a still, non-interlaced PNG. Resizing alone may not fix the format.
- In both cases, **Not saved** means the attempt did not replace your photo. Any image still visible is the previously saved photo, not the rejected file. Select the corrected file, check the bottle and filename, then choose **Save photo** or **Replace photo**. Nothing retries automatically.
- If the dialog reports **Desktop disconnected** or **Session expired**, it clears the selected file and any preview and does not retry. Follow the [recovery steps for your mode](#if-the-desktop-disconnects) and check the bottle before uploading again. If the message starts with **Photo saved**, the save succeeded but the session ended before the photo could be checked.

With a file selected but not saved, **Close** or Escape asks before discarding the selection. Choose **Keep open** or press Escape to return to the dialog with the file still selected. **Discard selection** closes the dialog without uploading or changing your original file.

If a save is still pending or its result is unknown, **Close** or Escape offers **Close anyway** instead. Closing stops the dialog from checking the photo, but does not undo a save already sent. If the result arrives while the warning is open, the warning closes without closing **Bottle photo**. After a confirmed save, the follow-up photo check does not require a warning to close.

If the save was not confirmed, **do not resend**. If the desktop window closed or disconnected, reopen Caskhead first. Find the same Bottle ID and open **Bottle photo** to check what is saved; a request may still finish after a check. If the bottle changed, choose **Reload collection** in the app or reload the browser tab, then review the purchase again. Reloading does not resend the photo.

[PhotoProcessor](../../src/media.rs) accepts still, non-interlaced PNG files up to 10 MiB, 20 million pixels and 131,072 pixels wide. It returns a new PNG without embedded metadata. The result must also fit in 10 MiB. Keep your original: colors can change when profiles and 16-bit precision are removed. This step alone does not save a photo.

Pass the prepared result and current bottle revision to [`set_bottle_photo`](../../src/application/bottles.rs). Use `bottle_photo` to read the photo for a specific revision. Replacing a photo keeps the previous version on disk. Archiving preserves it; a duplicate starts without it. These operations are private. The [native owner API](../architecture/API_CONTRACTS.md) can attach a PNG to one active bottle and check its current photo. The dialog uses `GET /owner/photo` to check the saved image and bottle revision.

Keep the entire data directory private, including `photos/`. A missing or changed photo causes a read error rather than showing another version. Preserve the directory and check your protected copy before trying to recover it. [Upgrade snapshots](BACKUP_RESTORE.md) contain the database only.

## Archive and restore bottles

1. In redesigned **Collection**, open the purchase by name and choose **This purchase** → **Archive bottle**. Choose **Review**, check the full Bottle ID, then **Archive bottle** to confirm. It hides the purchase from the default results without deleting its history or changing the release.
2. To find it again, use **Filters & sort** → **Include archived** → **Apply**. Clear conflicting filters first if needed. Open the same purchase and choose **Restore bottle** → **Review** → **Restore bottle**. This does not change its contents or restore a retired release.
3. Check the current record after either change. If the outcome is uncertain, use **Check again** or find that same ID with archived purchases included before trying another change.

**Original archive and restore forms:**

1. Choose **Archive bottle** on the purchase you want to hide. Check its volume, location and full Bottle ID before confirming. Open **Release ID** if you need to check the shared catalog entry. Choose **Return to the collection** to cancel or **Confirm archive** to hide the bottle from the default view. This keeps the bottle’s history and does not affect its release or other purchases.
2. To find it again, select **Include archived bottles** and choose **Apply filters**. If other filters hide it, clear them first, then include archived bottles again.
3. Choose **Restore bottle**, check the full Bottle ID again and choose **Confirm restore**. You can now edit the bottle again. A finished bottle stays **Finished** with 0 mL remaining.

**Include archived bottles** also affects which purchases appear in a filtered CSV. The CSV has no archive column, so you cannot tell from a row whether a finished bottle was archived. Use a [full ZIP backup](BACKUP_RESTORE.md#download-a-full-backup-native-desktop) to keep that distinction, the purchase history and photos. The ZIP includes the whole collection regardless of the applied filters.

For archive, restore, [purchase details](#purchase-details) and [contents](#bottle-contents), confirmation moves focus to **Saving…**. You can Tab to the return link while waiting; the result won’t move focus back. Returning does not cancel a request already sent.

If the native app reports **Archive rejected** or **Restore rejected**, that confirmation did not save. **Save not confirmed** means it may have saved. The native review keeps the earlier purchase details, including its Bottle ID, for comparison and does not retry. Open a fresh Caskhead window on the same collection, [filter by the exact Bottle ID](#find-an-exact-bottle-id) with archived bottles included, and check the archive status before making another change.

If Caskhead instead says the bottle changed or is unavailable, or if you are checking an unconfirmed save in the browser service, return to the collection and include archived bottles to check the current state.

## Purchase details

1. In redesigned **Collection**, open the active bottle by name. Its details show the date and cost when available. Choose **This purchase** → **Edit purchase**, then verify the Bottle ID and location before editing.
2. Enter the actual **Purchase date · YYYY-MM-DD**, **Currency · ISO code**, price and location, or leave unknown values blank. USD uses dollars and cents; other currencies use whole minor units. Clear the amount before changing currencies. Zero with a valid currency records a free bottle; a blank price clears the saved price.
3. Choose **Review** → **Confirm save**. Check the current record before returning; a date or location change may move it out of your results. If the outcome is uncertain, use **Check again** or reopen the exact purchase and compare its saved values without editing again.

**Original purchase editor:**

1. Choose **Edit purchase** on an active bottle. Check the name, size and location to distinguish purchases. Only this editor loads the saved price. If the bottle changed, return to the collection and select it again.
2. Enter a real date as `YYYY-MM-DD`, the price with its currency, and a location (up to 512 UTF-8 bytes). USD amounts open in dollars and cents. For USD 12.50, enter `12.50` and select USD. Use a decimal point and at most two digits after it; no dollar sign, commas or leading zeros. For other currencies, enter whole minor units (for JPY 500, enter `500` and select JPY). Clear the amount before switching currencies. Use `0` with a currency for a free bottle. For unknown price, clear the amount and choose **Unknown**. Clearing the date or location removes that value. If a pasted location looks empty but triggers a warning, select all the text in that field and delete it. Spaces and line breaks alone are not a location.
3. Choose **Review changes**. If a field is invalid, it gets focus and a warning appears directly below it. For a price warning, check both amount and currency: the link points to the field that still needs attention. Correct it and review again. Compare the current and proposed details. Choose **Edit** to revise, **Return to collection** to cancel or **Save changes** to confirm once.
4. A new location or date can move the bottle out of the current filter or page. If the save was interrupted, check the same bottle before making another change. In the native app, follow the [Bottle ID recovery steps](#if-a-native-bottle-edit-save-is-not-confirmed); in the browser service, clear filters and reopen **Edit purchase**. Earlier prices and locations remain in the bottle’s private history.

## Bottle contents

1. In redesigned **Collection**, open the active purchase by name and choose **This purchase** → **Correct contents**. Check the Bottle ID. Enter **Capacity · mL** and **Remaining · mL** in whole mL. Choose `sealed` for a full bottle, `opened` for a bottle with liquid left, or `finished` for an empty one.
2. To estimate the remainder, move **Estimate fill · adjust to set mL**. It sets both the amount and status (`opened` above zero, `finished` at zero). Review both values, changing them if needed. This corrects the record, not a pour.
3. Choose **Review** → **Confirm save** and check the current contents. If the result is uncertain, keep the full Bottle ID and choose **Check again** before another change.

**Original contents editor** (its estimate does not change the status):

1. Choose **Edit contents** on an active bottle. Check the name, capacity and location to distinguish purchases of the same release.
2. Set the capacity and status. Type the exact remaining whole mL or move **Fill level (estimate)** with the pointer or arrow keys. At 750 mL, 50% gives 375 mL and 25% rounds to 188 mL. Moving the slider changes the amount, not the status. Review and the collection show both values; the exact mL is stored. **Sealed** means full. **Opened** can be full but must have at least 1 mL left. **Finished** means 0 mL. This corrects the record; it does not log a pour.
3. Choose **Review changes**. A warning appears beside the invalid capacity or remaining amount; use its link to return to that field. The warning stays linked until the field is valid. A remaining-volume warning also updates when capacity or status changes. Correcting a field does not open the review. Choose **Review changes** again, compare the current and proposed contents, then choose **Edit** to revise, **Return to collection** to cancel or **Save changes** to confirm.
4. If the native app reports **Proposed contents (not saved)** after you confirm, your correction was not saved. The proposed amounts stay visible, but you cannot save them from that review. Open another Caskhead window on the same collection to check the current contents for the same **Bottle ID**, without losing your proposal. Clear filters or include archived bottles if needed. In the stale review, **Return to collection** → **Stay here** keeps the proposal visible. **Discard draft** leaves without saving.

For **Save not confirmed** in the native app, follow the [Bottle ID recovery steps](#if-a-native-bottle-edit-save-is-not-confirmed). For other failures or in the browser service, follow the status message to check the current bottle before editing again. Clear filters if the bottle no longer matches. Do not resend an uncertain save.

The operations below describe the library, not CLI commands. Startup upgrades older supported databases to [schema 12](../architecture/decisions/0002-sqlite-upgrades.md#schema-12-private-collectible-sets) and keeps a [rollback snapshot](BACKUP_RESTORE.md) of the previous database. Bottle history retains previous prices and locations, including after archiving. Keep the data directory private.

For a new release, use [`create_release_with_bottle`](../../src/application/bottles.rs) to save the catalog details and first bottle together. Assign a fresh release ID and bottle ID once per draft. If you lose the response, check those IDs before retrying. Reusing either ID cannot overwrite an entry. For another bottle of a release selected from a collection page, pass the displayed item's release ID and `release_revision` to `create_bottle_at_revision` with a new bottle ID. If the release changed, reload and check the selection again.

Duplicate a bottle to reuse its release and size. The new bottle starts sealed and full, with a separate price, purchase date, location and history. Archiving a release prevents new purchases against it but does not hide or change bottles already owned. Restore an archived bottle before editing it. If an edit conflicts, reload and check the current values before reapplying it.

The library tracks volume in whole milliliters. Opening a sealed 750 mL bottle leaves 750 mL. Pouring 30 mL leaves 720 mL. Pouring the last 720 mL marks the bottle finished. A zero or oversized pour is rejected without changing the bottle. To fix a recording mistake, correct the status and remaining amount together.

## Infinity bottles in the library

Use [`application::infinity`](../../src/application/infinity.rs) to create a named container with a fresh ID and capacity in whole mL. To transfer from an opened, unarchived bottle, supply the reviewed revisions of the container, source bottle and its release. The release must have a known ABV. The transfer debits the source and saves its historical label and strength in one transaction. A withdrawal only reduces the blend; it does not credit a source bottle. On conflict or an uncertain save, reload and check both amounts before retrying.

`load` replays the exact remaining volume, strength and composition from saved entries. Later catalog edits do not change the blend, and an empty blend has no strength rather than 0%. [Full ZIP backups](BACKUP_RESTORE.md) include the private ledger; collection CSV does not. See [Manage infinity bottles](#manage-infinity-bottles) for desktop use. The ledger is not available on the phone or CLI.

## Collectible sets in the library

Use [`application::sets`](../../src/application/sets.rs) from an owner-authorized library caller. Create a named set with a fresh ID and 1–128 slot labels in the desired order. Labels can repeat. Each slot starts empty. Load the set by ID to see the slots and the completion count. To link or replace a bottle, supply the reviewed set revision, the one-based slot, and the physical bottle ID and revision. Pass no bottle to clear the slot. If a change conflicts or the response is lost, reload and check before trying again.

A bottle can fill only one slot in a set. Any unarchived physical bottle counts, even when finished or when its release is retired. Archiving keeps its link visible but reduces completion; restoring it counts the link again. You can replace or clear an archived link without restoring the bottle. Editing a set does not change bottle contents or history. [Full ZIP backups](BACKUP_RESTORE.md) include the private set data; collection CSV does not. See [Manage collectible sets](#manage-collectible-sets) for desktop controls.

## Collection analytics in the library

Owner adapters can call [`application::analytics::analytics_snapshot`](../../src/application/analytics.rs) on an open pool. This reads the whole collection regardless of page filters. It counts finished bottles and bottles on retired releases, but not archived bottles, their tasting notes, wish prices or historical revisions. The five most recent entries use creation time, not purchase date.

Read each currency total in its own minor units. A zero cost or rating is known; missing values are counted separately. Proof samples count bottles, while ratings and flavor counts count tasting notes. One note can contribute to several flavors. See the [ranking and calculation rules](../architecture/DATA_MODEL.md#data-model). The [desktop dashboard](#view-the-collection-dashboard) uses this snapshot. For a private summary without recent entries, use [`caskhead collection stats`](CLI_REFERENCE.md#collection-statistics).

## Convert a wish in the library

Call [`convert_wish`](../../src/application/conversions.rs) with a saved wish ID, a fresh bottle ID, and the actual bottle contents and purchase details. For a catalog wish, pass the exact release ID and revision you reviewed. For a draft name, pass a fresh release ID; the new release uses the original name as entered. The wish keeps its notes, references and target price. An unknown actual price stays unknown.

If a save is interrupted, use `converted_bottle` to check whether the wish has a linked bottle before retrying. Each wish can be converted only once, even if the bottle is later archived. [Full ZIP backups](BACKUP_RESTORE.md) keep the wish and its link to the bottle; collection CSV is not a wishlist backup.

## Tasting notes in the library

Use [`TastingDraft::for_bottle`](../../src/domain/tasting.rs) to validate a dated note for a physical bottle, then [`add_tasting`](../../src/application/tastings.rs) with a fresh tasting ID. You can save multiple notes on the same day for the same bottle. Nose, palate, finish, general notes, flavor tags and a 0–10 rating are optional; leaving the rating blank is not a score of zero.

Read a saved note by ID with `tasting`. Archiving a bottle keeps its notes readable but prevents new notes until you restore it. Saving a note does not log a pour or change the bottle’s tags or history. [Full ZIP backups](BACKUP_RESTORE.md) include tasting notes; collection CSV does not. The desktop [entry form](#add-a-tasting) saves notes. There is no phone workflow or CLI command for tastings yet.

## Wishlist in the library

Use [`add_wish`](../../src/application/wishlist.rs) with a fresh wish ID and a draft targeting an active catalog release or a free-text name. Choose low, normal or high priority. Target price, rarity, date, notes and manual references are optional. An unknown price is not zero, and entering a different currency does not convert the amount.

Use `wish` to read the saved entry by ID, even if its linked release was later retired. Reusing an ID cannot overwrite a wish. Manual references are kept in their original order, including duplicates; Caskhead does not open or fetch them. [Full ZIP backups](BACKUP_RESTORE.md) include saved wishes; collection CSV does not.
