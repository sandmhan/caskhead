# Testing strategy
Unit: domain invariants, GTIN normalization, money/volume, infinity math, filtering, validation. Integration: temporary real SQLite, migrations from prior fixtures, transactions, concurrency, CRUD, CSV/JSON, backup/restore. HTTP: Axum router tests for auth, CSRF, errors, upload limits and HTMX. Contract: decoder/OCR fixtures, CLI exit codes/JSON, export schemas. E2E: Playwright desktop/mobile viewport, add/edit/search/export, pair/scan, import/restore, flight reveal; no external network. Accessibility: axe plus manual keyboard/screen reader. Packaging: Nix build/run, Compose build/start/health/persist/restart; offline runtime with network denied (loopback allowed). Security: malformed input, traversal, archive bomb, Host/Origin, replay, privilege. Performance: seeded 10k records and timed p95; report machine. Use synthetic fixtures and temp directories; no personal data. Target >=80% domain line coverage as signal, not substitute for behavior; critical invariants require boundary tests. Regression test every bug. CI failures block merge; skipped platform checks documented and manually verified before release.

## README-only first run

For a desktop Alpha candidate, give a fresh tester only the [README](../../README.md) and the candidate source archive matching its download layout. Use a clean graphical Linux profile, synthetic data and Nix as the only project tool. No Git checkout, prior build links, developer shell, source inspection, coaching or undocumented commands. Follow only the README and its links. Before integration, test the candidate archive in place of the moving `develop` download; record that substitution and verify the published branch after integration.

1. Obtain and unpack the source, build and launch the private window. Confirm an empty collection without sign-in. Launch the separate demo, check 14 bottles, find both Starlit Rye purchases, expand and copy their distinct full IDs, then confirm the private collection is still empty.
2. In the private window add a fictional bottle, find it, change its contents, and log a tasting. Check the saved name, amount and note after closing and reopening the same collection.
3. Back up, verify the ZIP and restore to a **new** directory. Open the recovered collection, check the same values and edit the copy. Reopen the original and verify it is unchanged.

Record revision, OS, Nix version, profile/cache conditions, links followed, commands, observed values, failures and skipped checks. Fix missing instructions and repeat affected steps from a clean profile. A link check, CLI-only test or demonstration by someone using source knowledge is not first-time-user acceptance. This test does not qualify native installers or other platforms.

## Portable OCI acceptance

This is the N02 portable distribution gate, not the Nix desktop Alpha drill above. Before dispatch, name the candidate and intended OS, architecture, engine, and browser. Use a clean regular-user profile, a trusted local engine and synthetic data only. Start with the recipient's rootless Podman Machine on macOS; record the host and VM separately. Qualify Docker Compose and rootless Podman with `linux/arm64` and `linux/amd64` on their intended hosts, including applicable Docker Desktop checks. A runner, emulation or alternate host result does not qualify the recipient Mac.

