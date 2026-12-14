# 05 DATA PORTABILITY

Prerequisite: 04_COLLECTOR_TOOLS exit gate.

Requirement IDs: F14 F15 F16 F17.

## Work packages
- Complete CSV import, JSON schema, full backup/restore, CLI parity and cross-platform migration.

## Acceptance and exit gate
Roundtrip fixtures, failed restore preserves original, CLI exit codes and filtered export.

Create individual issues for each vertical slice; include tests from TESTING_STRATEGY, update traceability and user docs, obtain review. No phase completion until actual evidence is recorded. Out of scope: unrelated later-phase features and external integrations.
