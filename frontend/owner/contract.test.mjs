import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { decode, read } from "./owner.ts";
const fixture = JSON.parse(
    readFileSync(new URL("../../fixtures/owner-page.json", import.meta.url)),
);
assert.deepEqual(decode(fixture, 1), fixture);
const item = fixture.items[0];
for (const location of [
    "\uFEFF",
    "🥃".repeat(128),
    "\u0085",
    "\uD800",
    "\uDFFF",
    "🥃".repeat(129),
]) {
    const valid = location === "\uFEFF" || location === "🥃".repeat(128);
    for (const data of [
        { ...fixture, items: [{ ...item, location }] },
        { ...fixture, applied: { ...fixture.applied, location } },
    ]) {
        if (valid) assert.deepEqual(decode(data, 1), data);
        else assert.throws(() => decode(data, 1));
    }
}
for (const patch of [
    { bottle: "a" },
    { release: "A".repeat(32) },
    { revision: 2 },
    { revision: "01" },
    { revision: "9223372036854775808" },
    { release_revision: "0" },
    { name: " " },
    { kind: 1 },
    { brand: "a".repeat(513) },
    { status: "active" },
    { remaining_ml: 0 },
    { remaining_ml: 751 },
    { capacity_ml: 0 },
    { abv_bp: 10001 },
    { notes: "private" },
    { archived: 1 },
]) {
    assert.throws(() =>
        decode({ ...fixture, items: [{ ...item, ...patch }] }, 1),
    );
}
for (const patch of [
    { page: 2 },
    { has_more: 1 },
    { items: Array(26).fill(item) },
    { filter_version: "18446744073709551616" },
    { applied: { ...fixture.applied, sort: "price" } },
    { items: [null] },
])
    assert.throws(() => decode({ ...fixture, ...patch }, 1));
const wide = {
    ...fixture,
    filter_version: "18446744073709551615",
    items: [{ ...item, revision: "9223372036854775807" }],
};
assert.deepEqual(decode(wide, 1), wide);
for (const status of [200, 204, 303, 400, 401, 403, 404, 408, 409, 429, 500]) {
    let calls = 0;
    const controller = new AbortController();
    globalThis.fetch = async (url, opts) => {
        calls++;
        assert.equal(url, "/owner/ui/collection/1");
        assert.equal(opts.redirect, "error");
        assert.equal(opts.credentials, "same-origin");
        assert.equal(opts.cache, "no-store");
        assert.equal(opts.signal, controller.signal);
        assert.equal(opts.headers["X-Caskhead-Csrf"], "a".repeat(64));
        return new Response(status === 204 ? null : "<html>", {
            status,
            headers: { "Content-Type": "text/html" },
        });
    };
    await assert.rejects(
        read(1, "a".repeat(64), controller.signal),
        (e) => e.message === String(status),
    );
    assert.equal(calls, 1);
}
