// G2 has one request and no client router, editor, or persistent application state.
function requireValid(ok: unknown): asserts ok {
    if (!ok) throw new Error("Invalid collection response");
}
function fields(
    value: unknown,
    names: string,
): asserts value is Record<string, unknown> {
    const keys = names.split(" ");
    requireValid(
        value !== null &&
            typeof value === "object" &&
            !Array.isArray(value) &&
            Object.keys(value).length === keys.length &&
            keys.every((k) => Object.hasOwn(value, k)),
    );
}
function text(x: unknown, max = 512): x is string {
    return (
        typeof x === "string" &&
        x.length <= max &&
        // Match Rust valid_text: NEL is whitespace, BOM is not. TextEncoder
        // alone would silently replace lone surrogates with U+FFFD.
        /\P{White_Space}/u.test(x) &&
        !/[\0\uD800-\uDFFF]/u.test(x) &&
        new TextEncoder().encode(x).length <= max
    );
}
const id = (x: unknown) => typeof x === "string" && /^[a-f0-9]{32}$/.test(x);
const status = (x: unknown) =>
    x === "opened" || x === "sealed" || x === "finished";
const volume = (x: unknown): x is number =>
    typeof x === "number" && Number.isInteger(x) && x >= 0 && x <= 4294967295;
const revision = (x: unknown) =>
    typeof x === "string" &&
    /^[1-9]\d{0,18}$/.test(x) &&
    BigInt(x) <= 9223372036854775807n;
function validateItem(
    item: unknown,
): asserts item is {
    name: string;
    status: string;
    archived: boolean;
    remaining_ml: number;
    capacity_ml: number;
} {
    fields(
        item,
        "bottle release revision release_revision archived retired has_photo name brand kind abv_bp location status capacity_ml remaining_ml",
    );
    const { capacity_ml: cap, remaining_ml: left, abv_bp: abv } = item;
    requireValid(
        id(item.bottle) &&
            id(item.release) &&
            revision(item.revision) &&
            revision(item.release_revision) &&
            [item.archived, item.retired, item.has_photo].every(
                (v) => typeof v === "boolean",
            ) &&
            text(item.name) &&
            [item.kind, item.brand, item.location].every(
                (v) => v === null || text(v),
            ) &&
            (abv === null || (volume(abv) && abv <= 10000)) &&
            status(item.status) &&
            volume(cap) &&
            cap > 0 &&
            volume(left) &&
            left <= cap &&
            (item.status === "finished"
                ? left === 0
                : item.status === "sealed"
                  ? left === cap
                  : left > 0),
    );
}
export function decode(value: unknown, page: number) {
    fields(value, "page filter_version applied items has_more");
    const { applied, items, filter_version: version } = value;
    requireValid(
        volume(page) &&
            page > 0 &&
            value.page === page &&
            typeof value.has_more === "boolean" &&
            typeof version === "string" &&
            /^(0|[1-9]\d{0,19})$/.test(version) &&
            BigInt(version) <= 18446744073709551615n,
    );
    fields(applied, "search kind location tag bottle_id status sort archived");
    requireValid(
        (applied.search === "" || text(applied.search)) &&
            [applied.kind, applied.location].every(
                (v) => v === null || text(v),
            ) &&
            (applied.tag === null || text(applied.tag, 64)) &&
            (applied.bottle_id === null || id(applied.bottle_id)) &&
            (applied.status === null || status(applied.status)) &&
            typeof applied.archived === "boolean" &&
            (applied.sort === "name" ||
                applied.sort === "newest" ||
                applied.sort === "remaining"),
    );
    requireValid(
        Array.isArray(items) &&
            items.length <= 25 &&
            (!value.has_more || items.length === 25),
    );
    return {
        ...value,
        items: items.map((item: unknown) => {
            validateItem(item);
            return item;
        }),
    };
}
export async function read(page: number, csrf: string, signal: AbortSignal) {
    requireValid(volume(page) && page > 0 && /^[a-f0-9]{64}$/.test(csrf));
    const reply = await fetch(`/owner/ui/collection/${page}`, {
        signal,
        cache: "no-store",
        credentials: "same-origin",
        mode: "same-origin",
        redirect: "error",
        headers: { "X-Caskhead-Csrf": csrf },
    });
    if (
        reply.status !== 200 ||
        reply.headers.get("content-type")?.split(";")[0]?.trim() !==
            "application/json"
    )
        throw new Error(String(reply.status));
    return decode(await reply.json(), page);
}
function paragraph(content: string) {
    const p = document.createElement("p");
    p.textContent = content;
    return p;
}
async function mount() {
    const region = document.querySelector("section");
    const token = document.querySelector<HTMLInputElement>("input[name=csrf]");
    if (!region || !token) return;
    const page = Number(region.dataset.page);
    const request = new AbortController();
    window.addEventListener(
        "pagehide",
        () => {
            request.abort();
            document.body.replaceChildren();
        },
        { once: true },
    );
    const deadline = setTimeout(() => request.abort(), 6500);
    try {
        const data = await read(page, token.value, request.signal);
        if (!region.isConnected || request.signal.aborted) return;
        const first = data.items[0];
        region.replaceChildren(
            paragraph(
                `Page ${page} · ${data.items.length} ${data.items.length === 1 ? "bottle" : "bottles"} on this page`,
            ),
        );
        if (first) {
            const title = document.createElement("h2");
            title.dir = "auto";
            title.textContent = first.name;
            region.append(
                paragraph("First result"),
                title,
                paragraph(
                    `${first.archived ? "Archived · " : ""}${first.status} · ${first.remaining_ml} of ${first.capacity_ml} mL remaining`,
                ),
            );
        } else region.append(paragraph("No bottles on this page."));
    } catch (e) {
        if (!region.isConnected) return;
        const code = e instanceof Error ? e.message : "";
        if (code === "401" || code === "403") {
            document.body.replaceChildren(
                paragraph(
                    "Access ended. Reopen the collection to check your session.",
                ),
            );
            const link = document.createElement("a");
            link.href = "/owner/collection";
            link.textContent = "Reopen collection";
            document.body.append(link);
        } else {
            region.replaceChildren(
                paragraph(
                    code === "409"
                        ? "Collection filters changed. Reopen the collection from page one."
                        : code === "408" || request.signal.aborted
                          ? "Collection timed out. Try again in the original view."
                          : "Could not read this page. Try the original view.",
                ),
            );
            if (code === "409") {
                const link = document.createElement("a");
                link.href = "/owner/collection";
                link.textContent = "Reload page one";
                region.append(link);
            }
        }
    } finally {
        clearTimeout(deadline);
        token.remove();
    }
}
if (typeof document !== "undefined") void mount();
