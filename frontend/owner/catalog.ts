// Closed owner bundle (build.mjs). Catalog state belongs only to the current draft.
declare const el: typeof import("./collection").el,
    button: typeof import("./collection").button,
    labels: typeof import("./editors").labels;

type CatalogPurpose = "bottle" | "wish" | "convert";
type CatalogSource = {
    id: string;
    title: string;
    url: string;
    license: string;
    changes: string;
};
type CatalogEntry = {
    id: string;
    source: string;
    family: string;
    name: string;
    brand?: string | null;
    kind?: string | null;
    distillery?: string | null;
    age_years?: number | null;
    abv_bp?: number | null;
    batch?: string | null;
    year?: number | null;
    mash_bill?: string | null;
    cask?: string | null;
    package_ml?: number | null;
    gtin14?: string | null;
    template?: boolean;
};
type CatalogEvidence = { shelf: boolean; wish: boolean; conflict: boolean };
type CatalogPage = {
    comparison?: CatalogEvidence[];
    version: string;
    sources: CatalogSource[];
    entries: CatalogEntry[];
    total: number;
    page: number;
};
const catalogPageSize = 10;
const catalogEncoder = new TextEncoder();
const catalogId = (v: unknown): v is string =>
    typeof v === "string" && /^[A-Za-z0-9._:-]{1,128}$/.test(v);
const catalogText = (v: unknown, max = 512): v is string =>
    typeof v === "string" &&
    /\P{White_Space}/u.test(v) &&
    !/[\p{Cc}\uD800-\uDFFF]/u.test(v) &&
    catalogEncoder.encode(v).length <= max;
const catalogInteger = (v: unknown, min: number, max: number): v is number =>
    typeof v === "number" && Number.isInteger(v) && v >= min && v <= max;
const catalogRecord = (v: unknown): v is Record<string, unknown> =>
    !!v && typeof v === "object" && !Array.isArray(v);
const catalogTextKeys = [
    "brand",
    "kind",
    "distillery",
    "batch",
    "mash_bill",
    "cask",
];
const catalogBounds = {
    age_years: [0, 255],
    abv_bp: [0, 10000],
    year: [1000, 9999],
    package_ml: [1, 100000],
} as const;
const catalogEntryKeys = new Set([
    "id",
    "source",
    "family",
    "name",
    "gtin14",
    "template",
    ...catalogTextKeys,
    ...Object.keys(catalogBounds),
]);
function catalogGtin(v: unknown) {
    return (
        typeof v === "string" &&
        /^[0-9]{14}$/.test(v) &&
        Array.from(v, (digit, n) => Number(digit) * (n % 2 ? 1 : 3)).reduce(
            (sum, n) => sum + n,
            0,
        ) %
            10 ===
            0
    );
}

