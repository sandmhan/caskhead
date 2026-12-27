type Api = Pick<typeof import("./owner"), "read" | "photoLane"> &
    Pick<typeof import("./dialog"), "editorActions"> &
    Pick<typeof import("./journal"), "journal">;
type Page = Awaited<ReturnType<Api["read"]>>;
type Item = Page["items"][number];
export function el<K extends keyof HTMLElementTagNameMap>(
    tag: K,
    content = "",
    className = "",
) {
    const node = document.createElement(tag);
    node.className = className;
    if (content) node.textContent = content;
    return node;
}
export function button(label: string, action: () => void) {
    const b = el("button", label);
    b.type = "button";
    b.onclick = action;
    return b;
}
function link(label: string, href: string) {
    const a = el("a", label);
    a.href = href;
    return a;
}
function live() {
    const p = el("p");
    p.setAttribute("role", "status");
    return p;
}
function reference(item: Item, items: Item[]) {
    let n = 6;
    while (
        n < 32 &&
        items.some(
            (other) =>
                other !== item &&
                other.bottle.slice(-n) === item.bottle.slice(-n),
        )
    )
        n++;
    return (n < 32 ? "…" : "") + item.bottle.slice(-n);
}
function volumeLabel(i: Item) {
    return `${i.remaining_ml} / ${i.capacity_ml} mL`;
}
function stateLabel(i: Item) {
    return `${i.archived ? "Archived · " : ""}${i.status}${i.retired ? " · Retired release" : ""}`;
}
function facts(i: Item) {
    return [
        i.brand ?? "Unknown brand",
        i.kind ?? "Unknown type",
        i.abv_bp === null ? "ABV unknown" : `${i.abv_bp / 100}% ABV`,
    ].join(" · ");
}
function portrait(i: Item) {
    const well = el("div", "", "well"),
        canvas = el("canvas"),
        note = el("span", i.has_photo ? "Loading photo…" : "No photo");
    canvas.width = 0;
    canvas.setAttribute("aria-label", `Bottle photo: ${i.name}`);
    well.append(canvas, note);
    return { well, canvas, note };
}
function identity(i: Item) {
    const box = el("div"),
        idField = el("input"),
        label = el("label", "Bottle ID"),
        feedback = live();
    idField.readOnly = true;
    idField.value = i.bottle;
    label.append(idField);
    const copy = button("Copy Bottle ID", async () => {
        try {
            await navigator.clipboard.writeText(i.bottle);
            feedback.textContent = "Copied Bottle ID.";
        } catch {
            idField.focus();
            idField.select();
            feedback.textContent = "Copy the selected Bottle ID manually.";
        }
    });
    box.append(label, copy, feedback, el("p", "Release ID: " + i.release));
    return box;
}
async function purchase(
    i: Item,
    csrf: string,
    box: HTMLElement,
    expire: () => void,
    request: AbortController,
) {
    if (i.archived) {
        box.textContent = "Archived · purchase details unavailable";
        return;
    }
    const timer = setTimeout(() => request.abort(), 6500);
    try {
        const r = await fetch("/owner/acquisition", {
            signal: request.signal,
            mode: "same-origin",
            cache: "no-store",
            redirect: "error",
            credentials: "same-origin",
            headers: {
                "X-Caskhead-Bottle": i.bottle,
                "X-Caskhead-Csrf": csrf,
                "X-Caskhead-Revision": i.revision,
            },
        });
        if (r.status === 401 || r.status === 403) {
            expire();
            return;
        }
        if (r.status === 409 || r.status === 404) {
            box.textContent =
                "Bottle changed or unavailable. Reload the collection.";
            return;
        }
        if (
            r.status !== 200 ||
            r.headers.get("Content-Type") !== "application/json"
        )
            throw Error();
        const data = await r.json();
        if (
            !data ||
            Object.keys(data).length !== 4 ||
            !["purchase_date", "cost_minor", "currency", "location"].every(
                (k) => typeof data[k] === "string",
            ) ||
            !/^([0-9]{4}-[0-9]{2}-[0-9]{2})?$/.test(data.purchase_date) ||
            !(
                (data.cost_minor === "" && data.currency === "") ||
                (/^(0|[1-9][0-9]{0,18})$/.test(data.cost_minor) &&
                    /^[A-Z]{3}$/.test(data.currency))
            )
        )
            throw Error();
        const price =
            data.cost_minor === ""
                ? "Unknown"
                : data.currency === "USD"
                  ? `$${data.cost_minor.padStart(3, "0").slice(0, -2)}.${data.cost_minor.padStart(3, "0").slice(-2)} USD`
                  : `${data.currency} ${data.cost_minor} minor units`;
        box.textContent = `Purchased: ${data.purchase_date || "Unknown"} · Cost: ${price}`;
    } catch {
        box.textContent = "Purchase details unavailable.";
    } finally {
        clearTimeout(timer);
    }
}
function csvName(raw: boolean) {
    return raw ? "caskhead-raw.csv" : "caskhead.csv";
}
export async function checkedCsv(response: Response, raw: boolean) {
    const length = response.headers.get("Content-Length") ?? "";
    if (
        response.status !== 200 ||
        response.headers.get("Content-Type") !== "text/csv; charset=utf-8" ||
        response.headers.get("Content-Disposition") !==
            `attachment; filename="${csvName(raw)}"` ||
        !/^[1-9]\d*$/.test(length) ||
        Number(length) > 67108864
    )
        throw Error();
    const file = await response.blob();
    if (file.size !== Number(length)) throw Error();
    return file;
}

