# Caskhead on Debian and Ubuntu

This is a development candidate, not a published `.deb`. For try-out paths, see [installation](INSTALLATION.md). Use a disposable test account and synthetic data until the [native installer checks](../development/RELEASE_PROCESS.md#before-tagging) pass. The `.deb` targets Debian 13 or Ubuntu 26.04 on `amd64` or `arm64`; graphical qualification is still pending. Build and test separately on each target system. Do not use a package from a newer distribution on an older one.

## Install and open

Open the trusted `.deb` in your graphical package installer and choose **Install**. Dependency installation may need internet access. Once installed, find **Caskhead** in the applications menu and open it as your normal user. It opens [Collection](OWNER_UI.md#navigate-the-owner-interface) in a private WebKitGTK window without browser sign-in. No Nix, development tools, terminal or background service are needed to use it. If your desktop has no graphical installer for local `.deb` files, the administrative alternative is `sudo apt install ./caskhead_VERSION_ARCH.deb` (replace the example filename with the actual one).

Installing does not create a collection. On first launch, Caskhead uses `$XDG_DATA_HOME/caskhead`, or `~/.local/share/caskhead` if `XDG_DATA_HOME` is unset. To continue using a collection from another install, close that copy first. The app uses [the same data-directory settings](CLI_REFERENCE.md#available-now): set `CASKHEAD_DATA_DIR` to the absolute path in your graphical session for a menu launch, or run `caskhead-desktop --data-dir /absolute/private/path` as your normal user. Choosing a different directory opens a different collection.

Caskhead works offline after the app and its dependencies are installed. Label OCR is optional and requires a trusted local Tesseract executable and English model; neither is installed or downloaded by Caskhead. See the [Linux desktop OCR setup](INSTALLATION.md#optional-local-label-reading). A standard menu launch uses manual entry. If the private window cannot open, check that the desktop session and declared dependencies are available; do not disable the WebKit sandbox, run Caskhead as root or switch to a browser to open the private window.

## Upgrade or remove

[Back up and verify your collection](BACKUP_RESTORE.md) in a separate private location before upgrading. The candidate includes the `caskhead` CLI for `restore FILE --preview` and [recovery to a new directory](CLI_REFERENCE.md#recover-to-a-new-directory). Close Caskhead, install the newer `.deb` over the old one, then launch with the same data path. The package replaces application files only; schema upgrades happen on app launch. Check your bottles and photos after reopening. For rollback, use the previous package with a separate recovered copy of the verified pre-upgrade ZIP, never the migrated directory.

Removing or purging the `caskhead` package removes its application files and menu entry. It does not remove or migrate your database, photos, or backups, including a collection kept at a custom location. Keep collection data outside system package paths.

## Build and check a candidate

Use a clean checkout on the intended Debian/Ubuntu distribution and architecture. Supply a current native Rust/Cargo toolchain that can build the locked dependencies (the [Docker builder](../../Dockerfile) pins Rust 1.98.1 at this revision). Install `build-essential`, `binutils`, `dpkg-dev` and `python3` on the build machine. Put Node.js 24 (`node`, tested with 24.20.0) on the build PATH to embed and verify the owner assets. It is not a runtime dependency. Run as a regular user, outside a Nix build shell:

```sh
packaging/debian/build.sh
```

The output is `target/debian/caskhead_<Cargo version>-1_<architecture>.deb`. To choose the destination and a different Debian revision, pass both explicitly: `packaging/debian/build.sh /path/to/output 2`. The native package uses the locked Cargo build with bundled SQLite, derives shared library dependencies with `dpkg-shlibdeps`, and fixes the private helper path at compile time. It contains no service or package maintainer scripts.

Run `tests/debian-package.sh` on a Debian/Ubuntu build machine with `desktop-file-utils` added. The test substitutes a synthetic payload for Rust compilation, inspects both versioned archives, and exercises install, upgrade and purge against a temporary dpkg root with no live collection. This does not test the real Rust binary, dependency installation, the graphical installer or sandboxed viewer launch. For release evidence, use the exact real candidate in a clean graphical VM, install with its dependencies, launch from the menu, save a synthetic bottle and restart without internet access. Verify collection retention after upgrading and removing the package, and record the results for each tested distribution and architecture.