export function decodeCatalogPage(value: unknown, page: number): CatalogPage {
    const bad = () => Error("Unexpected catalog response.");
    if (
        !catalogRecord(value) ||
        Object.keys(value).length !==
            (Object.hasOwn(value, "comparison") ? 6 : 5) ||
        !catalogId(value.version) ||
        value.page !== page ||
        !catalogInteger(value.total, 0, 40000) ||
        !Array.isArray(value.sources) ||
        value.sources.length > 16 ||
        value.sources.length === 0 ||
        !Array.isArray(value.entries) ||
        value.entries.length !==
            Math.max(
                0,
                Math.min(
                    catalogPageSize,
                    value.total - (page - 1) * catalogPageSize,
                ),
            )
    )
        throw bad();
    if (
        Object.hasOwn(value, "comparison") &&
        (!Array.isArray(value.comparison) ||
            value.comparison.length !== value.entries.length ||
            value.comparison.some(
                (item: unknown) =>
                    !catalogRecord(item) ||
                    Object.keys(item).length !== 3 ||
                    ![item.shelf, item.wish, item.conflict].every(
                        (flag) => typeof flag === "boolean",
                    ),
            ))
    )
        throw bad();
    const sources = new Set<string>();
    for (const s of value.sources as unknown[]) {
        if (
            !catalogRecord(s) ||
            Object.keys(s).length !== 5 ||
            !catalogId(s.id) ||
            sources.has(s.id) ||
            !catalogText(s.title) ||
            !catalogText(s.license) ||
            !catalogText(s.changes, 2048) ||
            !catalogText(s.url, 2048) ||
            s.url.slice(0, 8).toLowerCase() !== "https" + "://"
        )
            throw bad();
        sources.add(s.id);
    }
    const ids = new Set<string>();
    for (const entry of value.entries as unknown[]) {
        if (
            !catalogRecord(entry) ||
            Object.keys(entry).some((k) => !catalogEntryKeys.has(k)) ||
            !catalogId(entry.source) ||
            !sources.has(entry.source) ||
            !catalogId(entry.id) ||
            !entry.id.startsWith(entry.source + ":") ||
            entry.id.length <= entry.source.length + 1 ||
            ids.has(entry.id) ||
            !catalogId(entry.family) ||
            !entry.family.startsWith(entry.source + ":") ||
            entry.family.length <= entry.source.length + 1 ||
            !catalogText(entry.name) ||
            catalogTextKeys.some(
                (k) => entry[k] != null && !catalogText(entry[k]),
            ) ||
            Object.entries(catalogBounds).some(
                ([k, [min, max]]) =>
                    entry[k] != null && !catalogInteger(entry[k], min, max),
            ) ||
            (entry.gtin14 != null && !catalogGtin(entry.gtin14)) ||
            (entry.template !== undefined &&
                typeof entry.template !== "boolean")
        )
            throw bad();
        ids.add(entry.id);
    }
    return value as CatalogPage;
}

export function catalogSignal(entry: CatalogEntry, evidence?: CatalogEvidence) {
    if (!evidence) return { label: "", explore: false };
    const label = [
        evidence.shelf && "Possible shelf match",
        evidence.wish && "Possible wish match",
        evidence.conflict && "Similar name, different batch or year",
    ]
        .filter(Boolean)
        .join(" · ");
    return { label, explore: !label && !entry.template };
}

type CatalogFilters = { year?: string; package_ml?: string };
class CatalogFilterError extends Error {
    field: keyof CatalogFilters;
    constructor(field: keyof CatalogFilters) {
        const [min, max] = catalogBounds[field];
        const label = field === "year" ? "Release year" : "Package size";
        super(
            `${label} must be ${min} to ${max}, using digits 0–9 without leading zeros.`,
        );
        this.field = field;
    }
}
function catalogFilter(filters: CatalogFilters, field: keyof CatalogFilters) {
    const raw = filters[field];
    if (!raw) return;
    const [min, max] = catalogBounds[field];
    if (!/^[1-9][0-9]*$/.test(raw) || !catalogInteger(Number(raw), min, max))
        throw new CatalogFilterError(field);
    return Number(raw);
}

