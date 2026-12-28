import assert from "node:assert/strict";
import test from "node:test";
import {
    catalogChoices,
    catalogChanges,
    catalogPrefill,
    catalogReader,
    catalogSignal,
    decodeCatalogPage,
} from "./catalog.ts";
import { journalValues, reviewValues } from "./editors.ts";

const source = {
    id: "example",
    title: "Synthetic examples",
    url: "https://example.org/catalog",
    license: "CC0-1.0",
    changes: "Fictional data for testing",
};
const entry = {
    id: "example:amber-7",
    source: "example",
    family: "example:amber",
    name: "Example Amber",
    brand: "Example",
    kind: "Bourbon",
    distillery: "Sample House",
    age_years: 8,
    abv_bp: 4500,
    batch: "7",
    year: 2024,
    mash_bill: null,
    cask: "New oak",
    package_ml: 750,
    gtin14: "00000000000116",
    template: false,
};
const other = { ...entry, id: "example:amber-8", batch: "8", package_ml: 700 };
const page = {
    version: "2026.12.1",
    sources: [source],
    total: 2,
    page: 1,
    entries: [entry, other],
};

test("browse/search decoder keeps separate matches including GTIN collisions", () => {
    assert.deepEqual(decodeCatalogPage(page, 1), page);
    const rows = Array.from({ length: 10 }, (_, n) => ({
        ...entry,
        id: `example:first-${n}`,
    }));
    for (const [value, requested] of [
        [{ ...page, total: 12, entries: rows }, 1],
        [{ ...page, total: 12, page: 2 }, 2],
        [{ ...page, total: 0, entries: [] }, 1],
        [{ ...page, total: 2, page: 2, entries: [] }, 2],
        [{ ...page, total: 1, entries: [{ ...entry, template: true }] }, 1],
    ])
        assert.deepEqual(decodeCatalogPage(value, requested), value);
    for (const patch of [
        { page: 2 },
        { total: 3 },
        { total: 40001 },
        { source: source },
        { entries: [entry, entry] },
        { entries: [entry, { ...other, source: "missing" }] },
        { entries: [entry, { ...other, gtin14: "00000000000117" }] },
        { entries: [entry, { ...other, name: "wrong\nline" }] },
        { entries: [entry, { ...other, package_ml: "750" }] },
    ])
        assert.throws(() => decodeCatalogPage({ ...page, ...patch }, 1));
});

test("page exploration excludes both possible matches, conflicts and templates; no inference without evidence", () => {
    const clear = { shelf: false, wish: false, conflict: false };
    const compared = {
        ...page,
        comparison: [{ ...clear, shelf: true, wish: true }, clear],
    };
    assert.deepEqual(decodeCatalogPage(compared, 1), compared);
    assert.equal(catalogSignal(entry, undefined).explore, false);
    assert.equal(catalogSignal(entry, clear).explore, true);
    assert.equal(
        catalogSignal({ ...entry, template: true }, clear).explore,
        false,
    );
    for (const key of Object.keys(clear)) {
        const signal = catalogSignal(entry, { ...clear, [key]: true });
        assert.equal(signal.explore, false);
        assert.match(signal.label, /Possible|different/);
    }
    const both = catalogSignal(entry, compared.comparison[0]);
    assert.match(both.label, /shelf/);
    assert.match(both.label, /wish/);
    for (const comparison of [
        null,
        [],
        [clear],
        [clear, { ...clear, wish: 1 }],
        [clear, { ...clear, notes: "private" }],
    ])
        assert.throws(() => decodeCatalogPage({ ...page, comparison }, 1));
    assert.throws(() => decodeCatalogPage({ ...page, extra: [] }, 1));
});

