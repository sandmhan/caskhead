// The closed owner bundle supplies these functions in one module (build.mjs).
import type { Operation, Payload, Values, RecordItem } from "./editors";
declare const priceCurrency: typeof import("./editors").priceCurrency,
    minorCost: typeof import("./editors").minorCost,
    displayCost: typeof import("./editors").displayCost,
    normalizedMetadata: typeof import("./editors").normalizedMetadata,
    needsReadback: typeof import("./editors").needsReadback;
declare const titles: typeof import("./editors").titles,
    labels: typeof import("./editors").labels,
    check: typeof import("./editors").check,
    reviewValues: typeof import("./editors").reviewValues,
    saveOnce: typeof import("./editors").saveOnce,
    pngHeader: typeof import("./editors").pngHeader,
    integer: typeof import("./editors").integer;
declare const storedValue: typeof import("./editors").storedValue,
    validField: typeof import("./editors").validField;
declare const validateItem: typeof import("./owner").validateItem;
declare const catalogDiscovery: typeof import("./catalog").catalogDiscovery;
declare function bindLabelRead(
    get: (key: string) => Element,
    read: (file: Blob, signal: AbortSignal) => Promise<unknown>,
    signal: AbortSignal,
    valid: (s: string) => boolean,
    encoder: TextEncoder,
    apply: (key: string, value: string | number) => void,
): { attachment: () => string | undefined; cancelRead: () => void };
const reasons: Values = {
    "400": "Unexpected request. Reload the collection.",
    "401": "Access ended.",
    "403": "Access denied.",
    "404": "Record unavailable. Refresh the collection.",
    "409": "Selection, revision, count or identity conflict. Reload and review the current record.",
    "413": "Too large. Reduce the selection.",
    "415": "Unsupported format.",
    "422": "Check values, date, currency, check digit or PNG format. Nothing saved.",
    "429": "Busy. Wait before trying again.",
};
const newReleaseKeys = [
    "brand",
    "kind",
    "age_years",
    "abv_bp",
    "batch",
    "release_year",
    "mash_bill",
    "cask",
];
const sharedKeys = ["name", ...newReleaseKeys, "notes"];
const priceKeys = ["purchase_date", "currency", "cost_minor", "location"];
const positive = (v: unknown) =>
    typeof v === "string" && /^[1-9]\d{0,18}$/.test(v);