export function catalogReader(csrf: string, expire: () => void) {
    let active: AbortController | undefined,
        ended = false;
    function cancel() {
        const pending = active;
        active = undefined;
        pending?.abort();
    }
    async function load(
        origin: string,
        q: string,
        page: number,
        filters: CatalogFilters = {},
    ) {
        cancel();
        if (ended) return;
        if (catalogEncoder.encode(q).length > 128)
            throw Error("Keep the catalog search to 128 bytes or fewer.");
        const year = catalogFilter(filters, "year");
        const package_ml = catalogFilter(filters, "package_ml");
        const current = (active = new AbortController());
        const timer = setTimeout(() => current.abort(), 12000);
        const unavailable =
            "Catalog lookup unavailable. Try again or enter details manually.";
        try {
            const response = await fetch("/owner/ui/catalog", {
                method: "POST",
                body: JSON.stringify({ q, page, year, package_ml }),
                credentials: "same-origin",
                mode: "same-origin",
                cache: "no-store",
                redirect: "error",
                referrer: origin + "/",
                referrerPolicy: "same-origin",
                signal: current.signal,
                headers: {
                    "Content-Type": "application/json",
                    "X-Caskhead-Csrf": csrf,
                    "X-Caskhead-Compare": "1",
                },
            });
            if (active !== current) return;
            if (response.status === 401 || response.status === 403) {
                ended = true;
                expire();
                return;
            }
            if (response.status === 503)
                throw new CatalogLookupError(
                    "No usable local catalog is configured. You can still enter details manually.",
                );
            if (response.status === 400)
                throw new CatalogLookupError(
                    "Catalog search rejected. Check your search or enter details manually.",
                );
            if (
                response.status !== 200 ||
                response.headers.get("Content-Type")?.split(";")[0] !==
                    "application/json"
            )
                throw Error(unavailable);
            const value: unknown = await response.json();
            if (active !== current) return;
            if (current.signal.aborted) throw Error(unavailable);
            return decodeCatalogPage(value, page);
        } catch (error) {
            if (active !== current) return;
            if (error instanceof CatalogLookupError) throw error;
            throw Error(unavailable);
        } finally {
            clearTimeout(timer);
            if (active === current) active = undefined;
        }
    }
    return { load, cancel };
}
class CatalogLookupError extends Error {}

function catalogFacts(entry: CatalogEntry): [string, string][] {
    const pairs: [string, string | null | undefined][] = [
        ["Brand", entry.brand],
        ["Type", entry.kind],
        ["Distillery", entry.distillery],
        ["Age", entry.age_years == null ? null : `${entry.age_years} years`],
        ["ABV", entry.abv_bp == null ? null : `${entry.abv_bp / 100}%`],
        ["Batch", entry.batch],
        ["Release year", entry.year?.toString()],
        ["Mash bill", entry.mash_bill],
        ["Cask", entry.cask],
        ["Package", entry.package_ml == null ? null : `${entry.package_ml} mL`],
        ["GTIN-14", entry.gtin14],
    ];
    return pairs.filter((pair): pair is [string, string] => pair[1] != null);
}
function catalogEdition(entry: CatalogEntry) {
    if (!entry.batch) return entry.name;
    const tokens = (s: string) =>
        s
            .toLowerCase()
            .match(/[\p{L}\p{N}]+/gu)
            ?.join(" ") ?? "";
    const batch = tokens(entry.batch),
        name = tokens(entry.name);
    const suffix = ` · ${/^batch\b/i.test(entry.batch) ? "" : "Batch "}${entry.batch}`;
    const qualified = entry.name + suffix;
    const batchToken = batch.replace(/^batch /, "");
    if (
        (batchToken && ` ${name} `.includes(` batch ${batchToken} `)) ||
        (/\d/.test(batchToken) &&
            /\D/.test(batchToken) &&
            ` ${name} `.includes(` ${batchToken} `)) ||
        catalogEncoder.encode(qualified).length > 512
    )
        return entry.name;
    return qualified;
}
function catalogCredit(source: CatalogSource, version: string) {
    return `${source.title} · ${source.license} · snapshot ${version}`;
}

// Edition-specific facts are always opt-in, even in a blank draft.
const editionFields = {
    age_years: "age_years",
    abv_bp: "abv_bp",
    batch: "batch",
    release_year: "year",
    mash_bill: "mash_bill",
    cask: "cask",
} as const;