test("wish conversion offers only an explicitly selected non-template package", () => {
    const suggest = (row) =>
        catalogPrefill("convert", row, source, page.version);
    for (const patch of [
        { template: true },
        { package_ml: null },
        { package_ml: undefined },
    ])
        assert.deepEqual(suggest({ ...entry, ...patch }), {});
    const [first, second] = decodeCatalogPage(page, 1).entries;
    assert.deepEqual(suggest(first), { capacity_ml: "750" });
    assert.deepEqual(suggest(second), { capacity_ml: "700" });
    const draft = {
        capacity_ml: "",
        location: "Shelf",
        purchase_date: "2026-01-02",
        price: "12.34",
        currency: "USD",
    };
    const read = (key) => draft[key];
    const options = () => catalogChoices(suggest(second), read, "convert");
    const blank = options();
    assert.deepEqual(blank, [
        { key: "capacity_ml", before: "", after: "700", selected: false },
    ]);
    assert.deepEqual(
        catalogChanges(
            blank.filter((c) => c.selected),
            read,
        ),
        {},
    );
    draft.capacity_ml = "375";
    assert.equal(catalogChanges(blank, read), null);
    assert.equal(options()[0].selected, false);
    const copied = { ...draft, ...catalogChanges(options(), read) };
    assert.equal(draft.capacity_ml, "375");
    assert.deepEqual(journalValues("convert", copied, []), {
        capacity_ml: 700,
        location: "Shelf",
        purchase_date: "2026-01-02",
        cost_minor: "1234",
        currency: "USD",
    });
    assert.deepEqual(
        catalogChoices(suggest(second), (key) => copied[key], "convert"),
        [],
    );
    assert.equal(
        catalogChoices(suggest(first), () => "", "bottle")[0].selected,
        true,
    );
});

test("new release prefill preserves edition units and excludes relationships and mappings", () => {
    const bottle = catalogPrefill("bottle", entry, source, page.version);
    assert.deepEqual(bottle, {
        name: "Example Amber · Batch 7",
        brand: "Example",
        kind: "Bourbon",
        capacity_ml: "750",
        age_years: "8",
        abv_bp: "4500",
        batch: "7",
        release_year: "2024",
        cask: "New oak",
    });
    assert.deepEqual(reviewValues("new", bottle), {
        ...bottle,
        capacity_ml: 750,
        age_years: 8,
        abv_bp: 4500,
        release_year: 2024,
    });
    const templateBottle = catalogPrefill(
        "bottle",
        { ...entry, template: true },
        source,
        page.version,
    );
    assert.deepEqual(Object.keys(templateBottle).sort(), [
        "brand",
        "capacity_ml",
        "kind",
        "name",
    ]);
});

test("edition facts require selection and never clear unknowns or overwrite later edits", () => {
    const proposed = catalogPrefill(
        "bottle",
        {
            ...entry,
            batch: "007",
            age_years: 0,
            abv_bp: 0,
            year: null,
            mash_bill: "Corn & rye",
            cask: null,
        },
        source,
        page.version,
    );
    const original = {
        age_years: "",
        abv_bp: "",
        batch: "mine",
        release_year: "2020",
        mash_bill: "",
        cask: "Oak",
    };
    const read = (key) => original[key];
    const choices = catalogChoices(proposed, read, "bottle");
    assert.equal(
        choices.some((c) => c.selected),
        false,
    );
    assert.deepEqual(catalogChanges(choices, read), {
        age_years: "0",
        abv_bp: "0",
        batch: "007",
        mash_bill: "Corn & rye",
    });
    const selected = choices.filter((c) => c.key !== "batch");
    assert.deepEqual(
        reviewValues("new", {
            ...original,
            ...catalogChanges(selected, read),
            name: "Mine",
            capacity_ml: "700",
        }),
        {
            name: "Mine",
            capacity_ml: 700,
            age_years: 0,
            abv_bp: 0,
            batch: "mine",
            release_year: 2020,
            mash_bill: "Corn & rye",
            cask: "Oak",
        },
    );
    original.age_years = "12";
    assert.equal(catalogChanges(selected, read), null);
});

test("manual entry omits blank edition fields and validates before review without changing shared edit", () => {
    const base = { name: "Mine", capacity_ml: "700" };
    assert.deepEqual(
        reviewValues("new", {
            ...base,
            age_years: "",
            abv_bp: "",
            batch: "",
            release_year: "",
            mash_bill: "",
            cask: "",
        }),
        { name: "Mine", capacity_ml: 700 },
    );
    for (const invalid of [
        { age_years: "65536" },
        { age_years: "01" },
        { abv_bp: "10001" },
        { abv_bp: "45.2" },
        { release_year: "0" },
        { release_year: "10000" },
        { batch: "a\tb" },
        { mash_bill: " " },
        { cask: "é".repeat(257) },
    ])
        assert.throws(() => reviewValues("new", { ...base, ...invalid }));
    const shared = {
        name: "Mine",
        age_years: "0",
        release_year: "1",
        abv_bp: "10000",
        batch: "",
        mash_bill: "two\nlines",
    };
    assert.deepEqual(reviewValues("release", shared), shared);
});

