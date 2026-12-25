// Against a fresh WebKitGTK MiniBrowser, not an owner profile.
import assert from "node:assert/strict";
import { writeFile } from "node:fs/promises";
import { preview } from "./serve.mjs";
const server = preview();
let path = "/session";
async function call(route, body, method = body ? "POST" : "GET") {
    const response = await fetch("http://127.0.0.1:9587" + path + route, {
        method,
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(body),
    });
    const { value } = await response.json();
    if (!response.ok) throw Error(JSON.stringify(value));
    return value;
}
const run = (script, ...args) => call("/execute/sync", { script, args });
const get = (s) => run("return " + s);
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const key = async (value) => {
    await call("/element/active").then((el) => send(el, value));
    await wait(70);
};
const send = (el, text) =>
    call(`/element/${Object.values(el)[0]}/value`, { text });
const find = (selector) =>
    call("/element", { using: "css selector", value: selector });
async function click(selector) {
    const el = await find(selector);
    await call(`/element/${Object.values(el)[0]}/click`, {});
    await wait(90);
}
const active = (selector) =>
    get(`document.activeElement.matches('${selector}')`);
async function size(width, height) {
    for (let i = 0; i < 3; i++) {
        const [w, h] = await get("[innerWidth,innerHeight]");
        if (w === width && h === height) return;
        const rect = await call("/window/rect");
        await call("/window/rect", {
            x: 0,
            y: 0,
            width: rect.width + width - w,
            height: rect.height + height - h,
        });
        await wait(150);
    }
    assert.deepEqual(await get("[innerWidth,innerHeight]"), [width, height]);
}
async function shot(name) {
    await wait(250);
    console.log(
        name,
        await get(
            '[innerWidth,innerHeight,document.documentElement.scrollWidth,document.documentElement.scrollHeight,Array.from(document.querySelectorAll("*")).filter(el=>el.getBoundingClientRect().right>innerWidth).slice(0,5).map(el=>el.tagName+el.className)]',
        ),
    );
    assert.equal(
        await get("document.documentElement.scrollWidth<=innerWidth"),
        true,
        name,
    );
    assert.deepEqual(
        await get(
            `window.violations.filter(v=>v!=='img-src '+location.origin+'/favicon.ico')`,
        ),
        [],
    );
    assert.equal(
        await get('document.querySelectorAll("style,[style]").length'),
        0,
    );
    assert.equal(
        await get(
            'Array.from(document.querySelectorAll("canvas")).every(c=>c.dataset.ready)',
        ),
        true,
        name,
    );
    if (process.env.GALLERY)
        await writeFile(
            `${process.env.GALLERY}/${name}.png`,
            Buffer.from(await call("/screenshot"), "base64"),
        );
}
try {
    const base = "http://127.0.0.1:4178/";
    for (const [url, options] of [
        [base + "owner/collection", {}],
        [base + "?preview", {}],
        [base, { method: "POST" }],
        [base, { headers: { Cookie: "synthetic=test" } }],
    ]) {
        assert.equal((await fetch(url, options)).status, 400);
    }
    const response = await fetch(base);
    const policy = response.headers.get("Content-Security-Policy");
    const { readFile } = await import("node:fs/promises");
    assert(policy?.startsWith("default-src 'none';"));
    assert(
        (await readFile("../src/web/owner.rs", "utf8")).includes(
            `HeaderValue::from_static("${policy}")`,
        ),
    );
    assert.equal(response.headers.get("Cache-Control"), "no-store");
    const session = await call("", {
        capabilities: {
            alwaysMatch: {
                browserName: "MiniBrowser",
                "webkitgtk:browserOptions": {
                    args: [
                        "--automation",
                        "--private",
                        "--proxy=http://127.0.0.1:1",
                        "--ignore-host=127.0.0.1",
                    ],
                },
            },
        },
    });
    path += "/" + session.sessionId;
    console.log(session.capabilities.browserVersion);
    await call("/url", { url: "http://127.0.0.1:4178/" });
    await size(1440, 1020);
    const title = () => get('document.querySelector("h1")?.textContent');
    assert.equal(await title(), "Collection");
    async function contrast() {
        const colors = await get(
            `Object.fromEntries(['ink','quiet','action','on','problem','good','edge','surface','selected','canvas','rail'].map(name=>[name,getComputedStyle(document.querySelector('main')).getPropertyValue('--'+name).trim()]))`,
        );
        function luminance(token) {
            const rgb =
                colors[token] === "white" ? "ffffff" : colors[token].slice(1);
            return rgb.match(/../g).reduce((sum, v, i) => {
                const n = parseInt(v, 16) / 255;
                return (
                    sum +
                    [0.2126, 0.7152, 0.0722][i] *
                        (n <= 0.04045
                            ? n / 12.92
                            : ((n + 0.055) / 1.055) ** 2.4)
                );
            }, 0);
        }
        function ratio(a, b) {
            const x = luminance(a) + 0.05,
                y = luminance(b) + 0.05;
            return Math.max(x / y, y / x);
        }
        const text = [ratio("action", "on")],
            edge = [];
        for (const bg of ["canvas", "surface", "rail", "selected"]) {
            for (const fg of ["ink", "quiet", "action", "problem", "good"])
                text.push(ratio(bg, fg));
            edge.push(ratio("edge", bg));
        }
        console.log(
            "Minimum text / boundary contrast",
            Math.min(...text),
            Math.min(...edge),
        );
        assert(Math.min(...text) >= 4.5);
        assert(Math.min(...edge) >= 3);
    }
    const enter = "\uE007",
        esc = "\uE00C",
        tab = "\uE004",
        right = "\uE014";
    assert.equal(
        await get(
            'document.querySelectorAll(".grid-list .bottle canvas").length',
        ),
        8,
    );
    assert(
        await get(
            'document.querySelector("#root > div").classList.contains("Paper")',
        ),
        "Start gallery with light OS preference",
    );
    await shot("collection");
    await key(tab);
    assert(await active("#add"));
    await key(enter);
    assert(await active("dialog h2"));
    await key(tab);
    assert(await active("#addPreview"));
    await key(enter);
    assert(await active("dialog h2"));
    await key(esc);
    assert(await active("#add"));
    await key(tab);
    assert(await active("#search"));
    await key(tab);
    assert(await active("#filters"));
    await key(enter);
    assert(await active("dialog h2"));
    await key(tab);
    assert(await active("dialog select"));
    await key("\uE015");
    await key(tab);
    await key(enter);
    assert(await active("#filters"));
    assert.equal(await get('document.querySelectorAll(".bottle").length'), 6);
    await click("#reset");
    await send(await find("#search"), "Starlit");
    await wait(120);
    assert.equal(await get('document.querySelectorAll(".bottle").length'), 2);
    await click("#reset");
    await click("label[for=shelf]");
    await key(right);
    await shot("cards");
    await key(right);
    assert.equal(await get('document.querySelectorAll("tbody tr").length'), 8);
    await shot("table");
    await click("label[for=shelf]");
    await key(tab);
    assert(await active(".bottle"));
    await key(enter);
    assert(await active("h1"));
    await key(tab);
    assert(await active("#photo"));
    await key(enter);
    await key(esc);
    assert(await active("#photo"));
    const checkPhotoFocus = async () => {
        assert(await active("#photo"));
        assert.deepEqual(
            await get(
                "[getComputedStyle(document.activeElement).outlineStyle, getComputedStyle(document.activeElement).outlineWidth, getComputedStyle(document.activeElement).outlineOffset]",
            ),
            ["solid", "3px", "3px"],
        );
        assert(
            await get(
                'document.querySelector("#photo").getBoundingClientRect().top - document.querySelector(".portrait .well").getBoundingClientRect().bottom >= 6',
            ),
        );
    };
    await checkPhotoFocus();
    await shot("details");
    await click("#photo");
    assert(await active("dialog h2"));
    await shot("photo");
    await key(esc);
    assert(
        await active("#photo"),
        await get("document.activeElement.outerHTML.slice(0,200)"),
    );
    await key(tab);
    assert(await active("#taste"));
    await key(enter);
    await send(await find("#rating"), "10.1");
    await click("#review");
    assert(await active("#errors"));
    await click("#clear");
    await send(await find("#rating"), "8.6");
    await send(await find("#nose"), "Dried cherry");
    await send(await find("#palate"), "Rye bread and honey");
    await send(await find("#finish"), "Pepper");
    await send(await find("#tags"), "fruit");
    await key(enter);
    await send(await find("#tags"), "spice");
    await key(enter);
    assert.equal(await get('document.querySelectorAll(".tag").length'), 2);
    await shot("tasting");
    await key(tab);
    await key(tab);
    await key(tab);
    await key(tab);
    assert(await active("#review"));
    await key(enter);
    assert(await active("dialog h2"));
    await shot("review");
    await key(esc);
    await click('aside a[href="#overview"]');
    await key(esc);
    assert.equal(
        await get('document.querySelector("#nose").value'),
        "Dried cherry",
    );
    await click("#cancel");
    await click("#discard");
    await click("#back");
    assert.equal(
        await get("document.activeElement.dataset.purchase"),
        "000000000000000000000000000000c9",
    );
    await click("aside #theme");
    await click('aside a[href="#overview"]');
    assert(
        await get(
            'document.querySelector("#root > div").classList.contains("Night")',
        ),
    );
    await shot("overview");
    await click('aside a[href="#collection"]');
    await shot("night");
    await size(414, 908);
    await shot("night-414");
    await size(390, 908);
    await shot("night-mobile");
    await click("#menu");
    await shot("menu");
    await click("dialog #theme");
    await key(esc);
    await shot("mobile");
    assert(
        await get(
            'document.querySelectorAll(".bottle")[1].offsetTop===document.querySelector(".bottle").offsetTop',
        ),
    );
    await size(414, 908);
    await shot("paper-414");
    await size(320, 820);
    await shot("small");
    await click("label[for=table]");
    await shot("small-table");
    await click(".bottle");
    await key(tab);
    await key(enter);
    assert(await active("dialog h2"));
    await key(esc);
    await checkPhotoFocus();
    await shot("small-detail");
    await key(tab);
    assert(await active("#taste"));
    await key(enter);
    await send(await find("#nose"), "ملاحظات التذوق · 柑橘 · é ".repeat(5));
    await click("#review");
    await shot("small-review");
    await key(tab);
    assert(await active("dialog button.bg-primary"));
    await key(tab);
    assert(await active("dialog button:last-child"));
    await key(esc);
    await click("#clear");
    await send(await find("#rating"), "0");
    await size(720, 510);
    assert(await get('document.querySelector("#nose").value.includes("柑橘")'));
    await click("#review");
    assert(
        await get(
            'document.querySelector("dialog").innerText.includes("柑橘")',
        ),
    );
    await click("dialog button.bg-primary");
    await size(1440, 1020);
    await click('aside a[href="#system"]');
    for (const theme of ["Paper", "Night"])
        for (const density of ["Comfortable", "Compact"]) {
            await click(`label[for=${theme}]`);
            await click(`label[for=${density}]`);
            await shot(theme + "-" + density);
            assert.equal(
                await get('document.querySelector(".samples tr").offsetHeight'),
                density === "Compact" ? 48 : 56,
            );
            await contrast();
        }
    for (const state of ["Loading", "Empty", "Error", "Conflict"]) {
        await click("#" + state);
        await shot(state);
        await key(tab);
        assert(await active("#recover"));
        await key(tab);
        await key(tab);
        assert(await active("#recover"));
        await key(enter);
        assert(await active("#" + state));
    }
    await click("label[for=System]");
    assert(await get('document.querySelector("#System").checked'));
    assert(
        await get(
            'performance.getEntriesByType("resource").every(r=>r.name.startsWith(location.origin+"/assets/"))',
        ),
    );
    console.log("WebKit interaction and policy checks passed");
} finally {
    server.close();
    if (path != "/session") await call("", undefined, "DELETE");
}
