import assert from "node:assert/strict";
import { photoLane } from "./owner.ts";
const csrf = "f".repeat(64),
    a = { bottle: "a".repeat(32), revision: "1", has_photo: true },
    b = { ...a, bottle: "b".repeat(32) };
const painted = [],
    closed = [],
    reads = [];
let reply, finish;
globalThis.fetch = async (url, options) => {
    assert.equal(url, "/owner/photo");
    assert.equal(options.headers["X-Caskhead-Csrf"], csrf);
    assert.equal(options.redirect, "error");
    assert.equal(options.mode, "same-origin");
    reads.push(options.headers["X-Caskhead-Bottle"]);
    return reply;
};
const image = () =>
    new Response("png", {
        headers: {
            "Content-Type": "image/png",
            "X-Caskhead-Revision": "1",
            "Content-Length": "3",
        },
    });
globalThis.createImageBitmap = () =>
    new Promise((resolve) => {
        finish = (name) =>
            resolve({
                name,
                width: 900,
                height: 300,
                close() {
                    closed.push(name);
                },
            });
    });
const canvas = {
    getContext: () => ({ drawImage: (i) => painted.push(i.name) }),
};
const message = {};
let expired = false;
const show = photoLane(csrf, () => (expired = true));
reply = image();
const first = show(a, canvas, message);
await new Promise(setImmediate);
reply = image();
const second = show(b, canvas, message);
assert.equal(canvas.width, 0);
assert.equal(reads.length, 1);
finish("old");
await first;
await new Promise(setImmediate);
finish("new");
await second;
assert.deepEqual(reads, [a.bottle, b.bottle]);
assert.deepEqual(painted, ["new"]);
assert.deepEqual(closed, ["old", "new"]);
assert.equal(canvas.width, 512);
await show({ ...a, has_photo: false }, canvas, message);
assert.equal(canvas.width, 0);
assert.equal(reads.length, 2);
for (const [response, pattern] of [
    [new Response(null, { status: 429 }), /busy/i],
    [new Response(null, { status: 500 }), /unavailable/i],
    [image(), /changed/i],
    [image(), /unavailable/i],
]) {
    reply = response;
    if (pattern.source === "changed")
        reply.headers.set("X-Caskhead-Revision", "2");
    else if (reply.ok) reply.headers.set("Content-Length", "10485761");
    await show(a, canvas, message);
    assert.match(message.textContent, pattern);
    assert.equal(canvas.width, 0);
}
reply = new Response(null, { status: 401 });
await show(a, canvas, message);
assert(expired);
