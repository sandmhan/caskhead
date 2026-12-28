# Release
Create release branch, freeze features, bump Cargo version/changelog, verify lockfiles and docs. Run full CI, manual platform/mobile tests, offline and restore drill, audit licenses/security. The owner must authorize the release and integration into `main` separately from [development PR review](AGENT_WORKFLOW.md#development-pr-review). Merge through a PR with all required checks.

[Assemble and verify Rust notices offline](LICENSE_AUDIT.md#assemble-and-verify-rust-notices-offline).
Check the covered source, license texts and recipient instructions in every actual
package. Review other shipped components separately; staging is not acceptance.

## Before tagging

**Do not create a release tag until the installers pass these checks** ([#277](https://github.com/sandmhan/caskhead/issues/277), N02):

1. Build versioned `.deb` packages for Debian/Ubuntu, `.pkg` installers for macOS and equivalent graphical installers for other supported desktop targets from the exact proposed tag commit. Complete applicable signing and notarization.
2. On a clean system for each supported target, open the downloaded installer, install graphically, launch from the applications menu or Finder, save a sample bottle and verify it survives relaunch. No terminal, Nix or development tools should be required.
3. Record the commit, version, platforms, test results and SHA-256 checksums. Retain the tested files. If the commit or artifacts change, repeat verification. A source archive or Nix build alone does not qualify.

## Tag and publish

With owner approval, create the annotated `v*` tag matching the version on that verified commit. Wait for the tag's Release macOS verification workflow to succeed on that exact commit before attaching the tested installers, checksums and notes to the release. Merge main back into develop. For failed release do not move tag; fix and issue new patch. Document upgrade backup and rollback via previous binary plus pre-upgrade backup; never assume down migrations safe. Recipient can fork without secrets or private infrastructure.
