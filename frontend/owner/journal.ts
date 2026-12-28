// Closed module supplied by build.mjs. State lives only in the open dialog.
import type { RecordItem, JournalAction, Values } from "./editors";
declare const guardDialog: typeof import("./dialog").guardDialog,
    el: typeof import("./collection").el,
    button: typeof import("./collection").button,
    check: typeof import("./editors").check,
    validField: typeof import("./editors").validField,
    normalizedMetadata: typeof import("./editors").normalizedMetadata,
    displayCost: typeof import("./editors").displayCost,
    priceCurrency: typeof import("./editors").priceCurrency,
    journalValues: typeof import("./editors").journalValues,
    saveOnce: typeof import("./editors").saveOnce,
    matchEntry: typeof import("./editors").matchEntry,
    validateItem: typeof import("./owner").validateItem,
    catalogDiscovery: typeof import("./catalog").catalogDiscovery;

type Entry = { id: string; notes: string | null; date: string | null };
type Note = Entry & {
    rating: string | null;
    date: string;
    tags: string[];
    nose: string | null;
    palate: string | null;
    finish: string | null;
};
type Wish = Entry & {
    name: string;
    brand: string | null;
    release: string | null;
    revision: string | null;
    retired: boolean;
    bottle: string | null;
    priority: string;
    target_minor: string | null;
    currency: string | null;
    rarity: string | null;
    links: string[];
};
declare const canRevisit: typeof import("./editors").canRevisit;
type Receipt = {
    draft: string;
    wish?: string;
    result: string;
    review: HTMLElement;
    revisit: (rows: (Note | Wish)[], more: boolean) => void;
};
const journalLabels: Values = {
    name: "Wish name",
    priority: "Priority",
    rarity: "Rarity",
    date: "Date",
    notes: "Notes",
    links: "Manual references",
    rating: "Rating",
    nose: "Nose",
    palate: "Palate",
    finish: "Finish",
    tags: "Flavor tags",
    capacity_ml: "Capacity · mL",
    location: "Location",
    purchase_date: "Purchase date",
    currency: "Currency · ISO code",
    cost_minor: "Paid",
    target_minor: "Target",
};
function journalPage(value: unknown, history: boolean, before?: string) {
    const page = value as {
        notes?: Note[];
        wishes?: Wish[];
        more: boolean;
        purchase_date?: string;
    };
    const rows = history ? page?.notes : page?.wishes;
    const identity = (s: unknown) =>
        typeof s === "string" && /^[a-f0-9]{32}$/.test(s);
    const optional = (s: unknown) => s === null || typeof s === "string";
    check(
        Array.isArray(rows) &&
            rows.length <= 10 &&
            typeof page.more === "boolean" &&
            (!page.more || rows.length === 10) &&
            (!("purchase_date" in page) ||
                (history && !before && typeof page.purchase_date === "string")),
    );
    for (const r of rows) {
        check(
            r &&
                identity(r.id) &&
                r.id !== before &&
                optional(r.notes) &&
                optional(r.date),
        );
        if (history) {
            check(
                "tags" in r &&
                    Array.isArray(r.tags) &&
                    r.tags.every((t) => typeof t === "string") &&
                    typeof r.date === "string" &&
                    [r.rating, r.nose, r.palate, r.finish].every(optional),
            );
        } else {
            check(
                "links" in r &&
                    Array.isArray(r.links) &&
                    r.links.every((l) => typeof l === "string") &&
                    typeof r.name === "string" &&
                    [r.brand, r.rarity, r.currency, r.target_minor].every(
                        optional,
                    ) &&
                    ["high", "normal", "low"].includes(r.priority) &&
                    typeof r.retired === "boolean" &&
                    (r.bottle === null || identity(r.bottle)) &&
                    ((r.release === null &&
                        r.revision === null &&
                        !r.retired) ||
                        (identity(r.release) &&
                            typeof r.revision === "string" &&
                            /^[1-9]\d{0,18}$/.test(r.revision) &&
                            BigInt(r.revision) <= 9223372036854775807n)),
            );
        }
    }
    return { rows, more: page.more, date: page.purchase_date };
}
export function journal(
    csrf: string,
    expire: () => void,
    refreshShelf: () => void,
    item?: RecordItem,
    start?: JournalAction,
) {
    const modal = el("dialog", "", "journal"),
        head = el("h2"),
        context = el("small"),
        body = el("div"),
        status = el("p"),
        recovery = el("div", "", "views"),
        bar = el("div", "", "bar");
    let history = !!item && start !== "wish",
        changed = false,
        locked = false,
        dirty = false,
        controller: AbortController | undefined,
        receipt: Receipt | undefined;
    const life = new AbortController();
    head.id = "journal-title";
    head.tabIndex = status.tabIndex = -1;
    modal.setAttribute("aria-labelledby", head.id);
    status.id = "journal-status";
    status.setAttribute("role", "status");
    const close = () => {
        controller?.abort();
        life.abort();
        modal.close();
        modal.remove();
    };
    function cancel() {
        if (locked) return;
        const leave = () => {
            close();
            if (changed) refreshShelf();
        };
        if (!dirty && !receipt) {
            leave();
            return;
        }
        const ask = el("dialog");
        const question = receipt
            ? "Leave without verification?"
            : "Discard unsaved changes?";
        ask.setAttribute("aria-label", question);
        const keep = button(receipt ? "Keep checking" : "Keep editing", () =>
            ask.close(),
        );
        ask.append(
            el("p", question),
            el(
                "p",
                receipt
                    ? `Record ${receipt.wish ?? ""} ${receipt.draft} before leaving. The review will be lost. Check saved records before starting another draft.`
                    : "",
            ),
            keep,
            button(receipt ? "Leave recovery" : "Discard", leave),
        );
        ask.onclose = () => ask.remove();
        modal.append(ask);
        ask.showModal();
        keep.focus();
    }
    guardDialog(modal, cancel);
    window.addEventListener("pagehide", close, {
        once: true,
        signal: life.signal,
    });
    window.addEventListener(
        "beforeunload",
        (e) => {
            if (dirty || locked || receipt) e.preventDefault();
        },
        { signal: life.signal },
    );
    const dismiss = button("Close", cancel),
        top = el("div", "", "bar");
    top.append(context, dismiss);
    modal.append(top, head, status, recovery, body, bar);
    document.body.append(modal);
    modal.showModal();
    function screen(title: string, detail: string) {
        recovery.replaceChildren();
        head.textContent = title;
        context.textContent = detail;
        status.textContent = "";
        body.replaceChildren();
        bar.replaceChildren();
        head.focus();
        modal.scrollTop = 0;
    }
    function notice(text: string) {
        status.textContent = text;
        status.focus();
    }
    function primary(label: string, fn: () => void) {
        const b = button(label, fn);
        b.className = "primary";
        return b;
    }
    function purchaseLabel() {
        return `${item!.name} · ${item!.location ?? "Unknown location"} · ${item!.capacity_ml} mL${item!.archived ? " · Archived" : ""}\nBottle ${item!.bottle} · revision ${item!.revision}`;
    }
    const endpoint = () => (history ? "tastings" : "wishlist");
    async function request(
        path: string,
        headers: Values = {},
        payload?: string,
    ) {
        controller?.abort();
        const current = (controller = new AbortController()),
            timer = setTimeout(() => current.abort(), 12000);
        try {
            check(modal.isConnected);
            const response = await fetch("/owner/" + path, {
                credentials: "same-origin",
                mode: "same-origin",
                cache: "no-store",
                redirect: payload ? "manual" : "error",
                signal: current.signal,
                referrer: location.origin + "/",
                referrerPolicy: "same-origin",
                headers: {
                    "X-Caskhead-Csrf": csrf,
                    ...headers,
                    ...(payload ? { "Content-Type": "application/json" } : {}),
                },
                ...(payload ? { method: "POST", body: payload } : {}),
            });
            if (response.status === 401 || response.status === 403) {
                close();
                expire();
                throw Error();
            }
            if (!payload) {
                check(
                    response.status !== 409,
                    "This purchase changed. Reopen it at its current revision.",
                );
                check(
                    response.status === 200 &&
                        response.headers.get("Content-Type")?.split(";")[0] ===
                            "application/json",
                );
                const value: unknown = await response.json();
                check(modal.isConnected && !current.signal.aborted);
                return value;
            }
            return response;
        } finally {
            clearTimeout(timer);
        }
    }
    function facts(entries: [string, string | null][]) {
        const dl = el("dl");
        for (const [key, value] of entries)
            dl.append(
                el("dt", journalLabels[key] ?? key),
                el("dd", value ?? "Unknown"),
            );
        return dl;
    }
    function money(code: string | null, minor: string | null) {
        return code && minor !== null
            ? `${code} ${displayCost(code, minor)}${code === "USD" ? "" : " minor units"}`
            : "Unknown";
    }
    function render(r: Note | Wish) {
        const card = el("section", "", "journal-entry");
        card.tabIndex = -1;
        if ("tags" in r) {
            card.append(
                el("small", r.date),
                el("h3", r.rating === null ? "Unrated" : r.rating + " / 10"),
            );
            for (const k of ["nose", "palate", "finish", "notes"] as const)
                if (r[k])
                    card.append(el("b", journalLabels[k]), el("p", r[k]!));
            const tags = el("div", "", "views");
            for (const t of r.tags) tags.append(el("span", t));
            card.append(tags, el("small", "Tasting ID · " + r.id));
        } else {
            card.append(
                el(
                    "small",
                    `${r.priority} priority · ${r.release ? "Release" : "By name"} · ${money(r.currency, r.target_minor)}`,
                ),
                el("h3", r.name),
            );
            const details = el("details"),
                summary = el("summary", "Private details");
            details.append(
                summary,
                facts([
                    ["Wish ID", r.id],
                    [
                        "Release",
                        r.release
                            ? `${r.brand ?? "Unknown brand"} · ${r.release} · revision ${r.revision}`
                            : "By name",
                    ],
                    ["rarity", r.rarity],
                    ["date", r.date],
                    ["notes", r.notes],
                    ["links", r.links.join("\n") || "None"],
                ]),
            );
            card.append(details);
            if (r.bottle)
                card.append(el("p", "Converted · Bottle ID " + r.bottle));
            else if (r.retired)
                card.append(
                    el("p", "Release retired · conversion unavailable."),
                );
            else if (!receipt) {
                const convert = button("Convert to bottle", () =>
                    draft("convert", r),
                );
                convert.setAttribute(
                    "aria-label",
                    `Convert to bottle · ${r.name} · wish ${r.id}`,
                );
                card.append(convert);
            }
        }
        return card;
    }
    async function list(before?: string) {
        const proof = receipt;
        if (!before) {
            screen(
                history ? "Tasting history" : "Wishlist",
                history ? purchaseLabel() : "Private · All wishes",
            );
            if (proof) body.append(proof.review);
            if (!proof) {
                if (!history)
                    body.append(
                        primary("Add wish by name", () => draft("wish")),
                    );
                else if (!item!.archived)
                    body.append(primary("Add tasting", () => draft("note")));
                else body.append(el("p", "Archived · Read only"));
            }
        }
        // Keep recovery actions beside the outcome, even above a full page of notes.
        recovery.replaceChildren();
        bar.replaceChildren();
        status.textContent = "Reading…";
        body.inert = true;
        try {
            const headers: Values = before
                ? { "X-Caskhead-Before": before }
                : {};
            if (history) {
                headers["X-Caskhead-Bottle"] = item!.bottle;
                headers["X-Caskhead-Revision"] = item!.revision;
            }
            const { rows, more, date } = journalPage(
                await request(endpoint(), headers),
                history,
                before,
            );
            body.inert = false;
            status.textContent = "";
            let first: HTMLElement | undefined, hit: HTMLElement | undefined;
            if (date) body.dataset.purchase = date;
            else if (!before) delete body.dataset.purchase;
            function purchase() {
                body.append(
                    el("p", body.dataset.purchase + " · Purchased", "target"),
                );
                delete body.dataset.purchase;
            }
            for (const r of rows) {
                if (body.dataset.purchase && body.dataset.purchase > r.date!)
                    purchase();
                const entry = render(r);
                first ??= entry;
                if (proof && r.id === (proof.wish ?? proof.draft)) {
                    hit = entry;
                    entry.classList.add("matched");
                }
                body.append(entry);
            }
            if (!more && body.dataset.purchase) purchase();
            if (!rows.length)
                body.append(
                    el("p", history ? "No tastings yet." : "No wishes yet."),
                );
            if (proof) {
                const outcome = matchEntry(rows, proof.draft, proof.wish);
                if (outcome === "found") {
                    if (proof.wish) changed = true;
                    receipt = undefined;
                    proof.review.remove();
                    notice(
                        (proof.result === "409"
                            ? "Identity already present. Check details. "
                            : "Verified · ") +
                            (proof.wish
                                ? "Linked bottle "
                                : history
                                  ? "Tasting "
                                  : "Wish ") +
                            proof.draft.slice(-32),
                    );
                    if (hit)
                        hit.querySelector("details")?.setAttribute("open", "");
                    recovery.append(button("Back to newest", () => list()));
                    if (hit)
                        recovery.append(
                            button("Show saved entry", () => hit!.focus()),
                        );
                } else {
                    const reason =
                        outcome === "other"
                            ? "Converted elsewhere · different bottle."
                            : proof.result === "409"
                              ? "Conflict · target changed or identity already used."
                              : "Save not verified.";
                    notice(
                        `${reason} Check ${proof.wish ? "wish " + proof.wish + " and bottle " : history ? "tasting " : "wish "}${proof.draft.slice(-32)}. Do not resubmit.`,
                    );
                    if (outcome === "other") changed = true;
                    if (hit)
                        hit.querySelector("details")?.setAttribute("open", "");
                    proof.revisit(rows, more);
                    recovery.append(button("Check again", () => list()));
                }
            } else if (before) first?.focus();
            if (more) {
                const cursor = rows.at(-1)!.id;
                const older = button(
                    history ? "Older tastings" : "Older wishes",
                    () => list(cursor),
                );
                (receipt ? recovery : bar).append(older);
            }
            if (before && !proof) bar.append(button("Newest", () => list()));
        } catch (e) {
            body.inert = false;
            if (!modal.isConnected) return;
            notice(
                (e instanceof Error && e.message.startsWith("This purchase")
                    ? e.message
                    : "Read unavailable.") +
                    (proof
                        ? ` Check ${proof.wish ?? ""} ${proof.draft.slice(-32)} before any new submission.`
                        : ""),
            );
            bar.append(button("Retry read", () => list()));
            if (history)
                bar.append(
                    button("Read current purchase", async () => {
                        bar.inert = body.inert = true;
                        try {
                            const updated = await request("ui/bottle", {
                                "X-Caskhead-Bottle": item!.bottle,
                            });
                            validateItem(updated);
                            check(updated.bottle === item!.bottle);
                            changed = true;
                            item = updated;
                            bar.inert = false;
                            void list();
                        } catch {
                            bar.inert = body.inert = false;
                            notice(
                                "Cannot refresh. Check the original view. " +
                                    (proof?.draft ?? ""),
                            );
                        }
                    }),
                );
        }
    }
    async function draft(
        action: JournalAction,
        wish?: Wish,
        fromRelease = false,
    ) {
        const tasting = action === "note",
            convert = action === "convert",
            linked = fromRelease;
        history = tasting;
        const title = tasting
            ? "Add tasting"
            : convert
              ? "Convert to bottle"
              : "Add wish";
        const target = () =>
            tasting
                ? purchaseLabel()
                : convert
                  ? `${wish!.name} · Wish ${wish!.id}\n${wish!.release ? "Release " + wish!.release + " · revision " + wish!.revision : "New release by name"} · Sealed`
                  : linked
                    ? `${item!.name} · Release ${item!.release} · revision ${item!.release_revision}`
                    : "Wishlist · By name";
        screen(title, target());
        status.textContent = "Preparing draft…";
        let id: string;
        try {
            const keys = (await request("ui/drafts")) as Values;
            const pair = convert && !wish!.release;
            id = keys[pair ? "new" : "reuse"]!;
            const uuid = /^[a-f0-9]{12}4[a-f0-9]{3}[89ab][a-f0-9]{15}$/;
            check(
                typeof id === "string" &&
                    id.length === (pair ? 64 : 32) &&
                    uuid.test(id.slice(-32)) &&
                    (!pair || uuid.test(id.slice(0, 32))),
            );
        } catch {
            notice("Draft unavailable. Close and try again.");
            return;
        }
        const form = el("div", "", "edit-grid"),
            controls = new Map<
                string,
                HTMLInputElement | HTMLTextAreaElement | HTMLSelectElement
            >();
        form.oninput = ({ target }) => {
            dirty = true;
            if (
                target instanceof HTMLElement &&
                target.hasAttribute("aria-invalid")
            ) {
                target.removeAttribute("aria-invalid");
                target.removeAttribute("aria-describedby");
                status.textContent = "";
            }
        };
        function field(key: string, label = journalLabels[key], area = false) {
            const wrap = el("label", label),
                input = area
                    ? el("textarea")
                    : key === "priority"
                      ? el("select")
                      : el("input");
            if (input instanceof HTMLSelectElement)
                for (const v of ["normal", "high", "low"])
                    input.append(el("option", v));
            if (area || key === "name") wrap.className = "wide";
            input.autocomplete = "off";
            input.spellcheck = false;
            input.name = key;
            controls.set(key, input);
            wrap.append(input);
            form.append(wrap);
            return input;
        }
        let editing = -1;
        let tags: string[] = [],
            pending: HTMLInputElement | undefined;
        if (tasting) {
            field("date", "Date · YYYY-MM-DD");
            const rating = field("rating", "Rating · 0–10 or unrated");
            rating.inputMode = "decimal";
            form.append(
                button("Clear rating", () => {
                    rating.value = "";
                    rating.dispatchEvent(new Event("input", { bubbles: true }));
                    rating.focus();
                }),
            );
            for (const k of ["nose", "palate", "finish", "notes"])
                field(k, journalLabels[k], true);
            const tagList = el("div", "", "views"),
                wrap = el("label", "Flavor tag · up to 32"),
                entry = (pending = el("input")),
                feedback = el("small");
            entry.autocomplete = "off";
            entry.name = "tag";
            feedback.setAttribute("aria-live", "polite");
            wrap.append(entry);
            function chips() {
                tagList.replaceChildren();
                tags.forEach((t, n) => {
                    const chip = el("div", "", "views");
                    chip.append(
                        button("Rename " + t, () => {
                            if (entry.value) {
                                feedback.textContent =
                                    "Finish the current tag first.";
                                return;
                            }
                            editing = n;
                            entry.value = t;
                            save.textContent = "Update tag";
                            entry.select();
                        }),
                        button("Remove " + t, () => {
                            if (editing >= 0) {
                                feedback.textContent =
                                    "Finish the current tag first.";
                                return;
                            }
                            dirty = true;
                            tags.splice(n, 1);
                            chips();
                            entry.focus();
                        }),
                    );
                    tagList.append(chip);
                });
                feedback.textContent = tags.length + " of 32 tags";
            }
            function reset() {
                entry.value = "";
                editing = -1;
                save.textContent = "Add tag";
                chips();
                entry.focus();
            }
            const save = button("Add tag", () => {
                const tag = normalizedMetadata([entry.value], []).tags[0]!;
                if (
                    !validField(tag, 64) ||
                    tags.some((x, n) => x === tag && n !== editing) ||
                    (editing < 0 && tags.length >= 32)
                ) {
                    feedback.textContent =
                        "Use a unique, nonblank tag up to 64 bytes (32 tags maximum).";
                    return;
                }
                dirty = true;
                tags[editing < 0 ? tags.length : editing] = tag;
                reset();
            });
            entry.onkeydown = (e) => {
                if (e.key === "Enter" && !e.isComposing) {
                    e.preventDefault();
                    save.click();
                }
            };
            form.append(wrap, el("div", "", "views"), tagList, feedback);
            wrap.nextElementSibling!.append(save, button("Cancel tag", reset));
        } else {
            if (convert) {
                form.append(
                    el(
                        "p",
                        "Enter actual purchase terms. No target price or wish date is carried over.",
                    ),
                );
                field("capacity_ml").inputMode = "numeric";
                field("location");
                field("purchase_date", "Purchase date · YYYY-MM-DD");
            } else {
                if (!linked) field("name");
                field("priority");
                field("rarity");
                field("date", "Wish date · YYYY-MM-DD");
            }
            const currency = field("currency"),
                amount = field("price", "Price");
            currency.value = priceCurrency();
            amount.inputMode = "decimal";
            const sync = () => {
                currency.disabled = !!amount.value;
                amount.disabled = !/^[A-Z]{3}$/.test(currency.value);
                amount.parentElement!.firstChild!.textContent =
                    (convert ? "Paid" : "Target") +
                    (currency.value === "USD"
                        ? " · USD dollars and cents"
                        : " · minor units");
            };
            currency.oninput = amount.oninput = sync;
            sync();
            form.append(
                el(
                    "small",
                    "Blank is unknown. Zero is free. Clear price to change currency.",
                ),
            );
            if (!convert) {
                field("notes", "Notes", true);
                field(
                    "links",
                    "Manual references · up to 16 HTTP or HTTPS lines, saved as text only",
                    true,
                );
            }
        }
        const catalog =
            convert || (action === "wish" && !linked)
                ? catalogDiscovery(
                      convert ? "convert" : "wish",
                      csrf,
                      life.signal,
                      () => {
                          close();
                          expire();
                      },
                      (key) =>
                          convert && key !== "capacity_ml"
                              ? undefined
                              : controls.get(key)?.value,
                      (values) => {
                          for (const [key, value] of Object.entries(values)) {
                              const control = controls.get(key)!;
                              control.value = value;
                              control.dispatchEvent(
                                  new Event("input", { bubbles: true }),
                              );
                          }
                      },
                      () =>
                          controls
                              .get(convert ? "capacity_ml" : "name")
                              ?.focus(),
                  )
                : undefined;
        function edit() {
            screen(title, target());
            body.append(...(catalog ? [catalog.view] : []), form);
            bar.append(button("Cancel", cancel), primary("Review", review));
        }
        function review() {
            let invalid: HTMLElement | undefined = pending;
            for (const c of [...controls.values(), pending]) {
                c?.removeAttribute("aria-invalid");
                c?.removeAttribute("aria-describedby");
            }
            try {
                check(
                    !pending?.value && editing < 0,
                    "Add or cancel the pending tag.",
                );
                const values = Object.fromEntries(
                    Array.from(controls, ([k, c]) => [k, c.value]),
                );
                const p = journalValues(
                    action,
                    values,
                    tags,
                    (key) => (invalid = controls.get(key)),
                );
                const reviewedRevision = item?.revision;
                const scope = tasting
                    ? { bottle: item!.bottle, revision: item!.revision }
                    : convert
                      ? {
                            wish: wish!.id,
                            release: wish!.release,
                            revision: wish!.revision,
                        }
                      : linked
                        ? {
                              release: item!.release,
                              revision: item!.release_revision,
                          }
                        : {};
                const payload = JSON.stringify({
                    ...p,
                    ...scope,
                    csrf,
                    confirm: true,
                    draft: id,
                });
                catalog?.reset();
                screen("Review · " + title, target());
                const terms = Object.entries(p)
                    .filter(([k]) => k !== "currency")
                    .map(([k, v]): [string, string] => [
                        k,
                        k.endsWith("_minor")
                            ? money(values.currency!, String(v))
                            : Array.isArray(v)
                              ? v.join("\n") || "None"
                              : v === null
                                ? "Unrated"
                                : String(v) || "Unknown",
                    ]);
                if (!tasting && !values.price)
                    terms.push([convert ? "Paid" : "Target", "Unknown"]);
                body.append(
                    facts(terms),
                    el(
                        "small",
                        (convert ? "New bottle · " : "Draft · ") +
                            id.slice(-32),
                    ),
                );
                const submit = saveOnce(
                    async () =>
                        (await request(
                            convert ? "wishlist/convert" : endpoint(),
                            {},
                            payload,
                        )) as Response,
                );
                const confirm = primary(
                    tasting
                        ? "Save tasting"
                        : convert
                          ? "Confirm conversion"
                          : "Save wish",
                    async () => {
                        if (locked || !confirm.isConnected) return;
                        locked = true;
                        bar.replaceChildren();
                        dismiss.disabled = true;
                        notice("Saving once…");
                        const result = await submit();
                        locked = false;
                        dismiss.disabled = false;
                        if (!modal.isConnected || !result) return;
                        if (
                            ["400", "404", "413", "415", "422", "429"].includes(
                                result,
                            )
                        ) {
                            notice(
                                result === "429"
                                    ? "Not saved. The service is busy. Wait before reviewing again."
                                    : result === "413"
                                      ? "Not saved. Shorten the text before reviewing again."
                                      : "Not saved. Check the date, amounts, text limits and current target.",
                            );
                            bar.append(button("Back to edit", edit));
                            return;
                        }
                        dirty = false;
                        const snapshot = el("details");
                        snapshot.append(
                            el("summary", "Submitted review"),
                            el("p", target()),
                            facts(terms),
                        );
                        receipt = {
                            draft: id,
                            result,
                            review: snapshot,
                            revisit(rows, more) {
                                const current = rows.find(
                                    (r): r is Wish =>
                                        "links" in r && r.id === wish?.id,
                                );
                                const newer = tasting
                                    ? !more &&
                                      !item!.archived &&
                                      item!.revision !== reviewedRevision
                                    : !!(
                                          current &&
                                          !current.retired &&
                                          current.release === wish?.release &&
                                          current.revision !== wish?.revision
                                      );
                                if (
                                    !canRevisit(
                                        result,
                                        matchEntry(rows, id, wish?.id),
                                        newer,
                                    )
                                )
                                    return;
                                recovery.append(
                                    button("Edit with current revision", () => {
                                        if (current) wish = current;
                                        receipt = undefined;
                                        dirty = true;
                                        edit();
                                        notice(
                                            "Target changed. Review the current details before confirming again.",
                                        );
                                    }),
                                );
                            },
                            ...(wish ? { wish: wish.id } : {}),
                        };
                        void list();
                    },
                );
                bar.append(button("Back to edit", edit), confirm);
            } catch (e) {
                notice(e instanceof Error ? e.message : "Check fields.");
                invalid?.setAttribute("aria-invalid", "true");
                invalid?.setAttribute("aria-describedby", status.id);
                invalid?.focus();
            }
        }
        edit();
    }
    if (start) void draft(start, undefined, start === "wish" && !!item);
    else void list();
}
