# Owner frontend

## Embedded owner UI

The redesigned Collection, Overview, Collector tools and Transfers are the default in current builds. Run them through the Rust application using the [Nix, Docker Compose or rootless Podman instructions](../docs/user/OWNER_UI.md). The Rust server retains authorization and mutations; the renderers use the same data.

[`owner/build.mjs`](owner/build.mjs) uses build-time Node.js 24 to strip types from the local `owner/*.ts` sources, verify the fixed asset manifest and generate JS and CSS embedded by [Cargo](../build.rs). Nix and the container builders supply Node; no npm install, React/Vite build, external assets or Node runtime is needed. After an intentional embedded asset change, regenerate the manifest with `node frontend/owner/build.mjs --manifest > frontend/owner/manifest.json` from the repository root and review the diff. Run focused `node --test frontend/owner/*.test.mjs` checks for the shipped renderer. See the [CI guide](../docs/development/CI_CD.md) for build and qualification boundaries.

## Historical G1 standalone synthetic preview

The remaining instructions reproduce the [G1 prototype](../docs/ui-redesign/g1/README.md) and its gallery, not the shipped owner UI. No owner service, collection, data directory, paired phone or authenticated session. Use a **fresh private profile**: loopback cookies are not isolated by port. Do not enter personal data. Run from this directory in the repository, not against a live Caskhead instance.

```sh
# Node 24.20.0, npm 11.19.0, Python 3 (tested 3.14.7)
npm ci --ignore-scripts
npm run build
npm start
# Open http://127.0.0.1:4178/ ; Ctrl-C to stop.
```

After acquisition `npm ci --offline --ignore-scripts` works with a populated npm cache for the same platform. Rebuild after edits. `demo.py` imports only checked-in fixture definitions, not the generator's backup command. `demo.json`, `dist` and `node_modules` are disposable. No Vite dev server: HMR and style injection are not representative of the owner policy. `serve.mjs` serves only the compiled manifest entry and assets on loopback. No cookies accepted, no persistence, API, service worker or inline bootstrap. This test listener is **not** an application packaging decision.

### Reproduce G1 checks

Use a dedicated Linux desktop or authenticated Xvfb display (light OS preference for the gallery, 96 dpi, at least 1600×1200). Stop the preview. Run `WebKitWebDriver --port=9587` on loopback with a new private HOME, a working display and local fonts. MiniBrowser's native toolbar can otherwise impose a 447 px minimum: in that *temporary HOME only*, use `.config/gtk-3.0/gtk.css` containing `toolbar *, headerbar *, entry, button, image {min-width:0; margin:0; padding:0; font-size:9px;}`. This changes browser chrome, not document CSS. No sandbox or TLS exceptions. Use the same display environment for the driver as for MiniBrowser. Keep the browser window focused even at 320 px. On bare Xvfb keep an X client connected (to avoid a display reset) and park the pointer at 10,10 in the browser chrome before the run, e.g. `xdotool mousemove 10 10` on the test display. Otherwise pointer-root focus can leave the window on resize and suppress the keyboard ring.

```sh
npm run build                    # strict tsc before production Vite
npm test                         # starts and stops its own preview
# Optional: use a fresh ignored directory per candidate
mkdir -p ../review-artifacts
GALLERY=$(mktemp -d ../review-artifacts/g1.XXXXXX) npm test
npm audit --ignore-scripts       # online registry advisory check, not runtime
```

`browser.mjs` uses W3C WebDriver directly, a private window and a dead HTTP proxy except 127.0.0.1. It checks component behavior in the real renderer (choices, inputs, modal focus cycle and return, validation, photo canvas, measured rows), then interactions, CSS token contrast, policy headers, no injected styles, resource paths and page width. The only tolerated CSP report is WebKit's automatic `/favicon.ico` probe, denied by `default-src 'none'`. A different browser version, local fonts, DPI or locale can change captures. Tested on WebKitGTK 2.54.3; no other engine qualified. See [gallery and limitations](../docs/ui-redesign/g1/README.md).

### G1 review evidence and image safeguards

G1 screenshots are synthetic PR artifacts, never app assets. To reproduce an exact G1 gallery from this preview, use a fresh `GALLERY`, check the expected names and count, and retain the gallery with its candidate SHA. Do not use the preview to judge the embedded app or reuse G1 evidence for changed inputs.

For licensed images shipped with the app, our default guardrail is **1 MiB or larger** per raster. Put these in `frontend/assets/large/` (reserved for LFS; attributes match paths, not sizes). Keep smaller files outside it in ordinary Git. Never add uploads, user data or captures there. From the repository root with Git LFS installed:

```sh
git lfs install --local  # in your own clone, not a shared worktree
git add frontend/assets/large/
python3 .github/check-app-images.py  # staged blobs; also checked by G1 CI
git lfs status
```

Keep the LFS pre-push hook enabled. Before packaging from a clean clone, run `git lfs pull` and `git lfs fsck`; fail if either fails, if any shipped file still begins with `version https://git-lfs.github.com/spec/v1`, or if the image cannot be decoded. Check the actual build inputs and packaged output, not just the LFS cache. Hydrate before offline builds; a build that just copies pointers is not valid.

### G1 prototype stack decision

- React for coordinated transient views and frozen review; no client router, server calls, authentication or store. TS strict, exact optional properties and checked indexed access. Python derives demo data and staging paths from repository fixtures; only approved demo art is clipped. `View photo` shows the full original. No image URLs in markup: bounded local fixture PNGs fetched as bytes and decoded to canvas. This is not an upload validator or production transfer lane.
- Vite production graph with manifest and no inlined assets, Tailwind static utility scan limited to TSX. Reset applies only inside this isolated document. CSS roles in `style.css`, narrow layouts in `responsive.css`. Only OS fonts. Lucide SVGs and original local barrel/landscape geometry; no runtime registry, external fonts or dynamic styles. Vite warns about Lucide's `use client` directive: this entire entry is already client-only.
- Adapted [shadcn Button and Input](https://github.com/shadcn-ui/ui/tree/7d685c2bd1f478c9227ccf762c5724d98d15bbcd/apps/v4/registry/new-york-v4/ui) in `ui.tsx` ([MIT](SHADCN-LICENSE.md)). Inspected the source, removed polymorphic Slot, variant runtime, shadow/opacity focus defaults and class merging. Fixed utility variants and native elements only; native dialog, select, disclosure, table and radio groups avoid portal styles. No registry CLI. [Locked inventory and notices](DEPENDENCIES.md) includes build-only tools and platform variants. No shipping decision: repeat licensing, advisories, reproducibility and native WebKit checks before integration.