test("wish keeps qualified name and optional context", () => {
    const wish = catalogPrefill(
        "wish",
        { ...entry, name: "Example Amber Batch 7" },
        source,
        page.version,
    );
    assert.equal(wish.name, "Example Amber Batch 7");
    assert.match(wish.notes, /Distillery: Sample House/);
    assert.match(wish.notes, /ABV: 45%/);
    assert.match(wish.notes, /Cask: New oak/);
    assert.match(
        wish.notes,
        /Synthetic examples · CC0-1.0 · snapshot 2026.12.1/,
    );
    assert.deepEqual(
        journalValues("wish", { ...wish, priority: "normal" }, []),
        {
            ...wish,
            priority: "normal",
            links: [],
        },
    );
    const template = catalogPrefill(
        "wish",
        { ...entry, template: true },
        source,
        page.version,
    );
    assert.match(template.notes, /not a verified edition/);
    const longName = "🥃".repeat(128);
    assert.equal(
        catalogPrefill(
            "wish",
            { ...entry, name: longName },
            source,
            page.version,
        ).name,
        longName,
    );
});

test("catalog review leaves populated fields untouched by default and optionally appends notes", () => {
    const fields = { name: "My name", brand: "", notes: "My private notes" };
    const read = (key) => fields[key];
    const choices = catalogChoices(
        {
            name: "Suggestion",
            brand: "New brand",
            notes: "Context",
            kind: "not supported",
        },
        read,
        "wish",
    );
    const defaults = choices.filter((c) => c.selected);
    assert.deepEqual(catalogChanges(defaults, read), { brand: "New brand" });
    assert.deepEqual(catalogChanges(choices, read), {
        name: "Suggestion",
        brand: "New brand",
        notes: "My private notes\n\nContext",
    });
    assert.deepEqual(catalogChanges([], read), {});
    assert.deepEqual(catalogChoices({ name: "My name" }, read, "wish"), []);
    assert.equal(
        catalogChoices({ notes: "Context" }, () => "", "wish")[0].selected,
        false,
    );
    assert.deepEqual(
        catalogChoices({ notes: "Context" }, () => "x".repeat(16384), "wish"),
        [],
    );
    fields.name = "Edited after review";
    assert.equal(catalogChanges(choices, read), null);
});

const json = (value) =>
    new Response(JSON.stringify(value), {
        headers: { "Content-Type": "application/json; charset=utf-8" },
    });

test("reads POST only local private JSON, preserve leading zeros, discard old replies and end access on current denial", async () => {
    const originalFetch = globalThis.fetch;
    const calls = [];
    let expired = 0;
    const reader = catalogReader("test-token", () => expired++);
    globalThis.fetch = (url, options) =>
        new Promise((resolve) => {
            calls.push({ url, options, resolve });
        });
    try {
        const base = "http://127.0.0.1:4312";
        const first = reader.load(base, "", 1);
        const second = reader.load(base, "00000116", 1);
        const [old, current] = calls;
        assert.equal(old.options.signal.aborted, true);
        assert.equal(old.options.body, '{"q":"","page":1}');
        assert.equal(current.url, "/owner/ui/catalog");
        assert.deepEqual(JSON.parse(current.options.body), {
            q: "00000116",
            page: 1,
        });
        assert.equal(current.options.method, "POST");
        assert.equal(current.options.credentials, "same-origin");
        assert.equal(current.options.mode, "same-origin");
        assert.equal(current.options.redirect, "error");
        assert.equal(current.options.cache, "no-store");
        assert.equal(current.options.referrerPolicy, "same-origin");
        assert.equal(current.options.referrer, base + "/");
        assert.equal(current.options.headers["X-Caskhead-Csrf"], "test-token");
        assert.equal(current.options.headers["X-Caskhead-Compare"], "1");
        assert.equal(
            current.options.headers["Content-Type"],
            "application/json",
        );
        old.resolve(new Response(null, { status: 403 }));
        current.resolve(json(page));
        assert.equal(await first, undefined);
        assert.equal(expired, 0);
        assert.deepEqual(await second, page);
        const cancelled = reader.load(base, "amber", 1);
        reader.cancel();
        assert.equal(calls[2].options.signal.aborted, true);
        calls[2].resolve(json(page));
        assert.equal(await cancelled, undefined);
        const denied = reader.load(base, "amber", 2);
        calls[3].resolve(new Response(null, { status: 401 }));
        assert.equal(await denied, undefined);
        assert.equal(expired, 1);
        assert.equal(await reader.load(base, "", 1), undefined);
        assert.equal(calls.length, 4);
    } finally {
        reader.cancel();
        globalThis.fetch = originalFetch;
    }
});

