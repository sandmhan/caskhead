import { createServer } from "node:http";
import { readFileSync } from "node:fs";
import { pathToFileURL } from "node:url";
export function preview() {
    const files = new Map([
        ["/", ["text/html", readFileSync("dist/index.html")]],
    ]);
    const entry = JSON.parse(readFileSync("dist/.vite/manifest.json"))[
        "index.html"
    ];
    for (const file of [entry.file, ...entry.css, ...(entry.assets ?? [])]) {
        const mime = {
            js: "text/javascript",
            css: "text/css",
            png: "image/png",
        }[file.split(".").pop()];
        if (!mime) throw Error(file);
        files.set("/" + file, [mime, readFileSync("dist/" + file)]);
    }
    return createServer((req, res) => {
        const file = files.get(req.url);
        if (
            !file ||
            req.method !== "GET" ||
            req.headers.host !== "127.0.0.1:4178" ||
            req.headers.cookie
        ) {
            res.writeHead(400).end();
            return;
        }
        res.writeHead(200, {
            "Content-Type": file[0],
            "Cache-Control": "no-store",
            "Referrer-Policy": "no-referrer",
            "X-Content-Type-Options": "nosniff",
            "Content-Security-Policy":
                "default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; frame-ancestors 'none'; form-action 'self'; base-uri 'none'",
        }).end(file[1]);
    }).listen(4178, "127.0.0.1");
}
if (import.meta.url === pathToFileURL(process.argv[1]).href) preview();
