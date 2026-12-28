// No npm imports, filesystem discovery, inlining or remote resolution.
import { stripTypeScriptTypes } from "node:module";
import { createHash } from "node:crypto";
import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
const source = (name) => readFileSync(new URL(name, import.meta.url), "utf8");
const files = [
    [
        "owner.js",
        "text/javascript",
        stripTypeScriptTypes(source("owner.ts")) +
            "\n" +
            stripTypeScriptTypes(source("collection.ts")) +
            "\n" +
            stripTypeScriptTypes(source("editors.ts")) +
            "\n" +
            stripTypeScriptTypes(source("dialog.ts")) +
            "\n" +
            stripTypeScriptTypes(source("journal.ts")) +
            "\n" +
            stripTypeScriptTypes(source("catalog.ts")) +
            "\nvoid mount((...args) => collection({photoLane,read,editorActions,journal}, ...args));\n",
    ],
    ["owner.css", "text/css", source("owner.css")],
];
const manifest = files.map(([name, mime, body]) => {
    if (
        /\b(?:import|eval)\b|sourceMappingURL|url\s*\(|data:|https?:/i.test(
            // The checked private download owns one short-lived blob URL.
            name === "owner.js"
                ? body.replace(
                      /\bURL\.(?:createObjectURL\(blob\)|revokeObjectURL\(a\.href\))/g,
                      "",
                  )
                : body,
        )
    )
        throw Error("unexpected dependency");
    return {
        path: `/owner/ui/assets/${name}`,
        mime,
        bytes: Buffer.byteLength(body),
        sha256: createHash("sha256").update(body).digest("hex"),
    };
});
const expected = JSON.stringify(manifest, null, 2) + "\n";
if (process.argv[2] === "--manifest") process.stdout.write(expected);
else {
    if (expected !== source("manifest.json"))
        throw Error("Owner asset manifest mismatch");
    for (const [name, , body] of files)
        writeFileSync(join(process.argv[2], name), body);
}