test("catalog filters reject malformed decimals before POST and keep exact filters across pages", async () => {
    const originalFetch = globalThis.fetch;
    const calls = [];
    const reader = catalogReader("test-token", () => assert.fail("expired"));
    const load = (filters, n = 1) =>
        reader.load("http://127.0.0.1:4312", entry.gtin14, n, filters);
    globalThis.fetch = async (url, options) => {
        assert.equal(url, "/owner/ui/catalog");
        const body = JSON.parse(options.body);
        calls.push(body);
        const entries = Array.from(
            { length: body.page === 1 ? 10 : 1 },
            (_, i) => ({
                ...entry,
                id: `example:collision-${body.page}-${i}`,
            }),
        );
        return json({ ...page, total: 11, page: body.page, entries });
    };
    try {
        for (const year of [
            "999",
            "10000",
            "02024",
            "+2024",
            "2024 ",
            "２０２４",
            "2e3",
        ]) {
            await assert.rejects(load({ year }), /Release year/);
        }
        for (const package_ml of [
            "0",
            "100001",
            "0750",
            "-1",
            " 750",
            "7.5",
            "7e2",
            "７５０",
        ]) {
            await assert.rejects(load({ package_ml }), /Package size/);
        }
        assert.equal(calls.length, 0);
        const filters = { year: "2024", package_ml: "750" };
        assert.equal((await load(filters)).entries.length, 10);
        assert.equal((await load(filters, 2)).entries.length, 1);
        await load({ year: "", package_ml: "" });
        await load({ year: "1000" });
        await load({ package_ml: "100000" });
        await load({ year: "9999", package_ml: "1" });
        const q = entry.gtin14;
        assert.deepEqual(calls, [
            { q, page: 1, year: 2024, package_ml: 750 },
            { q, page: 2, year: 2024, package_ml: 750 },
            { q, page: 1 },
            { q, page: 1, year: 1000 },
            { q, page: 1, package_ml: 100000 },
            { q, page: 1, year: 9999, package_ml: 1 },
        ]);
    } finally {
        reader.cancel();
        globalThis.fetch = originalFetch;
    }
});

test("cancelling a lookup also discards a response already being decoded", async () => {
    const originalFetch = globalThis.fetch;
    const reader = catalogReader("test-token", () =>
        assert.fail("session ended"),
    );
    const { promise: started, resolve: begin } = Promise.withResolvers();
    const { promise: body, resolve: finish } = Promise.withResolvers();
    globalThis.fetch = async () => ({
        status: 200,
        headers: new Headers({ "Content-Type": "application/json" }),
        json: () => {
            begin();
            return body;
        },
    });
    try {
        const stale = reader.load("http://127.0.0.1:4312", "amber", 1);
        await started;
        reader.cancel();
        finish({ invalid: true });
        assert.equal(await stale, undefined);
    } finally {
        reader.cancel();
        globalThis.fetch = originalFetch;
    }
});

test("missing catalog, malformed replies and oversized searches keep the manual route available", async () => {
    const originalFetch = globalThis.fetch;
    const reader = catalogReader("test-token", () =>
        assert.fail("session ended"),
    );
    const replies = [
        new Response(null, { status: 503 }),
        json({ ...page, total: 50 }),
    ];
    let calls = 0;
    globalThis.fetch = async () => replies[calls++];
    try {
        const base = "http://127.0.0.1:4312";
        await assert.rejects(
            reader.load(base, "🥃".repeat(33), 1),
            /128 bytes/,
        );
        assert.equal(calls, 0);
        await assert.rejects(
            reader.load(base, "", 1),
            /No usable local catalog/,
        );
        await assert.rejects(
            reader.load(base, "", 1),
            /Catalog lookup unavailable/,
        );
        assert.equal(calls, 2);
    } finally {
        reader.cancel();
        globalThis.fetch = originalFetch;
    }
});
