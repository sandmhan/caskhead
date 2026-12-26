import assert from "node:assert/strict";
import { reviewValues, saveOnce, pngHeader, storedValue } from "./editors.ts";
import {
    displayCost,
    minorCost,
    normalizedMetadata,
    needsReadback,
} from "./editors.ts";
for (const [raw, expected] of [
    ["49", "4900"],
    ["49.05", "4905"],
    ["0", "0"],
    ["0.1", "10"],
    ["90071992547409.93", "9007199254740993"],
    ["", ""],
]) {
    assert.equal(minorCost("USD", raw), expected);
    assert.equal(minorCost("USD", displayCost("USD", expected)), expected);
}
assert.throws(() => minorCost("USD", "1.999"));
assert.equal(minorCost("CAD", "49"), "49");
assert.deepEqual(
    normalizedMetadata(
        ["Gift", " gift ", "A\nB"],
        [[" field ", "text", "A\r\nB"]],
    ),
    { tags: ["gift", "a\nb"], fields: [["field", "text", "A\r\nB"]] },
);
assert.equal(needsReadback("409", true), true);
assert.equal(needsReadback("409", false), false);
assert.equal(storedValue("a\r\nb", "a\nb"), "a\r\nb");
assert.equal(storedValue("a\r\nb", "changed"), "changed");
assert.throws(() => reviewValues("release", { name: "Rye", abv_bp: "10001" }));
assert.throws(() => reviewValues("new", { name: "X\nY", capacity_ml: "700" }));
assert.throws(() =>
    reviewValues("new", { name: "X", capacity_ml: "700", kind: "\u0000" }),
);
const money = {
    location: "East",
    purchase_date: "",
    currency: "USD",
    cost_minor: "9007199254740993",
};
assert.equal(reviewValues("acquisition", money).cost_minor, money.cost_minor);
assert.equal(
    reviewValues("new", {
        ...money,
        cost_minor: "0",
        capacity_ml: "750",
        name: "Rye",
        brand: "",
        kind: "",
    }).cost_minor,
    "0",
);
assert.throws(() => reviewValues("acquisition", { ...money, currency: "" }));
assert.throws(() =>
    reviewValues("acquisition", {
        ...money,
        cost_minor: "9223372036854775808",
    }),
);
for (const [status, remaining_ml] of [
    ["finished", "5"],
    ["opened", "0"],
    ["sealed", "50"],
])
    assert.throws(() =>
        reviewValues("contents", { status, remaining_ml, capacity_ml: "750" }),
    );
assert.equal(
    reviewValues("contents", {
        status: "opened",
        remaining_ml: "375",
        capacity_ml: "750",
    }).remaining_ml,
    375,
);
assert.equal(
    reviewValues("barcode", {
        format: "EAN_8",
        digits: "00000116",
        package_ml: "750",
    }).digits,
    "00000116",
);
assert.throws(() => pngHeader(new Uint8Array(32)));
let calls = 0;
const submit = saveOnce(async () => {
    calls++;
    throw Error("lost response");
});
assert.equal(await submit(), "uncertain");
await submit();
assert.equal(calls, 1);
for (const [status, result] of [
    [409, "409"],
    [422, "422"],
    [500, "uncertain"],
    [408, "uncertain"],
    [200, "uncertain"],
])
    assert.equal(await saveOnce(async () => ({ status }))(), result);
assert.equal(
    await saveOnce(async () => ({ type: "opaqueredirect" }))(),
    "saved",
);
