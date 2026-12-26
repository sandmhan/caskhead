import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import vm from "node:vm";
import { checkedCsv } from "./collection.ts";

test("raw consent cannot select a safe filename or a truncated or oversized file", async () => {
    const make = (headers = {}) =>
        new Response("abc", {
            headers: {
                "Content-Type": "text/csv; charset=utf-8",
                "Content-Disposition": 'attachment; filename="caskhead.csv"',
                "Content-Length": "3",
                ...headers,
            },
        });
    assert.equal((await checkedCsv(make(), false)).size, 3);
    await assert.rejects(checkedCsv(make(), true));
    for (const headers of [
        { "Content-Type": "text/html" },
        { "Content-Length": "4" },
        { "Content-Length": "67108865" },
        { "Content-Disposition": "inline" },
    ])
        await assert.rejects(checkedCsv(make(headers), false));
});

test("appearance follows the system unless explicitly chosen; no storage required", () => {
    const source = readFileSync(
        new URL("../../src/web/owner/appearance.js", import.meta.url),
        "utf8",
    );
    const dataset = {},
        status = {};
    let change;
    const mode = {
        addEventListener(_, fn) {
            change = fn;
        },
    };
    const document = {
        documentElement: { dataset },
        addEventListener(_, fn) {
            fn();
        },
        getElementById(id) {
            return id === "appearance-mode" ? mode : status;
        },
    };
    vm.runInNewContext(source, {
        document,
        sessionStorage: {
            getItem() {
                return "other";
            },
        },
    });
    assert.equal(mode.value, "system");
    mode.value = "night";
    change();
    assert.equal(dataset.appearance, "night");
    assert.match(status.textContent, /only on this page/);
    mode.value = "system";
    change();
    assert.deepEqual(dataset, {});
});
