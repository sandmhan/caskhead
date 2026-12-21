# 06 RELEASE HARDENING

Prerequisite: 05_DATA_PORTABILITY exit gate.

Requirement IDs: N01 N02 N03 N04 N05 N06 N07.

## Work packages
- Full regression, security, accessibility, performance, platform tests, docs and release artifacts.

## Acceptance and exit gate
All IDs traced, no high/critical defects, owner approval, v1.0.0 tag. The [native installer checks](../development/RELEASE_PROCESS.md#before-tagging) must pass **before** creating a release tag.

Create individual issues for each vertical slice; include tests from TESTING_STRATEGY, update traceability and user docs, obtain review. No phase completion until actual evidence is recorded. Out of scope: unrelated later-phase features and external integrations.