export function collection(
    api: Api,
    region: HTMLElement,
    csrf: string,
    page: Page,
) {
    let layout = "Shelf",
        selected: Item | undefined,
        request: AbortController | undefined,
        observer: IntersectionObserver | undefined;
    const listing = el("div"),
        details = el("article"),
        results = el("div"),
        focus = el("aside", "", "focus"),
        grid = el("div", "", "grid"),
        message = live(),
        controls = el("div", "", "bar"),
        views = el("div", "", "views");
    const fallback = document.querySelector<HTMLAnchorElement>("footer a")!;
    const show = api.photoLane(csrf, expire);
    const csv = el("details", "", "csv");
    const raw = el("input");
    raw.type = "checkbox";
    raw.autocomplete = "off";
    const consent = el("label");
    consent.append(
        raw,
        "Raw text for machine use only · formulas can run in spreadsheets. Never open raw CSV in one.",
    );
    const result = live();
    result.tabIndex = -1;
    const download = button("Download CSV", () => void exportCsv());
    raw.onchange = () => {
        download.textContent = raw.checked
            ? "Download raw CSV"
            : "Download CSV";
    };
    const native = document.documentElement.hasAttribute("data-native-desktop");
    const unavailable = document.documentElement.hasAttribute(
        "data-native-files-unavailable",
    );
    csv.append(el("summary", "Export all matches · CSV"));
    if (unavailable)
        csv.append(
            el(
                "p",
                "Downloads unavailable in this preview. Use the separate browser service.",
            ),
        );
    else
        csv.append(
            el(
                "p",
                "All pages, in applied order. Private purchase details and notes included. Spreadsheet protection on by default. Not a backup.",
            ),
            consent,
            download,
            result,
        );
    let transfer: AbortController | undefined;
    let release = () => {};
    function resetConsent() {
        raw.checked = false;
        download.textContent = "Download CSV";
    }
    csv.ontoggle = () => {
        if (!csv.open) resetConsent();
    };
    async function exportCsv() {
        const machine = raw.checked;
        resetConsent();
        if (unavailable || transfer || !region.isConnected) return;
        result.textContent = "Preparing private CSV…";
        result.focus();
        if (dirty || fields.disabled) {
            result.textContent =
                "Apply or clear filter edits before downloading.";
            return;
        }
        const op = (transfer = new AbortController());
        raw.disabled = download.disabled = fields.disabled = true;
        const timer = setTimeout(() => op.abort(), 60000);
        try {
            const response = await fetch("/owner/export.csv", {
                mode: "same-origin",
                credentials: "same-origin",
                redirect: "error",
                cache: "no-store",
                signal: op.signal,
                headers: {
                    "X-Caskhead-Csrf": csrf,
                    "X-Caskhead-Filters": page.filter_version,
                    ...(machine ? { "X-Caskhead-Csv": "raw-confirmed" } : {}),
                },
            });
            if (!region.isConnected || op.signal.aborted) return;
            if ([401, 403].includes(response.status)) return expire();
            if (response.status === 409) {
                result.textContent =
                    "Filters changed. Open Collection again and check the applied scope.";
                return;
            }
            if (response.status === 429) {
                result.textContent =
                    "Transfer busy. Wait before requesting another file.";
                return;
            }
            if ([408, 413].includes(response.status)) {
                result.textContent =
                    "Time or size limit reached (64 MiB). Narrow the applied scope.";
                return;
            }
            const blob = await checkedCsv(response, machine);
            if (!region.isConnected || op.signal.aborted) return;
            release();
            const a = el("a");
            a.download = csvName(machine);
            a.href = URL.createObjectURL(blob);
            const revoke = setTimeout(() => release(), 30000);
            release = () => {
                clearTimeout(revoke);
                URL.revokeObjectURL(a.href);
                release = () => {};
            };
            a.click();
            const count = response.headers.get("X-Caskhead-Csv-Records") ?? "";
            result.textContent =
                `${a.download} prepared. ` +
                (native
                    ? "Choose a new private filename outside your data directory. Cancel saves nothing."
                    : "Check your downloads and keep the file private.") +
                (/^\d+$/.test(count)
                    ? ` ${count} records.` +
                      (Number(count) > 10000
                          ? " Above the 10,000 record upload limit."
                          : "")
                    : "");
        } catch {
            if (region.isConnected)
                result.textContent = native
                    ? "No file confirmed. Check your destination. If disconnected, close this window and reopen Caskhead."
                    : "No file confirmed. Check the service and reload.";
        } finally {
            clearTimeout(timer);
            transfer = undefined;
            raw.disabled = download.disabled = fields.disabled = false;
        }
    }
    function clear() {
        transfer?.abort();
        resetConsent();
        csv.open = false;
        result.textContent = "";
        observer?.takeRecords();
        observer?.disconnect();
        request?.abort();
        void show();
        focus.replaceChildren();
        selected = undefined;
    }
    function expire() {
        clear();
        release();
        document.body.replaceChildren(
            native
                ? el(
                      "p",
                      document.documentElement.dataset.nativeRecovery ??
                          "Disconnected. Close the window and reopen Caskhead.",
                  )
                : link("Access ended. Reopen collection", "/owner/collection"),
        );
    }
    window.addEventListener(
        "pagehide",
        () => {
            clear();
            release();
        },
        { once: true },
    );
    const edit = api.editorActions(csrf, expire, show, () => dirty, el, button);
    const add = document.querySelector<HTMLAnchorElement>(
        'main > .bar a[href="/owner/new"]',
    )!;
    function refreshShelf() {
        details.replaceChildren();
        details.hidden = true;
        listing.hidden = false;
        void update(
            page.page,
            undefined,
            dirty ? new FormData(form) : undefined,
        );
    }
    add.before(
        button("Wishlist", () => api.journal(csrf, expire, refreshShelf)),
    );
    add.onclick = (event) => {
        event.preventDefault();
        edit.openNew();
    };
    function original() {
        return `/owner/ui/actions/${page.filter_version}/${page.page}`;
    }
    const previews = new Map<Element, () => void>();
    function select(i: Item, force = false) {
        if (i === selected && !force) return;
        selected = i;
        for (const [n, node] of Array.from(
            results.querySelectorAll("[data-result]"),
        ).entries())
            node.classList.toggle("selected", page.items[n] === i);
        const { canvas, well, note } = portrait(i),
            info = el("div");
        info.append(
            el("small", "In focus · " + reference(i, page.items)),
            el("h2", i.name),
            el("p", stateLabel(i) + " · " + volumeLabel(i)),
            button("Retry photo", () => select(i, true)),
        );
        focus.replaceChildren(well, info);
        void show(i, canvas, note).then(() => {
            if (selected === i && canvas.isConnected) {
                info.querySelector("button")!.hidden =
                    !i.has_photo || canvas.width > 0;
                for (const load of previews.values()) load();
            }
        });
        info.querySelector("button")!.hidden = true;
    }
    function tile(i: Item) {
        const { canvas, well, note } = portrait(i);
        let controller: AbortController | undefined;
        if (i.has_photo && !observer) note.textContent = "Focus to preview";
        if (i.has_photo && observer) {
            const load = () => {
                if (canvas.width) return;
                controller?.abort();
                controller = new AbortController();
                void show(i, canvas, note, controller.signal);
            };
            watch.set(well, (visible) => {
                if (visible) {
                    previews.set(well, load);
                    load();
                } else {
                    controller?.abort();
                    previews.delete(well);
                }
            });
            observer.observe(well);
        }
        return well;
    }
    const watch = new Map<Element, (visible: boolean) => void>();
    function stopTiles() {
        observer?.disconnect();
        previews.clear();
        watch.clear();
    }
    function startTiles() {
        if (typeof IntersectionObserver !== "undefined") {
            observer = new IntersectionObserver((entries) => {
                if (!region.isConnected || listing.hidden || grid.hidden)
                    return;
                for (const e of entries)
                    watch.get(e.target)?.(e.isIntersecting);
            });
        }
    }
    function detail(i: Item, origin: HTMLElement) {
        const y = scrollY;
        previews.clear();
        clear();
        listing.hidden = true;
        details.hidden = false;
        const back = button("Back to results", () => {
            clear();
            details.replaceChildren();
            details.hidden = true;
            listing.hidden = false;
            for (const node of watch.keys()) observer?.observe(node);
            select(i);
            origin.focus({ preventScroll: true });
            scrollTo(0, y);
        });
        const { canvas, well, note } = portrait(i),
            info = el("div"),
            panel = el("div", "", "panel"),
            privateRead = live();
        const journal = el("div", "", "views");
        if (!i.archived) {
            const note = button("Add tasting", () =>
                api.journal(csrf, expire, refreshShelf, i, "note"),
            );
            note.className = "primary";
            journal.append(note);
        }
        journal.append(
            button("History", () => api.journal(csrf, expire, refreshShelf, i)),
        );
        if (!i.retired)
            journal.append(
                button("Wish for release", () =>
                    api.journal(csrf, expire, refreshShelf, i, "wish"),
                ),
            );
        info.append(
            el("small", "This bottle · " + reference(i, page.items)),
            el("h2", i.name),
            el("p", facts(i)),
            el("p", stateLabel(i) + " · " + volumeLabel(i)),
            el("p", "Location: " + (i.location ?? "Unknown")),
            privateRead,
            identity(i),
            journal,
            edit.actions(i, () => void show(i, canvas, note)),
            link(
                i.archived
                    ? "History and restore in original view"
                    : "Edit, tasting and history in original view",
                original(),
            ),
        );
        panel.append(well, info);
        details.replaceChildren(back, panel);
        back.focus();
        scrollTo(0, 0);
        privateRead.textContent = "Reading purchase…";
        request = new AbortController();
        void purchase(i, csrf, privateRead, expire, request);
        void show(i, canvas, note);
    }
    function renderRows() {
        stopTiles();
        clear();
        startTiles();
        const table = layout === "Table",
            list = table ? el("table") : el("ul", "", layout.toLowerCase());
        if (table) {
            const head = el("thead"),
                row = el("tr");
            for (const name of [
                "Bottle",
                "Type",
                "Status",
                "Remaining",
                "Location",
                "Actions",
            ])
                row.append(el("th", name));
            head.append(row);
            list.append(head);
        }
        const rows = table ? el("tbody") : list;
        if (table) list.append(rows);
        for (const i of page.items) {
            const row = table ? el("tr") : el("li"),
                title = el("div"),
                ref = reference(i, page.items),
                open = button(i.name, () => detail(i, open)),
                choose = button("Focus", () => select(i));
            row.dataset.result = ref;
            open.className = "name";
            open.dir = "auto";
            for (const b of [open, choose])
                b.setAttribute(
                    "aria-label",
                    `${b.textContent} · ${i.name} ${ref}`,
                );
            row.addEventListener("focusin", () => select(i));
            row.onpointerdown = () => select(i);
            row.onclick = () => {
                if (!listing.hidden) select(i);
            };
            title.append(open, el("small", ref));
            if (table) {
                const th = el("th");
                th.scope = "row";
                th.append(title);
                row.append(th);
                for (const value of [
                    i.kind ?? "Unknown",
                    stateLabel(i),
                    volumeLabel(i),
                    i.location ?? "Unknown",
                ])
                    row.append(el("td", value));
                const action = el("td");
                action.append(choose);
                row.append(action);
            } else {
                row.append(
                    tile(i),
                    title,
                    el(
                        "p",
                        layout === "Cards"
                            ? facts(i)
                            : (i.brand ?? "Unknown brand"),
                    ),
                    el("p", stateLabel(i) + " · " + volumeLabel(i)),
                );
                if (layout === "Cards")
                    row.append(
                        el("p", "Location: " + (i.location ?? "Unknown")),
                    );
                row.append(choose);
            }
            rows.append(row);
        }
        results.replaceChildren(list);
        focus.hidden = !page.items.length;
        if (!page.items.length) {
            const empty =
                page.page > 1
                    ? "No bottles on this page. Return to page one."
                    : filtered()
                      ? "No matches. Check your filters or clear them."
                      : "No bottles on the active shelf. Add a bottle or include archived bottles.";
            results.replaceChildren(el("p", empty));
        }
    }
    for (const name of ["Shelf", "Cards", "Table"]) {
        const b = button(name, () => {
            const current = selected;
            layout = name;
            for (const btn of views.children)
                btn.setAttribute("aria-pressed", String(btn === b));
            renderRows();
            if (current) select(current);
        });
        b.setAttribute("aria-pressed", String(layout === name));
        views.append(b);
    }
    const form = el("form"),
        fields = el("fieldset"),
        advanced = el("details"),
        options = el("div", "", "options"),
        summary = el("p", "", "scope"),
        pages = el("div", "", "bar");
    const labels: Record<string, string> = {
        search: "Search name or brand",
        kind: "Type",
        location: "Location",
        tag: "Tag",
        bottle_id: "Bottle ID",
        status: "Status",
        sort: "Sort",
        archived: "Include archived",
    };
    function filtered() {
        return Object.entries(page.applied).some(
            ([key, value]) => key !== "sort" && !!value,
        );
    }
    function filters() {
        fields.replaceChildren();
        options.replaceChildren();
        advanced.replaceChildren(el("summary", "Filters & sort"), options);
        const applied = [];
        for (const [key, label] of Object.entries(labels)) {
            const value = page.applied[key] || "",
                wrapper = el("label", label);
            const choices =
                key === "sort"
                    ? ["name", "newest", "remaining"]
                    : key === "status"
                      ? ["", "sealed", "opened", "finished"]
                      : null;
            const input = choices
                ? el("select")
                : key === "archived" || key === "bottle_id"
                  ? el("input")
                  : el("textarea");
            input.name = key;
            if (choices)
                for (const c of choices)
                    input.append(
                        new Option(
                            c === "remaining"
                                ? "Least remaining"
                                : c === "newest"
                                  ? "Newest purchase"
                                  : c || "Any",
                            c,
                        ),
                    );
            if (input instanceof HTMLTextAreaElement) input.rows = 1;
            if (input instanceof HTMLInputElement && key === "archived") {
                input.type = "checkbox";
                input.checked = !!value;
            } else input.value = String(value);
            wrapper.append(input);
            (key === "search" ? fields : options).append(wrapper);
            if (value)
                applied.push(
                    value === true
                        ? label
                        : `${key === "search" ? "Search" : label}: ${value}`,
                );
        }
        const apply = el("button", "Apply");
        apply.type = "submit";
        fields.append(
            advanced,
            apply,
            button("Clear", () => void update(1, true)),
        );
        summary.textContent = `Applied · ${page.applied.archived ? "All bottles" : "Active only"} · ${applied.join(" · ")}`;
    }
    form.autocomplete = "off";
    form.append(fields);
    form.onsubmit = (e) => {
        e.preventDefault();
        void update(1, false);
    };
    let dirty = false;
    form.oninput = () => {
        dirty = true;
        message.textContent =
            "Not applied. Results and print still use the applied filters.";
    };
    function display(draft?: FormData) {
        filters();
        fallback.href = `/owner/ui/legacy/${page.page}`;
        dirty = !!draft;
        message.replaceChildren();
        if (draft) {
            for (const input of fields.querySelectorAll(
                "input,textarea,select",
            )) {
                if (
                    input instanceof HTMLInputElement &&
                    input.type === "checkbox"
                )
                    input.checked = draft.has(input.name);
                else if (
                    input instanceof HTMLInputElement ||
                    input instanceof HTMLTextAreaElement ||
                    input instanceof HTMLSelectElement
                )
                    input.value = String(draft.get(input.name) ?? "");
            }
            advanced.open = true;
            message.textContent =
                "Showing the current session filters below. Your edits are not applied. Check them before applying.";
        }
        csv.hidden = false;
        controls.replaceChildren(
            views,
            el("span", `Page ${page.page} · ${page.items.length} shown`),
            link(
                unavailable ? "Preview all matches" : "Print all matches",
                `/owner/print/${page.filter_version}`,
            ),
        );
        pages.replaceChildren();
        if (page.page > 1)
            pages.append(
                button("First page", () => void update(1)),
                button("Previous", () => void update(page.page - 1)),
            );
        if (page.has_more)
            pages.append(button("Next page", () => void update(page.page + 1)));
        renderRows();
        if (page.items[0]) select(page.items[0]);
    }
    async function update(n: number, reset?: boolean, draft?: FormData) {
        if (fields.disabled && !draft) return;
        if (reset === undefined && dirty && !draft) {
            message.textContent =
                "Apply or clear your edits before changing page.";
            message.focus();
            return;
        }
        const prior = selected;
        const values = draft ?? new FormData(form);
        const payload = reset
            ? { csrf, clear: true }
            : {
                  csrf,
                  ...Object.fromEntries(values),
                  archived: values.has("archived"),
              };
        clear();
        stopTiles();
        fields.disabled = true;
        csv.hidden = controls.hidden = grid.hidden = pages.hidden = true;
        message.textContent = "Reading collection…";
        message.focus();
        const op = (request = new AbortController()),
            timer = setTimeout(() => op.abort(), 6500);
        try {
            if (reset !== undefined) {
                const r = await fetch("/owner/filters", {
                    method: "POST",
                    mode: "same-origin",
                    credentials: "same-origin",
                    redirect: "manual",
                    cache: "no-store",
                    signal: op.signal,
                    referrer: location.origin + "/",
                    referrerPolicy: "same-origin",
                    headers: {
                        "Content-Type": "application/json",
                        "X-Caskhead-Filters": page.filter_version,
                    },
                    body: JSON.stringify(payload),
                });
                if (r.type !== "opaqueredirect") throw Error(String(r.status));
            }
            const next = await api.read(n, csrf, op.signal);
            if (!region.isConnected) return;
            if (
                !draft &&
                BigInt(next.filter_version) !==
                    BigInt(page.filter_version) +
                        (reset === undefined ? 0n : 1n)
            )
                throw Error("409");
            history.replaceState(
                null,
                "",
                n === 1 ? "/owner/collection" : `/owner/collection/${n}`,
            );
            page = next;
            controls.hidden = grid.hidden = pages.hidden = false;
            display(draft);
            if (draft) message.focus();
            else
                views
                    .querySelector<HTMLButtonElement>("[aria-pressed=true]")
                    ?.focus();
        } catch (e) {
            const code = e instanceof Error ? e.message : "";
            if (code === "401" || code === "403") {
                expire();
                return;
            }
            if (!draft && ["400", "422", "413"].includes(code)) {
                advanced.open = true;
                message.textContent =
                    "Check filters. Use exact values and a 32-character lowercase hexadecimal Bottle ID.";
                csv.hidden =
                    controls.hidden =
                    grid.hidden =
                    pages.hidden =
                        false;
                renderRows();
                if (prior) select(prior);
                message.focus();
            } else {
                message.replaceChildren(
                    code === "409"
                        ? "Filters changed in another tab. Your edits remain here. "
                        : "Cannot confirm the current selection. ",
                    button(
                        "Refresh and keep edits",
                        () => void update(1, undefined, values),
                    ),
                    " ",
                    link("Discard edits and reload", "/owner/collection"),
                );
                return;
            }
        } finally {
            clearTimeout(timer);
        }
        fields.disabled = false;
    }
    message.tabIndex = -1;
    grid.append(focus, results);
    listing.append(form, message, summary, controls, csv, grid, pages);
    details.hidden = true;
    region.replaceChildren(listing, details);
    display();
}