1. **Start from README alone.** Give the tester only the candidate README and access to the approved versioned prebuilt OCI artifacts it documents. Follow the README and its links, without source compilation, Nix, Rust, undocumented commands or coaching. Check the image version, digest and platform and confirm the selected engine starts the exact image. Verify actual loopback-only publication, unauthenticated denial, private one-time sign-in and access to the empty collection. Do not bypass the rootless, private data or local network checks to get it to start.
2. **Operate and recover.** In the browser add, find and edit a bottle, upload and reopen a synthetic photo, and save and read a tasting. Stop and recreate with the prebuilt image and verify the same records without re-pulling or rebuilding. Download and verify a full backup; upgrade on a separate copy with the next versioned image and verify records, photo and tasting again. Restore the ZIP to an isolated directory, open it and edit the restored copy; verify the original is unchanged. Keep the old image and untouched original until the upgrade is verified. Follow the [container guide](../user/CONTAINERS.md) for safety and data handling; its source-build preview is not the acceptance path.
3. **Record and review.** Record Pass, Fail or Not run for each step and engine/host/architecture. Include version, revision and digest, host OS and architecture, engine and Compose or Machine versions/configuration, browser version, observed outcomes, failures, pending checks and CI/review links. Never retain sign-in files, secrets or private data as evidence. Independent review and green CI are required; health checks and simulated launchers are partial evidence at most. Keep the [dashboard](../ACCEPTANCE.md#portable-oci-qualification) pending until the target workflows are demonstrated. Publication still requires the [release process](RELEASE_PROCESS.md) and owner approval.

## N01 private offline desktop qualification

Run `cargo test --locked --test owner offline_` for the loopback companion checks: local script and stylesheet delivery, two confirmed purchases, photo upload and readback, filtered CSV and duplicate skip, and the filtered print and whole-collection dashboard views before and after reopening the store. See [coverage and limits](../TRACEABILITY.md#owner-http-workflow-companion). The suite does not deny external networking, run browser JavaScript or observe browser requests; run the browser drill below separately.

### Linux private window regression

Use an isolated graphical session, loopback only, a fresh private home and synthetic data. Build `nix build .#desktop` before disconnecting. Launch `result/bin/caskhead-desktop` as a normal user, not `serve --owner`. Do not disable the WebKit sandbox or enable a remote inspector. Run once without host GTK schemas in `XDG_DATA_DIRS` or `GSETTINGS_SCHEMA_DIR` to exercise the package's own file chooser dependencies.

1. Check that the first window shows **Collection** without a login or a launch file. From an unrelated client, request `/owner/collection` and `/owner/form.js` on the loopback port: expect 401, no session cookie and no private data. Do not copy credentials. Try a second client again after a fresh launch.
2. Enter a synthetic release name, request window close and press Enter. **Keep open** should retain the draft. Review and confirm one bottle. Disconnect through **Desktop settings**, close and relaunch. Verify exactly one saved bottle. Test idle/resume on each target desktop; a draft must not disappear because the service deadline elapsed.
3. Choose **Print and export** → **Download CSV**. Cancel **Save private export** and check that no file appeared. Repeat and save to a new file in a private directory outside the data directory. Repeat the cancel and save checks for **Download raw CSV** (select raw mode again for the second attempt) and for **Download full backup** from **Desktop settings** (confirm each attempt). In each case the page status should say the file was prepared, not saved or sent to browser downloads; the viewer must stay open. Inspect both CSVs as text, never in a spreadsheet for raw CSV. Check the completed ZIP with [restore preview](../user/BACKUP_RESTORE.md#verify-a-backup), and confirm the private directory contains no launch credentials. In a separate browser-service session, confirm that the page still directs you to browser downloads. Record actual files and outcomes, not a status message alone.
4. In a fresh launch for each of safe CSV, raw CSV and ZIP, leave **Save private export** open without choosing a destination. Send `SIGTERM` to the synthetic launcher process only, not the viewer or process group. Verify that the dialog disappears without input, the launcher exits successfully (not after forcing the helper to quit), and the private export folder has no new file. Relaunch and verify that the same download can still be saved explicitly as in step 3. Record the exact candidate and WebKitGTK version. This is a graphical procedure, not a test result.

### Separate browser service

The following native Linux drill is a procedure, not a test result. It uses a network namespace and an installed browser with Network developer tools. Qualify each supported platform/package separately on the final candidate; see [installation](../user/INSTALLATION.md). This drill does not qualify Compose, macOS, Windows, physical phones or their browsers. Use a trusted isolated test machine, synthetic data only, and no real collection, personal browser profile or extensions.

1. While online, prepare the exact candidate executable and browser locally. Create a new private temporary directory outside the checkout (`umask 077; WORK=$(mktemp -d)`) with separate `data`, `profile` and `downloads` subdirectories (`mkdir "$WORK/data" "$WORK/profile" "$WORK/downloads"`). Prepare a small, valid still PNG made entirely from synthetic pixels in `downloads/photo.png`, without personal metadata. Set `APP` to the candidate executable's absolute path, then `export WORK APP` so the isolated shell inherits them. Do not use real photos or data. A fresh profile must have no service worker, site data or cache; disable extensions, sync and proxies. Configure downloads to the private downloads directory, without network locations.
   For example, create the PNG locally using Python 3's standard library:

   ```sh
   python3 - <<'PY'
   import os, struct, zlib
   def chunk(kind, data):
       return struct.pack('!I', len(data)) + kind + data + struct.pack('!I', zlib.crc32(kind + data))
   png = b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('!IIBBBBB', 1, 1, 8, 2, 0, 0, 0))
   png += chunk(b'IDAT', zlib.compress(b'\x00\x20\x80\xc0')) + chunk(b'IEND', b'')
   with open(os.path.join(os.environ['WORK'], 'downloads', 'photo.png'), 'wb') as f:
       f.write(png)
   PY
   ```

2. Start an isolated shell with `unshare --user --map-root-user --net sh`; inside it run `ip link set lo up`, then inspect `ip -br link`, `ip route` and `ip -6 route`. Confirm loopback is up and there are no non-loopback interfaces or routes. Launch both the server and a **new browser process** from this shell. Use the browser's documented options to select `$WORK/profile` and prevent handoff to an existing process. Verify the browser and its networking processes share the server's network namespace (on Linux, compare their `/proc/PID/ns/net` links). Do not disable the browser sandbox to get it to launch. If namespace setup, browser display, isolation or request observation cannot be verified, stop and record **Not run**, not a pass. Browser offline mode alone is insufficient. Other platforms need an independently verified equivalent denial with loopback allowed.
3. In that shell run `"$APP" serve --data-dir "$WORK/data" --owner --port 0 &` and save its PID with `SERVER_PID=$!` so the shell is free to launch the browser. Note the assigned port so the restart can use the same origin. Start the isolated browser on a blank page, open developer tools **before navigating to the app**, select Network, enable **Preserve log** and **Disable cache**, and keep developer tools open throughout, including navigation and restart. Open the printed `127.0.0.1` sign-in URL and follow [desktop sign-in](../user/USER_GUIDE.md#desktop-sign-in-native-only); use the one-time code privately, never record it. Show all request types, not just XHR or successful requests. Verify no service worker controls the page and no responses are served from memory, disk cache or a service worker. If the browser cannot expose these facts, use an appropriate request observer or mark the run Not run. Do not save a HAR, network log, screenshots containing secrets, headers, cookies, tokens or request/response bodies.
4. Exercise and check each operation using the [user guide](../user/USER_GUIDE.md). Open **Advanced filters** for location, **More actions** for bottle and release editors or photos, **Print and export** for CSV and print, and **Cellar menu** for **Import CSV**.
   - Sign in and verify that **Collection** opens. Choose **Add bottle** and enter `Synthetic North` at location `Shelf North`, 700 mL, with price `12.50` and currency USD. Verify review shows `$12.50` before saving. Add `Synthetic South` at `Shelf South`, also 700 mL. Verify both appear. On the North bottle, use **Edit shared release** to save `Synthetic private memo` in **Release notes** so the print privacy check has something to exclude.
   - **Apply filters** using `Shelf North` in the **Location** field and verify only `Synthetic North` appears; clear and reapply that filter. **Download CSV** and verify it contains only the North record, including the seeded private values (`1250` in `cost_minor`, `USD` in `currency`). Select raw mode and **Download raw CSV** for machine transfer only; never open raw CSV in a spreadsheet.
   - Open **Bottle photo** on the North bottle and **Save photo** using the synthetic PNG. Wait for **Photo saved**, close the dialog, reload the collection and reopen the photo to verify the image is present.
   - On **Import CSV**, preview the raw file, choose the duplicate **skip** policy and **Confirm import**. Verify zero inserted and one skipped, without creating a duplicate. Return to the collection and check the `Shelf North` filter is still applied.
   - Open **Print catalog** and verify the preview includes only the North release and omits the seeded price, notes and location. Do not print or save a PDF. Open **Cellar menu** → **Dashboard** from the collection and verify its inventory count is two despite the filter, with a USD total of `$12.50` and one unknown purchase cost.
5. Stop the server from the isolated shell (`kill -TERM "$SERVER_PID"; wait "$SERVER_PID"`), then restart the same executable inside that namespace with the same data directory and `--port PORT` using the assigned port from step 3 in place of `PORT`. Sign in again with the fresh owner code. Check both bottles and reopen the North photo. Filters reset on restart; reapply `Shelf North` and verify the result. Keep network observation active across the whole sequence, including the new sign-in and photo read. Check every app navigation, script, stylesheet, image, fetch and other network request, including redirects and failed requests. Each must go to the exact loopback origin and succeed, including expected same-origin redirects. A functional UI with a failed asset request, a cached response, or any attempted external app request is not a pass. Browser-local `blob:` downloads are not HTTP requests; check the HTTP export that supplies their data. Investigate unexpected browser-background requests separately; do not hide or filter out app requests.

Record only the candidate revision, date, OS/architecture, package, browser/version, isolation and cache-observation method, each workflow outcome and a sanitized count/classification of requests and failures; include **Pass**, **Fail** or **Not run** and the reason for any gap. Do not retain credentials, HARs, downloaded CSV or photo artifacts as evidence. Delete the private synthetic profile, downloads and data after the run, following local disposal policy. Link actual sanitized results to [traceability](../TRACEABILITY.md) only after execution; report failures and retest against the final candidate. This desktop drill is not physical Android/iOS capture evidence; use the separate [phone procedure](PHONE_CAPTURE.md), and keep platform and earlier phase gates open until independently qualified.

## F02/N06 collection scale measurement

The [F02 traceability](../TRACEABILITY.md) records deterministic pagination, combined filters, empty results and clearing in collection and owner tests, plus synthetic desktop smoke. Its [10,000-purchase CLI drill](../TRACEABILITY.md#command-line-collection-browsing) checked selected pages and a filtered search, but was not timed. Neither establishes native owner HTTP latency, supported-platform coverage or human accessibility. See the [acceptance dashboard](../ACCEPTANCE.md) for remaining qualification work.

The temporary store contains 10,000 sealed purchases, one per release. Release names sort in the opposite order from bottle IDs; every tenth name has brand Cedar (1,000 matches). To run the fixture, exact pagination and filter regressions, and one untimed list/search pair, leave `CASKHEAD_MEASURE_COLLECTION` unset and run:

```sh
cargo test --locked --test owner scale_
```

For the timing run, use documented reference hardware without other benchmark or build workloads. From the repository root, run only the timing test with measurements enabled:

```sh
CASKHEAD_MEASURE_COLLECTION=1 cargo test --locked --release --test owner scale_timing::list_and_search_ten_thousand_purchases -- --exact --nocapture --test-threads=1
```

Confirm one test ran and the output includes both `list n=100` and `search n=100`. The test checks the applied search and 25 ordered names after each request sequence.

The native owner HTTP test measures two operations over authenticated loopback: an unfiltered first-page `GET /owner/collection`, and a `Cedar` search from `POST /owner/filters` through the complete first-page GET response. Both include connection setup and response checks by the HTTP helper, not browser rendering. Seeding, login, clearing filters and checking page contents are outside the timers. After five warmup pairs, the test measures 100 pairs and reports nearest-rank p95 (95th sorted duration for each operation). Both p95s must be strictly below 500 ms. Record failures and invalid runs without discarding slow samples.

Record the revision, exact command, date, OS/version, architecture, CPU, memory, storage/filesystem, Rust/Cargo versions, build profile, isolation and relevant machine load, together with fixture details, sample counts, each p95 and pass/fail. Retain output without credentials or personal data and link the result to the tested revision in traceability. Repeat on the final candidate where applicable. A debug-build observation or a single environment does not establish broader platform qualification. Barcode decode's separate five-second N06 bound, human accessibility, remaining end-to-end and platform checks, and earlier phase gates remain outstanding until separately evidenced.

## F14 desktop CSV latency and recovery drill

This is a procedure, not a measured result or a performance guarantee. It exercises the native owner import on a private, synthetic, fresh collection; it does not change the five-second handler deadline. See the [format and limits](../architecture/DATA_PORTABILITY.md#read-only-preview), [desktop recovery guidance](../user/USER_GUIDE.md#desktop-csv-import), and [existing drill trace](../TRACEABILITY.md#desktop-csv-import).

1. On a trusted isolated machine, use the candidate executable and a fresh browser profile. Set `umask 077`, create a private temporary `WORK` outside the checkout, and create an empty `"$WORK/data"` directory. Never use a real collection. Generate the deterministic raw fixture below as `"$WORK/drill.csv"`; it is unencrypted and must not be opened in a spreadsheet. The 4,096 purchase UUIDs and 4,096 release UUIDs are distinct, with one release per purchase. Every note is a valid one-line formula-leading string. The 64 MiB total includes the header and CRLF separators. The first records are each one byte shorter to allow for the header.

   ```sh
   export WORK
   python3 - <<'PY'
   import os, uuid
   from pathlib import Path

   n, target = 4096, 64 * 1024 * 1024
   header = b'bottle_id,release_id,brand,name,type,distillery,country,region,age_years,abv_percent,batch,capacity_ml,remaining_ml,status,purchase_date,cost_minor,currency,location,tags,notes\r\n'
   assert len(header) < n
   path = Path(os.environ['WORK']) / 'drill.csv'
   with path.open('xb') as f:
       f.write(header)
       for i in range(n):
           bottle, release = uuid.UUID(int=i+1), uuid.UUID(int=n+i+1)
           row = f'{bottle},{release},,Synthetic Rye,,,,,,,,750,750,sealed,,,,,[],='.encode()
           size = target // n - (i < len(header))
           f.write(row + b'x' * (size - len(row) - 2) + b'\r\n')
   assert path.stat().st_size == target
   PY
   ```

2. Start the candidate with `serve --data-dir "$WORK/data" --owner --port 0` and sign in privately using the [desktop instructions](../user/USER_GUIDE.md#desktop-sign-in-native-only). Use the owner collection's **Import CSV** control and the fixture, not CLI confirmation. With browser developer tools Network timing enabled, measure each complete preview and confirmation response separately, from request start through response completion; record status and duration, not cookies, tokens, bodies or private headers. Preview must report 4,096 data records and no issues before continuing. Verify both tables are empty with the read-only snapshot described below. Choose duplicate policy **reject**, explicitly confirm once, and record the result. A successful response should report 4,096 inserted and zero skipped. Use no automatic retry. If preview fails or times out, record it and stop rather than claim a confirmation measurement.
3. After confirmation, independently inspect actual persistence using fresh reads, not the confirmation response or IDs alone. Clear filters, include archived bottles and inspect all pages as described in the recovery guide. For a complete comparison of this large synthetic fixture, open a fresh read-only SQLite connection to `"$WORK/data/caskhead.sqlite3"` without immutable mode so it sees any live WAL. In one read transaction inspect all `bottle` and `release` rows, joining `bottle.release_id` to `release.id`; compare UUID BLOBs to fixture UUID bytes, represented fields (empty optional cells map to NULL) and complete release note bytes. Also check both tables for extra or orphan rows and record missing, extra or mismatched rows. Close the connection after each snapshot. A fresh snapshot is only a point-in-time observation: a timed-out request may still finish later. Do not stop the server or discard the store while the outcome remains unresolved; repeat fresh reads as needed, reporting uncertainty rather than assuming quiescence or rollback.
4. Explicitly re-preview the unchanged file in the desktop UI after the fresh read; measure and record that response separately. Compare its record issues with the fresh snapshot: if all purchases persisted, there should be one existing-bottle issue per logical record, numbered 2–4,097 in order. Perform another fresh read and compare it with the pre-preview snapshot. Without a concurrent commit the snapshots should match; if a confirmation may still be in flight, record any changes without attributing them to preview. Re-preview is read-only and does not prove stored fields match or that an in-flight confirmation cannot still complete. An HTTP 408 or lost response is ambiguous, not proof of rollback; do not blindly retry or confirm again while the outcome is uncertain. The [API contract](../architecture/API_CONTRACTS.md#import-raw-csv) describes grants and status codes.

Record candidate revision, date, OS/architecture, hardware, storage, build profile, isolation, fixture size, statuses, durations, persistence comparisons and any unresolved outcome. Do not retain credentials, request traces, CSV or database artifacts in evidence. Report failed or incomplete runs as such, link sanitized actual results to traceability only after execution, and dispose of the private synthetic data under local policy. One observation is not a performance guarantee or platform qualification.

## Phone qualification

For F05, F06, F07 and N03 physical Android/iOS evidence, use the [phone capture qualification runbook](PHONE_CAPTURE.md). Keep camera, file-selection and simulation results separate; synthetic or emulated tests do not qualify physical capture. Record Pass, Fail or Not run per platform and retain the Phase 02 gate until the required evidence and other security checks are verified.
