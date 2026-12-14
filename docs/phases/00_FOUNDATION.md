# 00 FOUNDATION

Prerequisite: owner-approved charter.

Requirement IDs: N01 N02 N05 N07.

## Work packages
- Initialize Cargo, module skeleton, config, health endpoint, migrations harness, flake/lock, Docker/Compose, CI, test fixtures and asset provenance. Prototype decoder on target platforms.
- ADR selection.

## Acceptance and exit gate
Clean checkout builds and starts via both methods; persistent data path; CI active; no external runtime requests.

Create individual issues for each vertical slice; include tests from TESTING_STRATEGY, update traceability and user docs, obtain review. No phase completion until actual evidence is recorded. Out of scope: unrelated later-phase features and external integrations.
