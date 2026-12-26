import assert from "node:assert/strict";
import {
    journalValues,
    priceCurrency,
    matchEntry,
    canRevisit,
    normalizedMetadata,
} from "./editors.ts";
assert.equal(priceCurrency(""), "USD");
assert.equal(priceCurrency("JPY"), "JPY");
const note = {
    date: "2024-02-29",
    nose: "Oak",
    palate: "Fruit",
    finish: "Dry",
    notes: "a\nb",
};
const tags = normalizedMetadata([" Smoke ", "smoke", "Oak"], []).tags;
assert.deepEqual(journalValues("note", note, tags), {
    ...note,
    rating: null,
    tags: ["smoke", "oak"],
});
assert.equal(
    journalValues("note", { ...note, rating: "0.0" }, []).rating,
    "0.0",
);
for (const change of [
    { rating: "10.1" },
    { date: "2025-02-29" },
    { notes: "界".repeat(5462) },
])
    assert.throws(() => journalValues("note", { ...note, ...change }, []));
assert.throws(() => journalValues("note", note, [" ".repeat(2)]));
const ref = "https://example.invalid/p";
const wish = {
    name: "Cedar",
    priority: "normal",
    currency: "USD",
    links: ref + "\n" + ref,
};
assert.deepEqual(journalValues("wish", wish, []), {
    name: "Cedar",
    priority: "normal",
    links: [ref, ref],
});
for (const links of [
    "javascript:x",
    "https://a@b",
    ref + "\n",
    Array(17).fill(ref).join("\n"),
])
    assert.throws(() => journalValues("wish", { ...wish, links }, []));
assert.equal(
    journalValues("wish", { ...wish, price: "0" }, []).target_minor,
    "0",
);
const actual = {
    capacity_ml: "700",
    location: "",
    currency: "USD",
    price: "90071992547409.93",
};
assert.deepEqual(journalValues("convert", actual, []), {
    capacity_ml: 700,
    location: "",
    cost_minor: "9007199254740993",
    currency: "USD",
});
const draft = "f".repeat(32) + "a".repeat(32),
    id = "c".repeat(32);
assert.equal(matchEntry([], draft, id), "missing");
assert.equal(matchEntry([{ id, bottle: null }], draft, id), "unlinked");
assert.equal(matchEntry([{ id, bottle: id }], draft, id), "other");
assert.equal(
    matchEntry([{ id, bottle: draft.slice(-32) }], draft, id),
    "found",
);
assert.equal(matchEntry([{ id }], id), "found");
// Never unlock a replacement purchase merely because read-back found no link.
for (const result of ["uncertain", "saved", "409"]) {
    assert.equal(canRevisit(result, "other", true), false);
    assert.equal(canRevisit(result, "unlinked", false), false);
    assert.equal(canRevisit(result, "unlinked", true), result === "409");
}
let invalid;
assert.throws(() =>
    journalValues(
        "note",
        { ...note, rating: "10.1" },
        [],
        (key) => (invalid = key),
    ),
);
assert.equal(invalid, "rating");