export function catalogPrefill(
    purpose: CatalogPurpose,
    entry: CatalogEntry,
    source: CatalogSource,
    version: string,
): Record<string, string> {
    // Conversion keeps the wish's release target and all actual purchase terms.
    if (purpose === "convert")
        return !entry.template && entry.package_ml != null
            ? { capacity_ml: String(entry.package_ml) }
            : {};
    const name = catalogEdition(entry);
    if (purpose === "bottle") {
        const values: Record<string, string> = {
            name,
            ...(entry.brand ? { brand: entry.brand } : {}),
            ...(entry.kind ? { kind: entry.kind } : {}),
            ...(entry.package_ml
                ? { capacity_ml: String(entry.package_ml) }
                : {}),
        };
        if (!entry.template)
            for (const [key, fact] of Object.entries(editionFields)) {
                const value = entry[fact];
                if (value != null) values[key] = String(value);
            }
        return values;
    }
    return {
        name,
        notes: [
            entry.template
                ? "Local catalog template (not a verified edition)"
                : "Local catalog context",
            ...catalogFacts(entry).map(([key, value]) => `${key}: ${value}`),
            `Source: ${catalogCredit(source, version)}`,
            `Source reference: ${source.url}`,
            `Changes: ${source.changes}`,
            `Catalog entry: ${entry.id}`,
        ].join("\n"),
    };
}

type CatalogChoice = {
    key: string;
    before: string;
    after: string;
    selected: boolean;
};
type CatalogFieldReader = (key: string) => string | undefined;
export function catalogChoices(
    values: Record<string, string>,
    read: CatalogFieldReader,
    purpose: CatalogPurpose,
): CatalogChoice[] {
    return Object.entries(values).flatMap(([key, value]) => {
        const before = read(key);
        if (before === undefined || before === value) return [];
        const notes = key === "notes";
        if (notes && before.endsWith("\n\n" + value)) return [];
        const after = notes && before ? before + "\n\n" + value : value;
        if (notes && catalogEncoder.encode(after).length > 16384) return [];
        const selected =
            purpose !== "convert" &&
            !notes &&
            !before &&
            !Object.hasOwn(editionFields, key);
        return [{ key, before, after, selected }];
    });
}
export function catalogChanges(
    choices: CatalogChoice[],
    read: CatalogFieldReader,
) {
    if (choices.some(({ key, before }) => read(key) !== before)) return null;
    return Object.fromEntries(choices.map(({ key, after }) => [key, after]));
}