function strings(value: unknown, keys: string[]): Values {
    check(
        value &&
            typeof value === "object" &&
            Object.keys(value).length === keys.length &&
            keys.every(
                (k) =>
                    Object.hasOwn(value, k) &&
                    typeof (value as Values)[k] === "string",
            ),
    );
    return value as Values;
}
function metadata(value: unknown) {
    const v = value as { tags: string[]; fields: string[][] };
    check(
        v &&
            Object.keys(v).length === 2 &&
            Array.isArray(v.tags) &&
            v.tags.every((t) => typeof t === "string") &&
            Array.isArray(v.fields) &&
            v.fields.every(
                (row) =>
                    Array.isArray(row) &&
                    row.length === 3 &&
                    row.every((c) => typeof c === "string") &&
                    ["text", "integer", "flag"].includes(row[1]!),
            ),
    );
    return v;
}
function scope(op: Operation, i: RecordItem): Values {
    return ["release", "retirement", "barcode", "reuse"].includes(op)
        ? { release: i.release, revision: i.release_revision }
        : { bottle: i.bottle, revision: i.revision };
}
function selectors(target: Values) {
    const h: Values = {};
    for (const key of ["release", "revision", "bottle"])
        if (target[key]) h["X-Caskhead-" + key] = target[key]!;
    return h;
}
function messageOf(e: unknown) {
    return e instanceof Error ? e.message : "Cannot verify this request.";
}
// A second native close request can be non-cancelable in Chromium, even
// while a save is pending. Route Escape through our draft/receipt checks
// before that default action. Nested confirmations own their own Escape.
export function guardDialog(modal: HTMLDialogElement, cancel: () => void) {
    modal.setAttribute("closedby", "none");
    modal.onkeydown = (event) => {
        if (
            event.key !== "Escape" ||
            event.defaultPrevented ||
            event.isComposing ||
            !(event.target instanceof Element) ||
            event.target.closest("dialog") !== modal
        )
            return;
        event.preventDefault();
        if (!event.repeat) cancel();
    };
    // Older engines without closedby may also send platform close requests.
    modal.oncancel = (event) => {
        event.preventDefault();
        cancel();
    };
}
export function editorActions(
    csrf: string,
    expire: () => void,
    show: ReturnType<typeof import("./owner").photoLane>,
    dirty: () => boolean,
    el: typeof import("./collection").el,
    button: typeof import("./collection").button,
) {
    let active = false,
        changed = false;
    function actions(i: RecordItem, restore: () => void) {
        const box = el("div", "", "editor-actions");
        function add(op: Operation, title = titles[op]) {
            box.append(button(title, () => void open(op, i, restore, title)));
        }
        box.append(el("h3", "This purchase"));
        if (!i.archived) {
            add("acquisition");
            add("contents");
            add("metadata");
        }
        add("photo");
        add("archive", i.archived ? "Restore bottle" : titles.archive);
        box.append(el("h3", "Shared release"));
        if (!i.retired) {
            add("reuse");
            add("release");
            add("barcode");
        }
        add("retirement", i.retired ? "Restore release" : titles.retirement);
        return box;
    }
    async function open(
        op: Operation,
        i?: RecordItem,
        restore?: () => void,
        title = titles[op],
    ) {
        if (active) return;
        active = true;
        const modal = el("dialog"),
            head = el("h2", title),
            sub = el("small", "Cellar · " + (i?.name ?? "New release")),
            body = el("div"),
            feedback = el("p"),
            bar = el("div", "", "bar"),
            life = new AbortController();
        let locked = false;
        window.addEventListener("pagehide", () => life.abort(), {
            once: true,
            signal: life.signal,
        });
        const close = () => {
            if (locked) return;
            life.abort();
            modal.close();
            modal.remove();
            active = false;
            if (changed) location.reload();
            else if (op === "photo") restore?.();
        };
        let modified = false;
        let catalog: ReturnType<typeof catalogDiscovery> | undefined;
        modal.oninput = ({ target }) => {
            if (target instanceof Node && catalog?.view.contains(target))
                return;
            modified = true;
        };
        const cancel = button("Cancel", () => {
            if (!modified) {
                close();
                return;
            }
            const ask = el("dialog");
            ask.setAttribute("aria-label", "Discard unsaved changes?");
            const keep = button("Keep editing", () => ask.close());
            ask.append(
                el("p", "Discard unsaved changes?"),
                keep,
                button("Discard", () => {
                    ask.close();
                    close();
                }),
            );
            ask.onclose = () => ask.remove();
            modal.append(ask);
            ask.showModal();
            keep.focus();
        });
        guardDialog(modal, () => {
            if (locked) return;
            if (bar.contains(cancel)) cancel.click();
            else if (head.textContent?.startsWith("Review ·")) edit();
            // Keep the receipt's outcome and no-replay guidance intact.
            else feedback.focus();
        });
        modal.setAttribute("aria-labelledby", "editor-heading");
        head.id = "editor-heading";
        head.tabIndex = -1;
        feedback.setAttribute("role", "status");
        feedback.tabIndex = -1;
        modal.append(sub, head, body, feedback, bar);
        document.body.append(modal);
        modal.showModal();
        bar.append(cancel);
        const notice = (s: string, lostResponse = false) => {
            feedback.classList.toggle("lost-response", lostResponse);
            feedback.textContent = s;
            feedback.focus();
        };
        if (dirty()) {
            notice(
                "Apply or clear your filter edits before opening an editor.",
            );
            return;
        }
        const creating = op === "new" || op === "reuse",
            target = i ? scope(op, i) : {},
            draftKey = op === "reuse" ? "reuse" : "new";
        let bottle = i?.bottle ?? "",
            release = i?.release ?? "",
            desktop = false,
            files = false,
            ocr = false,
            linked = "",
            attachment: (() => string | undefined) | undefined,
            stopScan: (() => void) | undefined;
        const form = el("div", "", "edit-grid"),
            intro = el("p"),
            context = el("small", "", "target"),
            inputs = new Map<
                string,
                HTMLInputElement | HTMLSelectElement | HTMLTextAreaElement
            >();
        catalog =
            op === "new"
                ? catalogDiscovery(
                      "bottle",
                      csrf,
                      life.signal,
                      () => {
                          life.abort();
                          expire();
                      },
                      (key) => inputs.get(key)?.value,
                      (values) => {
                          for (const [key, value] of Object.entries(values))
                              inputs.get(key)!.value = value;
                          modified = true;
                      },
                      () => inputs.get("name")?.focus(),
                  )
                : undefined;
        const reviewButton = button("Review", () => void review());
        reviewButton.className = "primary";
        function explain() {
            context.textContent =
                `Bottle ID · ${bottle}\nRelease ID · ${release}` +
                (target.revision
                    ? `\n${target.release ? "Release" : "Bottle"} revision · ${target.revision}`
                    : "") +
                (linked
                    ? ` · ${linked} linked purchases including archived`
                    : "");
        }
        async function request(
            path: string,
            headers: Values = {},
            payload?: string | Blob,
            signal?: AbortSignal,
        ) {
            const control = new AbortController(),
                timer = setTimeout(
                    () => control.abort(),
                    path === "new/ocr" ? 30000 : 12000,
                );
            const abort = () => control.abort();
            life.signal.addEventListener("abort", abort);
            signal?.addEventListener("abort", abort);
            try {
                check(modal.isConnected && !signal?.aborted);
                const post = payload !== undefined,
                    write =
                        post && path !== "barcode/check" && path !== "new/ocr";
                const r = await fetch("/owner/" + path, {
                    mode: "same-origin",
                    credentials: "same-origin",
                    cache: "no-store",
                    redirect: write ? "manual" : "error",
                    referrer: location.origin + "/",
                    referrerPolicy: "same-origin",
                    signal: control.signal,
                    headers: {
                        "X-Caskhead-Csrf": csrf,
                        ...headers,
                        ...(post
                            ? {
                                  "Content-Type":
                                      typeof payload === "string"
                                          ? "application/json"
                                          : "image/png",
                              }
                            : {}),
                    },
                    ...(post ? { method: "POST", body: payload } : {}),
                });
                if (r.status === 401 || r.status === 403) {
                    life.abort();
                    expire();
                    throw Error("Access ended.");
                }
                if (write) return r;
                if (path === "new/ocr" && r.status !== 200)
                    return { status: r.status };
                if (
                    r.status !== 200 ||
                    r.headers.get("Content-Type")?.split(";")[0] !==
                        "application/json"
                )
                    throw Error(
                        reasons[String(r.status)] ??
                            "Read unavailable. Check again later.",
                    );
                const result: unknown = await r.json();
                check(modal.isConnected && !signal?.aborted);
                return result;
            } finally {
                clearTimeout(timer);
                life.signal.removeEventListener("abort", abort);
                signal?.removeEventListener("abort", abort);
            }
        }
        const originals = new WeakMap<Element, string>();
        function exact(
            node: HTMLTextAreaElement | HTMLInputElement | HTMLSelectElement,
        ) {
            return storedValue(originals.get(node), node.value);
        }
        function field(
            key: string,
            value = "",
            choices?: string[],
            parent = form,
            label = labels[key] ?? key,
        ) {
            const wrap = el("label", label),
                node = choices
                    ? el("select")
                    : [
                            "location",
                            "notes",
                            "mash_bill",
                            "text",
                            "tag",
                            "field",
                            ...sharedKeys,
                        ].includes(key)
                      ? el("textarea")
                      : el("input");
            if (node instanceof HTMLTextAreaElement)
                node.rows = ["notes", "text"].includes(key) ? 3 : 1;
            if (node instanceof HTMLInputElement) node.autocomplete = "off";
            if (choices) for (const c of choices) node.append(new Option(c, c));
            node.name = key;
            node.value = value;
            if (node instanceof HTMLTextAreaElement) originals.set(node, value);
            wrap.append(node);
            parent.append(wrap);
            if (parent === form) inputs.set(key, node);
            return node;
        }
        let readMetadata = (): Payload => ({});
        function rows(data: ReturnType<typeof metadata>) {
            const tags = el("div"),
                fields = el("div");
            function row(parent: HTMLElement, values: string[]) {
                const group = el("div", "", "custom-row");
                if (parent === tags)
                    field("tag", values[0], undefined, group, "Tag");
                else {
                    field("field", values[0], undefined, group, "Field name");
                    field(
                        "type",
                        values[1],
                        ["text", "integer", "flag"],
                        group,
                        "Type",
                    );
                    field(
                        "text",
                        values[2],
                        undefined,
                        group,
                        "Value · flags use true or false",
                    );
                }
                group.append(
                    button("Remove", () => {
                        modified = true;
                        group.remove();
                    }),
                );
                parent.append(group);
                return group;
            }
            for (const t of data.tags) row(tags, [t]);
            for (const f of data.fields) row(fields, f);
            form.append(
                tags,
                button("Add tag", () =>
                    row(tags, [""]).querySelector("textarea")!.focus(),
                ),
                fields,
                button("Add field", () =>
                    row(fields, ["", "text", ""])
                        .querySelector("textarea")!
                        .focus(),
                ),
            );
            readMetadata = () => {
                const tagList = Array.from(
                        tags.querySelectorAll("textarea"),
                        exact,
                    ),
                    pairs = Array.from(fields.children, (g) =>
                        Array.from(
                            g.querySelectorAll<
                                HTMLTextAreaElement | HTMLSelectElement
                            >("textarea,select"),
                            exact,
                        ),
                    );
                check(
                    tagList.length <= 32 &&
                        pairs.length <= 32 &&
                        new Set(
                            pairs.map((row) =>
                                row[0]?.replace(
                                    /^\p{White_Space}+|\p{White_Space}+$/gu,
                                    "",
                                ),
                            ),
                        ).size === pairs.length &&
                        tagList.every((t) => validField(t, 64)) &&
                        pairs.every(
                            ([name, type, value]) =>
                                validField(name, 64) &&
                                value &&
                                (type === "text"
                                    ? validField(value, 1024)
                                    : type === "flag"
                                      ? ["true", "false"].includes(value)
                                      : /^(0|-?[1-9]\d{0,18})$/.test(value) &&
                                        BigInt(value) >=
                                            -9223372036854775808n &&
                                        BigInt(value) <= 9223372036854775807n),
                        ),
                    "Check tags, field names and typed values.",
                );
                return normalizedMetadata(tagList, pairs);
            };
        }
        function prices(v: Values) {
            v.currency = priceCurrency(v.currency);
            for (const k of priceKeys)
                field(
                    k,
                    k === "cost_minor"
                        ? displayCost(v.currency ?? "", v.cost_minor ?? "")
                        : v[k],
                );
            const cost = inputs.get("cost_minor")!,
                currency = inputs.get("currency")!;
            const sync = () => {
                const complete = /^[A-Z]{3}$/.test(currency.value);
                currency.disabled = !!cost.value && complete;
                cost.disabled = !complete && !cost.value;
                cost.parentElement!.firstChild!.textContent =
                    currency.value === "USD"
                        ? "Price · USD dollars and cents"
                        : "Price · minor units";
            };
            currency.oninput = cost.oninput = sync;
            sync();
            form.append(
                el(
                    "small",
                    "USD uses dollars and cents (12.50); other currencies use whole minor units. Zero means free. Clear price to change currency or leave price unknown.",
                ),
            );
        }
        const photo = el("div", "", "well"),
            file = el("input");
        async function current(record: RecordItem) {
            const canvas = el("canvas"),
                note = el("span");
            canvas.width = 0;
            canvas.setAttribute("aria-label", "Current verified photo");
            photo.replaceChildren(canvas, note);
            let verified = false;
            await show(
                { ...record, has_photo: true },
                canvas,
                note,
                undefined,
                (present) => {
                    verified = present === record.has_photo;
                },
            );
            return verified;
        }
        async function scan() {
            const panel = el("div");
            panel.append(
                document
                    .querySelector<HTMLTemplateElement>("#label-template")!
                    .content.cloneNode(true),
            );
            if (typeof bindLabelRead !== "function")
                await new Promise<void>((resolve, reject) => {
                    const script = el("script");
                    script.src = "/owner/label.js";
                    script.onload = () => resolve();
                    script.onerror = reject;
                    document.head.append(script);
                });
            check(modal.isConnected);
            const bound = bindLabelRead(
                (key) => panel.querySelector("#" + key)!,
                async (blob, signal) => ({
                    status: 200,
                    ...((await request("new/ocr", {}, blob, signal)) as object),
                }),
                life.signal,
                (s) => typeof s === "string" && !!s.trim() && s.length <= 512,
                new TextEncoder(),
                (key, v) => {
                    const k =
                        key === "names"
                            ? "name"
                            : key === "brands"
                              ? "brand"
                              : "capacity_ml";
                    modified = true;
                    inputs.get(k)!.value = String(v);
                },
            );
            attachment = bound.attachment;
            stopScan = bound.cancelRead;
            form.append(panel);
        }
        async function prepare() {
            feedback.textContent = "Reading current values…";
            if (creating || op === "photo" || op === "barcode") {
                const d = (await request("ui/drafts")) as {
                    new: string;
                    reuse: string;
                    desktop: boolean;
                    ocr: boolean;
                    files: boolean;
                };
                const uuid = /^[0-9a-f]{12}4[0-9a-f]{3}[89ab][0-9a-f]{15}$/;
                check(
                    d &&
                        typeof d.new === "string" &&
                        d.new.length === 64 &&
                        uuid.test(d.new.slice(0, 32)) &&
                        uuid.test(d.new.slice(32)) &&
                        uuid.test(d.reuse) &&
                        [d.desktop, d.files, d.ocr].every(
                            (x) => typeof x === "boolean",
                        ),
                );
                desktop = d.desktop;
                files = d.files;
                ocr = d.ocr && desktop && files;
                if (creating) {
                    target.draft = d[draftKey];
                    bottle = target.draft.slice(-32);
                    if (op === "new") release = target.draft.slice(0, 32);
                }
            }
            switch (op) {
                case "new":
                case "reuse":
                    intro.textContent =
                        "One sealed, full purchase. " +
                        (i
                            ? "Reuse this release, not its purchase details."
                            : "Name and capacity required.");
                    if (!i) field("name");
                    field("capacity_ml");
                    if (!i) for (const key of newReleaseKeys) field(key);
                    prices({});
                    if (ocr && op === "new")
                        try {
                            await scan();
                        } catch {
                            form.append(
                                el(
                                    "p",
                                    "Label reader unavailable. Enter manually.",
                                ),
                            );
                        }
                    break;
                case "acquisition":
                    intro.textContent =
                        "Replace all purchase details for this bottle only.";
                    prices(
                        strings(
                            await request(op, selectors(target)),
                            priceKeys,
                        ),
                    );
                    break;
                case "contents": {
                    intro.textContent =
                        "Correct the record, not a pour. Set an exact amount or estimate from capacity.";
                    const cap = field("capacity_ml", String(i!.capacity_ml)),
                        status = field("status", i!.status, [
                            "sealed",
                            "opened",
                            "finished",
                        ]),
                        left = field("remaining_ml", String(i!.remaining_ml));
                    const slider = el("input"),
                        label = el("label", "Estimate fill · adjust to set mL");
                    slider.type = "range";
                    slider.value = String(
                        Math.round((100 * i!.remaining_ml) / i!.capacity_ml),
                    );
                    label.append(slider);
                    form.append(label);
                    slider.oninput = () => {
                        try {
                            const full = integer(cap.value),
                                n = Math.round(
                                    (full * Number(slider.value)) / 100,
                                );
                            left.value = String(n);
                            status.value = n ? "opened" : "finished";
                            feedback.textContent = `Estimated ${slider.value}% · ${n} mL`;
                        } catch (e) {
                            notice(messageOf(e));
                        }
                    };
                    cap.oninput = left.oninput = () => {
                        slider.value = String(
                            (100 * Number(left.value)) / Number(cap.value),
                        );
                        feedback.textContent = "";
                    };
                    break;
                }
                case "metadata":
                    intro.textContent =
                        "Replace all tags and typed fields on this bottle. Remove every row to clear.";
                    rows(metadata(await request(op, selectors(target))));
                    break;
                case "release": {
                    const values = strings(
                        await request(op, selectors(target)),
                        ["purchases", ...sharedKeys],
                    );
                    check(positive(values.purchases));
                    linked = values.purchases!;
                    intro.textContent =
                        "Changes every linked purchase. Blank optional fields clear them.";
                    for (const k of sharedKeys) field(k, values[k]);
                    break;
                }
                case "retirement": {
                    const r = (await request(op, selectors(target))) as {
                        retired: boolean;
                        purchases: string;
                    };
                    check(
                        r && r.retired === i!.retired && positive(r.purchases),
                    );
                    linked = r.purchases;
                    intro.textContent =
                        "Changes availability for new purchases and wishes. Existing purchases stay separate and keep their archive status.";
                    break;
                }
                case "archive":
                    intro.textContent = i!.archived
                        ? "Return this bottle to the active collection?"
                        : "Hide this bottle from the active collection? Use Include archived to restore it.";
                    break;
                case "barcode":
                    intro.textContent =
                        "Map an exact code and package to this release. Multiple matches are possible.";
                    field("format", "UPC_A", [
                        "UPC_A",
                        "UPC_E",
                        "EAN_8",
                        "EAN_13",
                    ]);
                    field("digits");
                    field("package_ml", String(i!.capacity_ml));
                    break;
                case "photo": {
                    body.append(photo);
                    const ok = await current(i!);
                    check(
                        ok,
                        "Cannot verify this photo and revision. Reload before replacing.",
                    );
                    if (i!.archived || !files) {
                        notice(
                            "View only. Replacement requires an active bottle and file selection.",
                        );
                        return;
                    }
                    intro.textContent =
                        "Current photo above. Choose a still, non-interlaced PNG up to 10 MiB and 20 MP. The server removes metadata. Earlier versions remain in full backups.";
                    const label = el("label", "Replacement PNG");
                    file.type = "file";
                    file.accept = "image/png";
                    label.append(file);
                    form.append(label);
                    break;
                }
            }
            explain();
            edit();
        }
        function edit() {
            head.textContent = title;
            body.replaceChildren(
                ...(op === "photo" ? [photo] : []),
                intro,
                ...(catalog ? [catalog.view] : []),
                form,
                context,
            );
            bar.replaceChildren(cancel, reviewButton);
            feedback.textContent = "";
            head.focus();
            modal.scrollTop = 0;
        }
        function describe(p: Payload) {
            const list = el("dl");
            for (const [key, value] of Object.entries(p)) {
                const line = (label: string, s: string) =>
                    list.append(el("dt", label), el("dd", s || "—"));
                if (Array.isArray(value)) {
                    if (!value.length) line(key, "None");
                    value.forEach((row, n) =>
                        Array.isArray(row)
                            ? line(
                                  `Field ${n + 1} · ${row[1]} · ${row[0]}`,
                                  row[2]!,
                              )
                            : line(`Tag ${n + 1}`, row),
                    );
                } else if (key === "cost_minor" && p.currency === "USD")
                    line("Price · USD", displayCost("USD", String(value)));
                else
                    line(
                        labels[key] ?? key,
                        key === "cost_minor" && !value
                            ? "Unknown"
                            : String(value),
                    );
            }
            return list;
        }
        async function review() {
            try {
                stopScan?.();
                const v = Object.fromEntries(
                    Array.from(inputs, ([key, node]) => [key, exact(node)]),
                );
                if (v.cost_minor)
                    v.cost_minor = minorCost(v.currency ?? "", v.cost_minor);
                else if ("currency" in v) v.currency = "";
                const p = { ...reviewValues(op, v), ...readMetadata() };
                if (linked) p.purchases = linked;
                if (op === "archive")
                    p.action = i!.archived ? "restore" : "archive";
                if (op === "retirement")
                    p.action = i!.retired ? "restore" : "retire";
                const image = file.files?.[0];
                let size = "";
                if (op === "photo") {
                    check(
                        image && image.size > 0 && image.size <= 10485760,
                        "Choose a PNG up to 10 MiB.",
                    );
                    reviewButton.disabled = true;
                    size = pngHeader(
                        new Uint8Array(await image.slice(0, 29).arrayBuffer()),
                    );
                    check(
                        modal.isConnected && image === file.files?.[0],
                        "File changed. Review again.",
                    );
                }
                const thumb = attachment?.();
                const path = thumb ? "new/label" : creating ? "new" : op;
                const payload =
                    op === "photo"
                        ? image!
                        : JSON.stringify({
                              ...p,
                              ...target,
                              csrf,
                              confirm: true,
                              ...(thumb ? { thumbnail_png: thumb } : {}),
                          });
                const submit = saveOnce(
                    async () =>
                        (await request(
                            path,
                            op === "photo" ? selectors(target) : {},
                            payload,
                        )) as Response,
                );
                catalog?.reset();
                head.textContent = "Review · " + title;
                body.replaceChildren(
                    ...(op === "photo" ? [photo] : []),
                    intro,
                    context,
                    describe(
                        creating
                            ? {
                                  ...p,
                                  ...(!v.cost_minor
                                      ? { cost_minor: "Unknown" }
                                      : {}),
                              }
                            : p,
                    ),
                );
                if (creating)
                    body.append(
                        el(
                            "p",
                            thumb
                                ? "Attach reviewed label thumbnail"
                                : "No thumbnail attached",
                        ),
                    );
                if (image)
                    body.append(
                        el(
                            "p",
                            `Replace with ${image.name} · ${size} · ${image.size} bytes`,
                        ),
                    );
                feedback.textContent =
                    "Keep the IDs above until the save is verified.";
                const confirm = button(
                    linked
                        ? `Confirm · ${linked} linked`
                        : creating
                          ? "Save bottle"
                          : op === "archive" || op === "retirement"
                            ? title
                            : "Confirm save",
                    () => void commit(false),
                );
                confirm.className = "primary";
                bar.replaceChildren(button("Back to edit", edit), confirm);
                if (creating)
                    bar.append(
                        button("Save and add next", () => void commit(true)),
                    );
                if (op === "barcode" && !desktop)
                    body.append(
                        el(
                            "p",
                            "Checking a saved mapping requires the desktop app.",
                        ),
                    );
                if (op === "barcode" && desktop)
                    bar.append(
                        button("Check saved mapping", async () => {
                            const current = confirm;
                            try {
                                const s = await mapping(p);
                                if (current.isConnected) notice(s);
                            } catch (e) {
                                if (current.isConnected) notice(messageOf(e));
                            }
                        }),
                    );
                head.focus();
                modal.scrollTop = 0;
                async function commit(next: boolean) {
                    if (locked || !confirm.isConnected) return;
                    locked = true;
                    bar.replaceChildren();
                    notice("Saving once…");
                    const result = await submit();
                    if (!modal.isConnected || !result) return;
                    if (!needsReadback(result, creating)) {
                        locked = false;
                        notice(reasons[result] ?? "Not saved.");
                        bar.append(cancel);
                        if (result !== "409" && result !== "404")
                            bar.append(button("Back to edit", edit));
                        else
                            bar.append(
                                button("Refresh collection", () =>
                                    location.reload(),
                                ),
                            );
                        return;
                    }
                    changed = true;
                    if (op === "photo") {
                        photo.remove();
                        intro.textContent =
                            "Compare the current photo below with the replacement you chose.";
                    }
                    const known = result === "saved";
                    head.textContent = known
                        ? "Save accepted"
                        : result === "409"
                          ? "Identity or release conflict"
                          : "Outcome uncertain";
                    const evidence = el("div");
                    body.append(evidence);
                    const inspect = async () => {
                        bar.replaceChildren();
                        notice("Reading current record…");
                        evidence.replaceChildren();
                        let found = false;
                        try {
                            found = await reconcile(p, evidence);
                        } catch (e) {
                            evidence.append(el("p", messageOf(e)));
                        }
                        if (!modal.isConnected) return;
                        if (known && found && next) {
                            life.abort();
                            modal.close();
                            modal.remove();
                            active = false;
                            void open("new");
                            return;
                        }
                        notice(
                            (known
                                ? "Save accepted. "
                                : result === "409"
                                  ? "Not accepted. This ID may already exist. Do not create a duplicate. Verify the purchase and release first. "
                                  : "Response lost. Do not resubmit. Compare current values; absence or a newer revision alone cannot prove the outcome. ") +
                                (found
                                    ? "Filters are unchanged; the bottle may be outside these results."
                                    : "Read-back incomplete. Keep the IDs and verify before another change."),
                            result === "uncertain",
                        );
                        locked = false;
                        bar.append(
                            button("Check again", () => {
                                locked = true;
                                void inspect();
                            }),
                            button("Return to collection", close),
                        );
                    };
                    await inspect();
                }
            } catch (e) {
                notice(messageOf(e));
            } finally {
                reviewButton.disabled = false;
            }
        }
        async function mapping(p: Payload) {
            const d = (await request(
                "barcode/check",
                {},
                JSON.stringify({ ...p, release, csrf }),
            )) as { matched: boolean };
            check(typeof d?.matched === "boolean");
            return d.matched
                ? "Exact mapping exists."
                : "No exact mapping found.";
        }
        async function reconcile(p: Payload, out: HTMLElement) {
            if (op === "barcode") {
                out.append(
                    el(
                        "p",
                        desktop
                            ? await mapping(p)
                            : "Mapping check requires the desktop app. Verify there by exact package and code.",
                    ),
                );
                return desktop;
            }
            const record = await request("ui/bottle", selectors({ bottle }));
            validateItem(record);
            check(record.bottle === bottle && record.release === release);
            out.append(
                el("h3", "Current record · " + record.name),
                el(
                    "p",
                    `Bottle revision ${record.revision} · release revision ${record.release_revision} · ${record.archived ? "archived" : "active"} · ${record.retired ? "retired" : "available"} · ${record.status} · ${record.remaining_ml} / ${record.capacity_ml} mL`,
                ),
            );
            const read = async (key: Operation) =>
                request(key, selectors(scope(key, record)));
            if (creating || op === "acquisition")
                out.append(
                    describe(strings(await read("acquisition"), priceKeys)),
                );
            if (op === "metadata")
                out.append(describe(metadata(await read(op))));
            if (op === "release" || op === "new")
                out.append(
                    describe(
                        strings(await read("release"), [
                            ...sharedKeys,
                            "purchases",
                        ]),
                    ),
                );
            if (op === "photo" || (creating && attachment?.())) {
                out.append(photo);
                return (await current(record)) && record.has_photo;
            }
            return true;
        }
        try {
            await prepare();
        } catch (e) {
            notice(messageOf(e));
        }
    }
    return { actions, openNew: () => void open("new") };
}
