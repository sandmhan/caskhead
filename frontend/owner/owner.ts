type Photo = { bottle: string; revision: string; has_photo: boolean };
// One transfer/decode at a time. Superseded selections clear synchronously,
// including while an uncancellable bitmap decode is still in flight.
export function photoLane(csrf: string, expire: () => void) {
    let tail = Promise.resolve(),
        generation = 0;
    let previous: HTMLCanvasElement | undefined;
    let active: AbortController | undefined;
    return (
        item?: Photo,
        canvas?: HTMLCanvasElement,
        message?: HTMLElement,
        thumbnail?: AbortSignal,
        verified?: (present: boolean) => void,
    ) => {
        const ticket = thumbnail ? generation : ++generation;
        if (!thumbnail) {
            active?.abort();
            if (previous) previous.width = 0;
            previous = canvas;
        }
        if (!canvas || !message || !item) return Promise.resolve();
        canvas.width = 0;
        message.textContent = item.has_photo ? "Loading photo…" : "No photo";
        if (!item.has_photo) return Promise.resolve();
        tail = tail.then(async () => {
            if (ticket !== generation || thumbnail?.aborted) return;
            const request = (active = new AbortController());
            const cancel = () => request.abort();
            thumbnail?.addEventListener("abort", cancel);
            const timer = setTimeout(() => request.abort(), 6500);
            try {
                const reply = await fetch("/owner/photo", {
                    signal: request.signal,
                    mode: "same-origin",
                    credentials: "same-origin",
                    cache: "no-store",
                    redirect: "error",
                    headers: {
                        "X-Caskhead-Csrf": csrf,
                        "X-Caskhead-Bottle": item.bottle,
                    },
                });
                if (reply.status === 401 || reply.status === 403) {
                    expire();
                    return;
                }
                if (ticket !== generation) return;
                if (reply.status === 429) {
                    message.textContent = "Photo busy · try again shortly";
                    return;
                }
                if (
                    reply.status === 409 ||
                    reply.status === 404 ||
                    (reply.ok &&
                        reply.headers.get("X-Caskhead-Revision") !==
                            item.revision)
                ) {
                    message.textContent = "Bottle changed · reload results";
                    return;
                }
                if (reply.status === 204) {
                    verified?.(false);
                    message.textContent = "No photo";
                    return;
                }
                const length = Number(reply.headers.get("Content-Length"));
                requireValid(
                    reply.status === 200 &&
                        reply.headers.get("Content-Type") === "image/png" &&
                        Number.isInteger(length) &&
                        length > 0 &&
                        length <= 10485760,
                );
                const bytes = await reply.blob();
                if (ticket !== generation) return;
                requireValid(bytes.size === length);
                const image = await createImageBitmap(bytes);
                try {
                    if (ticket !== generation) return;
                    requireValid(
                        !request.signal.aborted &&
                            image.width > 0 &&
                            image.height > 0 &&
                            image.width <= 131072 &&
                            image.width * image.height <= 20000000,
                    );
                    const scale = Math.min(
                        1,
                        (thumbnail ? 192 : 512) /
                            Math.max(image.width, image.height),
                    );
                    canvas.width = Math.max(1, Math.round(image.width * scale));
                    canvas.height = Math.max(
                        1,
                        Math.round(image.height * scale),
                    );
                    const ctx = canvas.getContext("2d");
                    requireValid(ctx);
                    ctx.drawImage(image, 0, 0, canvas.width, canvas.height);
                    verified?.(true);
                    message.textContent = "";
                } finally {
                    image.close();
                }
            } catch {
                if (ticket === generation) {
                    canvas.width = 0;
                    message.textContent =
                        "Photo unavailable · retry or check the original";
                }
            } finally {
                clearTimeout(timer);
                thumbnail?.removeEventListener("abort", cancel);
                request.abort();
            }
        });
        return tail;
    };
}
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
export function validateItem(item: unknown): asserts item is Photo & {
    name: string;
    brand: string | null;
    kind: string | null;
    location: string | null;
    abv_bp: number | null;
    release: string;
    release_revision: string;
    retired: boolean;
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
        page,
        filter_version: version,
        has_more: value.has_more,
        applied: applied as Record<string, string | null | boolean>,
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
export async function mount(
    render: (
        region: HTMLElement,
        csrf: string,
        data: Awaited<ReturnType<typeof read>>,
    ) => void,
) {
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
        render(region, token.value, data);
    } catch (e) {
        if (!region.isConnected) return;
        const code = e instanceof Error ? e.message : "";
        if (code === "401" || code === "403") {
            const recovery = document.documentElement.dataset.nativeRecovery;
            if (recovery) {
                document.body.replaceChildren(paragraph(recovery));
                return;
            }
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