export function catalogDiscovery(
    purpose: CatalogPurpose,
    csrf: string,
    life: AbortSignal,
    expire: () => void,
    read: CatalogFieldReader,
    apply: (values: Record<string, string>) => void,
    manual: () => void,
) {
    const reader = catalogReader(csrf, expire);
    const converting = purpose === "convert";
    const view = el("section", "", "catalog-discovery"),
        heading = el("h3", "Local catalog"),
        panel = el("div", "", "catalog-panel"),
        searchForm = el("form", "", "catalog-search"),
        label = el("label", "Catalog search"),
        query = el("input"),
        filters = el("details"),
        controls = el("div", "", "catalog-filters"),
        year = el("input"),
        size = el("input"),
        searchButton = el("button", "Search catalog"),
        status = el("p"),
        copied = el("p"),
        results = el("div"),
        review = el("div"),
        toggle = button("Browse local catalog", () => {
            if (!panel.hidden) return reset();
            panel.hidden = false;
            copied.textContent = "";
            toggle.textContent = "Hide local catalog";
            toggle.setAttribute("aria-expanded", "true");
            query.focus();
            void search("", 1);
        });
    let pending: ReturnType<typeof reader.load> | undefined;
    panel.id = `catalog-panel-${purpose}`;
    panel.hidden = true;
    heading.id = `catalog-heading-${purpose}`;
    view.setAttribute("aria-labelledby", heading.id);
    toggle.setAttribute("aria-controls", panel.id);
    toggle.setAttribute("aria-expanded", "false");
    query.type = "search";
    query.name = "catalog-query";
    query.autocomplete = "off";
    query.spellcheck = false;
    query.setAttribute("aria-describedby", `catalog-help-${purpose}`);
    searchButton.type = "submit";
    const help = el(
        "small",
        "Search by name, type, brand, batch or distillery, or enter UPC/EAN digits with leading zeros. Leave blank to browse. No online lookup.",
    );
    help.id = `catalog-help-${purpose}`;
    status.id = `catalog-status-${purpose}`;
    status.setAttribute("role", "status");
    copied.setAttribute("role", "status");
    label.append(query);
    for (const [text, input] of [
        ["Release year", year],
        ["Package size (mL)", size],
    ] as const) {
        const field = el("label", text);
        input.inputMode = "numeric";
        input.autocomplete = "off";
        field.append(input);
        controls.append(field);
    }
    controls.append(
        button("Clear filters", () => {
            year.value = size.value = "";
            void search(query.value.trim(), 1);
        }),
    );
    filters.append(el("summary", "Catalog filters"), controls);
    searchForm.append(label, help, filters, searchButton);
    panel.append(
        button("Enter manually", () => {
            reset();
            manual();
        }),
        searchForm,
        status,
        results,
        review,
    );
    view.append(
        heading,
        el(
            "p",
            converting
                ? "Package size reference only. Choose a match and verify the capacity on your bottle, or enter it manually. This does not change the wish or link a release."
                : "Find a reference bottle and review suggested details, or fill in the form below.",
        ),
        toggle,
        panel,
        copied,
    );
    life.addEventListener("abort", reset, { once: true });

    function clear() {
        pending = undefined;
        reader.cancel();
        for (const input of [year, size]) {
            input.removeAttribute("aria-invalid");
            input.removeAttribute("aria-describedby");
        }
        results.replaceChildren();
        review.replaceChildren();
        results.hidden = searchForm.hidden = false;
    }
    // Leaving the edit screen drops the query, choices and in-flight lookup.
    function reset() {
        clear();
        panel.hidden = true;
        toggle.textContent = "Browse local catalog";
        toggle.setAttribute("aria-expanded", "false");
        status.textContent = copied.textContent = query.value = "";
        filters.open = false;
        year.value = size.value = "";
    }
    searchForm.oninput = () => {
        clear();
        status.textContent = "Run search to see matches.";
    };
    searchForm.onsubmit = (e) => {
        e.preventDefault();
        void search(query.value.trim(), 1, {
            year: year.value,
            package_ml: size.value,
        });
    };

    async function search(
        q: string,
        page: number,
        applied: CatalogFilters = {},
    ) {
        if (life.aborted || !view.isConnected || panel.hidden) return;
        clear();
        status.textContent = "Reading local catalog…";
        const request = (pending = reader.load(
            location.origin,
            q,
            page,
            applied,
        ));
        const current = () =>
            pending === request &&
            !life.aborted &&
            view.isConnected &&
            !panel.hidden;
        try {
            const value = await request;
            if (!value || !current()) return;
            const { version, total, entries } = value;
            const maxPage = Math.max(1, Math.ceil(total / catalogPageSize));
            status.textContent = entries.length
                ? `${total} ${total === 1 ? "match" : "matches"} · Page ${page} of ${maxPage}. ${total > 1 ? "Compare entries before choosing. " : ""}No entry is selected automatically.`
                : "No matches on this page. Try another search or enter details manually.";
            const active = [
                applied.year && `Release year: ${applied.year}`,
                applied.package_ml && `Package size: ${applied.package_ml} mL`,
            ].filter(Boolean);
            if (active.length)
                results.append(
                    el(
                        "p",
                        `${active.join(" · ")}. Filtered matches are not proof of identity.`,
                    ),
                );
            const list = el("ul", "", "catalog-results");
            const excluded: HTMLElement[] = [];
            for (const [index, entry] of entries.entries()) {
                const signal = catalogSignal(entry, value.comparison?.[index]);
                const source = value.sources.find(
                    (s) => s.id === entry.source,
                )!;
                const row = el("li", "", "catalog-result"),
                    name = catalogEdition(entry),
                    choose = button("Review match", () => {
                        if (choose.isConnected && !results.hidden)
                            reviewEntry(
                                entry,
                                source,
                                version,
                                choose,
                                signal.label,
                            );
                    });
                choose.setAttribute(
                    "aria-label",
                    `Review match: ${name} · ${entry.package_ml ?? "unknown"} mL · ${source.title} · ${entry.id}`,
                );
                const context = [
                    entry.brand,
                    entry.kind,
                    entry.distillery,
                    entry.batch ? `Batch ${entry.batch}` : null,
                    entry.year,
                    entry.package_ml ? `${entry.package_ml} mL` : null,
                    entry.abv_bp == null ? null : `${entry.abv_bp / 100}% ABV`,
                    entry.gtin14 ? `GTIN ${entry.gtin14}` : null,
                ]
                    .filter((v) => v != null)
                    .join(" · ");
                row.append(
                    el("h4", name),
                    el("p", context),
                    el(
                        "small",
                        entry.template
                            ? "Template · not a verified edition"
                            : "Catalog entry · verify edition on label",
                    ),
                    el(
                        "small",
                        `${catalogCredit(source, version)} · ${entry.id}`,
                    ),
                    choose,
                );
                if (signal.label)
                    row.insertBefore(el("p", signal.label), choose);
                if (!signal.explore) excluded.push(row);
                list.append(row);
            }
            if (entries.length && value.comparison) {
                const hint = el(
                    "p",
                    "Name comparison only, checking batch and year when known. A missing flag does not mean a bottle is missing. Explore hides flagged names and templates on this page only.",
                );
                const show = "Explore other names on this page";
                let exploring = false;
                const original = status.textContent;
                const filter = button(show, () => {
                    exploring = !exploring;
                    for (const row of excluded) row.hidden = exploring;
                    filter.textContent = exploring
                        ? "Show all on this page"
                        : show;
                    status.textContent = exploring
                        ? `${entries.length - excluded.length} shown on page ${page} of ${maxPage}. Compare the labels before choosing.`
                        : original;
                });
                results.append(hint, filter);
            } else if (entries.length) {
                results.append(
                    el(
                        "p",
                        "Shelf and wish comparison unavailable. Check your collection and wishes manually.",
                    ),
                );
            }
            if (entries.length) results.append(list);
            const pages = el("div", "", "views");
            function go(next: number) {
                query.focus();
                void search(q, next, applied);
            }
            if (page > 1)
                pages.append(
                    button("Previous catalog page", () => go(page - 1)),
                );
            if (page < maxPage)
                pages.append(button("Next catalog page", () => go(page + 1)));
            if (pages.childElementCount) results.append(pages);
        } catch (error) {
            if (!current()) return;
            status.textContent =
                error instanceof Error
                    ? error.message
                    : "Catalog unavailable. Enter details manually.";
            if (error instanceof CatalogFilterError) {
                filters.open = true;
                const input = error.field === "year" ? year : size;
                input.setAttribute("aria-invalid", "true");
                input.setAttribute("aria-describedby", status.id);
                input.focus();
            }
        } finally {
            if (pending === request) pending = undefined;
        }
    }

    function reviewEntry(
        entry: CatalogEntry,
        source: CatalogSource,
        version: string,
        choose: HTMLButtonElement,
        signal: string,
    ) {
        const title = el("h4", "Review catalog match"),
            facts = el("dl"),
            proposed = catalogPrefill(purpose, entry, source, version),
            fields = el("fieldset", "", "catalog-fields");
        title.tabIndex = -1;
        results.hidden = searchForm.hidden = true;
        status.textContent = "";
        for (const [key, value] of [
            ["Edition", catalogEdition(entry)],
            ...catalogFacts(entry),
            ["Catalog entry", entry.id],
            ["Product family", entry.family],
            ["Source", catalogCredit(source, version)],
            ["Source reference (text only)", source.url],
            ["Changes", source.changes],
        ])
            facts.append(el("dt", key), el("dd", value));
        fields.append(el("legend", "Select details to copy"));
        const names: Record<string, string> = {
            ...labels,
            name: purpose === "wish" ? "Wish name" : "Name",
        };
        if (converting && entry.package_ml != null)
            names.capacity_ml = `capacity with ${entry.package_ml} mL`;
        const choices = catalogChoices(proposed, read, purpose);
        const options = choices.map((change) => {
            const { key, before, after, selected } = change;
            const caption =
                key === "notes"
                    ? before
                        ? "Append catalog context to notes"
                        : "Include catalog context in notes"
                    : `${before ? "Replace" : "Fill"} ${names[key] ?? key}`;
            const checkbox = el("input"),
                wrap = el("label", "", "catalog-field"),
                captionNode = el("b", caption),
                detail = el("span");
            checkbox.type = "checkbox";
            checkbox.name = `catalog-fill-${key}`;
            checkbox.checked = selected;
            captionNode.id = `catalog-label-${purpose}-${key}`;
            checkbox.setAttribute("aria-labelledby", captionNode.id);
            detail.append(
                captionNode,
                ...(key !== "notes" && before
                    ? [el("small", "Current: " + before)]
                    : []),
                el(
                    "small",
                    key === "notes"
                        ? "Adds the facts and attribution above."
                        : "Suggested: " + after,
                ),
            );
            wrap.append(checkbox, detail);
            fields.append(wrap);
            return { change, checkbox };
        });
        const actions = el("div", "", "views"),
            use = button("Use selected details", () => {
                if (!use.isConnected) return;
                const changes = catalogChanges(
                    options
                        .filter(({ checkbox }) => checkbox.checked)
                        .map(({ change }) => change),
                    read,
                );
                if (!changes) {
                    reviewEntry(entry, source, version, choose, signal);
                    status.textContent =
                        "Draft details changed. Compare and select again.";
                    return;
                }
                if (!Object.keys(changes).length) return;
                apply(changes);
                reset();
                copied.textContent = converting
                    ? "Capacity copied. Check the size and enter your actual purchase details before confirming."
                    : "Selected details copied into the draft. You can edit them before saving.";
                manual();
            });
        use.className = "primary";
        fields.onchange = () => {
            use.disabled = !options.some(({ checkbox }) => checkbox.checked);
        };
        use.disabled = !options.some(({ checkbox }) => checkbox.checked);
        actions.append(
            button("Back to catalog results", () => {
                review.replaceChildren();
                searchForm.hidden = results.hidden = false;
                choose.focus();
            }),
            use,
        );
        review.replaceChildren(
            title,
            ...(signal ? [el("p", signal)] : []),
            el(
                "p",
                entry.template
                    ? converting
                        ? "Template only. Choose a non-template package or enter capacity manually."
                        : "This record is a template, not a verified edition. Check your label before copying any details."
                    : "Verify the edition and package against the bottle you want. A matching GTIN is not proof of identity.",
            ),
            facts,
            el(
                "p",
                "Nothing is saved here. Existing values stay unchanged unless you explicitly choose to replace them. " +
                    (converting
                        ? "Only capacity can be copied. All other details are reference only."
                        : purpose === "bottle" && !entry.template
                          ? "Check only the edition details you verified on the label. Distillery and GTIN are reference only."
                          : "Catalog facts not supported by this form are reference only."),
            ),
            options.length
                ? fields
                : el(
                      "p",
                      converting && entry.package_ml == null
                          ? "No package size listed. Choose another match or enter capacity manually."
                          : "There are no new details to copy into this draft.",
                  ),
            actions,
        );
        title.focus();
    }
    return { view, reset };
}
