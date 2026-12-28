export type RecordItem = ReturnType<
    typeof import("./owner").decode
>["items"][number];
export type Operation =
    | "new"
    | "reuse"
    | "contents"
    | "acquisition"
    | "metadata"
    | "release"
    | "retirement"
    | "archive"
    | "barcode"
    | "photo";
export type Values = Record<string, string>;
export type Payload = Record<
    string,
    string | number | boolean | string[] | string[][]
>;
export const titles: Record<Operation, string> = {
    new: "Add bottle",
    reuse: "Add another purchase",
    contents: "Correct contents",
    acquisition: "Edit purchase",
    ["metadata"]: "Tags & fields",
    release: "Edit shared release",
    retirement: "Retire release",
    archive: "Archive bottle",
    barcode: "Save barcode",
    photo: "Bottle photo",
};
export const labels: Values = {
    name: "Name",
    brand: "Brand",
    kind: "Type",
    capacity_ml: "Capacity · mL",
    remaining_ml: "Remaining · mL",
    status: "Status",
    currency: "Currency · ISO code",
    cost_minor: "Price · minor units",
    purchase_date: "Purchase date · YYYY-MM-DD",
    location: "Location",
    age_years: "Age · years",
    abv_bp: "ABV · basis points (4500 = 45%)",
    batch: "Batch",
    release_year: "Release year",
    mash_bill: "Mash bill",
    cask: "Cask",
    notes: "Release notes",
    package_ml: "Package · mL",
    digits: "Digits including leading zeros",
    format: "Format",
    purchases: "Linked purchases including archived",
    action: "Action",
};
export function check(
    ok: unknown,
    reason = "Unexpected response. Reload the collection.",
): asserts ok {
    if (!ok) throw Error(reason);
}
export function integer(value: string | undefined, zero = false) {
    check(
        value &&
            /^(0|[1-9]\d{0,9})$/.test(value) &&
            Number(value) <= 4294967295 &&
            (zero || Number(value) > 0),
        "Check whole mL values and capacity.",
    );
    return Number(value);
}
export function priceCurrency(saved = "") {
    return saved || "USD";
}
export function minorCost(currency: string, amount: string) {
    if (!amount || currency !== "USD") return amount;
    const match = /^(0|[1-9]\d{0,16})(?:\.(\d{1,2}))?$/.exec(amount);
    check(match, "Use USD dollars and cents, for example 49.05.");
    return BigInt(match[1]! + (match[2] ?? "").padEnd(2, "0")).toString();
}
export function displayCost(currency: string, minor: string) {
    if (!minor || currency !== "USD") return minor;
    const padded = minor.padStart(3, "0");
    return padded.slice(0, -2) + "." + padded.slice(-2);
}
export function normalizedMetadata(tags: string[], fields: string[][]) {
    const trim = (s: string) =>
        s.replace(/^\p{White_Space}+|\p{White_Space}+$/gu, "");
    return {
        tags: [
            ...new Set(
                tags.map((s) =>
                    trim(s).replace(/[A-Z]/g, (c) => c.toLowerCase()),
                ),
            ),
        ],
        fields: fields.map(([key, ...rest]) => [trim(key!), ...rest]),
    };
}
export function needsReadback(result: string, creating: boolean) {
    return (
        result === "saved" ||
        result === "uncertain" ||
        (creating && result === "409")
    );
}
// Textarea.value normalizes stored CR and CRLF even on unrelated edits.
export function storedValue(original: string | undefined, value: string) {
    return original !== undefined && original.replace(/\r\n?/g, "\n") === value
        ? original
        : value;
}
export function validField(value: string | undefined, max: number) {
    return (
        !!value &&
        /\P{White_Space}/u.test(value) &&
        !/[\0\uD800-\uDFFF]/u.test(value) &&
        new TextEncoder().encode(value).length <= max
    );
}
export function reviewValues(op: Operation, v: Values): Payload {
    const p: Payload = { ...v };
    if (op === "new" || op === "release")
        check(validField(v.name, 512), "Give the release a name.");
    for (const [key, value] of Object.entries(v)) {
        if (value)
            check(
                validField(value, key === "notes" ? 16384 : 512),
                `Check ${labels[key] ?? key} for blank or oversized text.`,
            );
    }
    if (op === "new" || op === "release") {
        for (const [key, limit] of [
            ["age_years", 65535],
            ["release_year", 9999],
            ["abv_bp", 10000],
        ] as const) {
            const value = v[key];
            if (value)
                check(
                    /^(0|[1-9]\d{0,4})$/.test(value) &&
                        Number(value) <= limit &&
                        (key !== "release_year" || value !== "0"),
                    `Check ${labels[key]} · maximum ${limit}.`,
                );
            if (op === "new") {
                if (value) p[key] = Number(value);
                else delete p[key];
            }
        }
    }
    if (op === "new") {
        for (const key of ["batch", "mash_bill", "cask"]) {
            if (!v[key]) delete p[key];
            else
                check(
                    !/\p{Cc}/u.test(v[key]),
                    `Use one line without control characters for ${labels[key]}.`,
                );
        }
    }
    if (op === "new" || op === "reuse") {
        check(
            ![v.name, v.brand, v.location].some((s) => s && /[\r\n]/.test(s)) &&
                !/\p{Cc}/u.test(v.kind ?? ""),
            "Use single lines for new entries.",
        );
    }
    if (op === "new" || op === "reuse" || op === "acquisition") {
        check(
            (!v.cost_minor && !v.currency) ||
                (/^(0|[1-9]\d{0,18})$/.test(v.cost_minor || "") &&
                    BigInt(v.cost_minor!) <= 9223372036854775807n &&
                    /^[A-Z]{3}$/.test(v.currency || "")),
            "Enter currency and price together within the supported range, or clear both.",
        );
        check(
            !v.purchase_date || /^\d{4}-\d\d-\d\d$/.test(v.purchase_date),
            "Use YYYY-MM-DD.",
        );
        if (op !== "acquisition")
            for (const k of ["cost_minor", "currency", "purchase_date", "kind"])
                if (!v[k]) delete p[k];
    }
    if (["contents", "new", "reuse"].includes(op))
        p.capacity_ml = integer(v.capacity_ml);
    if (op === "contents") {
        const left = integer(v.remaining_ml, true);
        p.remaining_ml = left;
        check(
            left <= Number(p.capacity_ml) &&
                (v.status === "opened"
                    ? left > 0
                    : v.status === "finished"
                      ? left === 0
                      : v.status === "sealed" && left === p.capacity_ml),
            "Sealed must be full, opened above zero and finished empty. Do not exceed capacity.",
        );
    }
    if (op === "barcode") {
        const n = (
            { EAN_8: 8, UPC_E: 8, UPC_A: 12, EAN_13: 13 } as Record<
                string,
                number
            >
        )[v.format || ""];
        check(
            n && v.digits?.length === n && /^\d+$/.test(v.digits),
            "Check format and digit count.",
        );
        p.package_ml = integer(v.package_ml);
    }
    return p;
}
export type JournalAction = "note" | "wish" | "convert";
export function journalValues(
    action: JournalAction,
    v: Values,
    tags: string[],
    checking: (key: string) => void = () => {},
) {
    const p: Record<string, string | string[] | number | null> = {};
    function text(k: string, limit = 512) {
        if (v[k]) {
            checking(k);
            check(
                validField(v[k], limit),
                `Check ${k}: use nonblank text up to ${limit} bytes.`,
            );
            p[k] = v[k]!;
        }
    }
    const date = action === "convert" ? "purchase_date" : "date";
    if (action === "note" || v[date]) {
        checking(date);
        const d = v[date] || "";
        check(
            /^\d{4}-\d\d-\d\d$/.test(d) &&
                !d.startsWith("0000") &&
                Number.isFinite(Date.parse(d)) &&
                new Date(d).toISOString().startsWith(d),
            "Enter a valid date · YYYY-MM-DD.",
        );
        p[date] = d;
    }
    if (action === "note") {
        checking("rating");
        check(
            !v.rating || /^(?:\d(?:\.\d)?|10(?:\.0)?)$/.test(v.rating),
            "Rating must be 0–10 with at most one decimal place.",
        );
        p.rating = v.rating || null;
        for (const k of ["nose", "palate", "finish", "notes"]) text(k, 16384);
        check(
            tags.length <= 32 && tags.every((t) => validField(t, 64)),
            "Use up to 32 tags of 64 bytes each.",
        );
        p.tags = [...tags];
        return p;
    }
    if (v.price) {
        checking("price");
        const currency = v.currency || "",
            minor = minorCost(currency, v.price);
        check(
            /^[A-Z]{3}$/.test(currency) &&
                /^(0|[1-9]\d{0,18})$/.test(minor) &&
                BigInt(minor) <= 9223372036854775807n,
            "Check currency and price.",
        );
        p.currency = currency;
        p[action === "wish" ? "target_minor" : "cost_minor"] = minor;
    }
    if (action === "convert") {
        checking("capacity_ml");
        p.capacity_ml = integer(v.capacity_ml);
        p.location = "";
        text("location");
        return p;
    }
    if ("name" in v) {
        checking("name");
        check(v.name, "Enter a wish name.");
        text("name");
    }
    check(
        ["normal", "high", "low"].includes(v.priority || ""),
        "Choose a priority.",
    );
    p.priority = v.priority!;
    text("rarity");
    text("notes", 16384);
    checking("links");
    const lines = v.links ? v.links.split("\n") : [];
    check(
        lines.length <= 16 &&
            lines.every((line) => {
                const authority = /^https?:\/\/([^/?#]+)/.exec(line)?.[1];
                return (
                    authority &&
                    !/[@\\]/.test(authority) &&
                    !/[\p{White_Space}\p{Cc}]/u.test(line) &&
                    validField(line, 2048)
                );
            }),
        "Use up to 16 HTTP or HTTPS references, one per line without spaces or credentials (2048 bytes each).",
    );
    p.links = lines;
    return p;
}
// A definitive rejection plus a newer active target may be reviewed again
// with the original identity. A missing acknowledgement is not a rejection.
export function canRevisit(
    result: string,
    outcome: ReturnType<typeof matchEntry>,
    changed: boolean,
) {
    return (
        result === "409" &&
        changed &&
        (outcome === "missing" || outcome === "unlinked")
    );
}
export function matchEntry(
    rows: { id: string; bottle?: string | null }[],
    draft: string,
    wish?: string,
) {
    const row = rows.find((r) => r.id === (wish ?? draft));
    if (!row) return "missing";
    if (!wish || row.bottle === draft.slice(-32)) return "found";
    return row.bottle ? "other" : "unlinked";
}
export function pngHeader(b: Uint8Array) {
    const view = new DataView(b.buffer, b.byteOffset, b.length);
    check(
        b.length >= 29 &&
            view.getUint32(0) === 0x89504e47 &&
            view.getUint32(4) === 0x0d0a1a0a &&
            view.getUint32(12) === 0x49484452 &&
            b[28] === 0,
        "Choose a non-interlaced PNG.",
    );
    const w = view.getUint32(16),
        h = view.getUint32(20);
    check(
        w && h && w <= 131072 && w * h <= 20000000,
        "PNG dimensions exceed limits.",
    );
    return `${w} × ${h}`;
}
// Only these existing confirmed owner POSTs return a manual 303. Never retry.
export function saveOnce(send: () => Promise<Response>) {
    let sent = false;
    return async () => {
        if (sent) return;
        sent = true;
        try {
            const r = await send();
            if (r.type === "opaqueredirect") return "saved";
            if (
                [400, 401, 403, 404, 409, 413, 415, 422, 429].includes(r.status)
            )
                return String(r.status);
        } catch {
            /* Aborting cannot roll back a commit. */
        }
        return "uncertain";
    };
}
