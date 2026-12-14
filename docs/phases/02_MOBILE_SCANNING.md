# 02 MOBILE SCANNING

Prerequisite: 01_INVENTORY exit gate.

Requirement IDs: F05 F06 F07 N03.

## Work packages
- Owner session, LAN opt-in, PIN pairing, capture, decoder, catalog lookup, manual fallback, optional OCR, security tests.

## Acceptance and exit gate
Real phone capture; known/unknown/ambiguous flows; revoke/replay/CSRF/upload tests; OCR absent works.

Create individual issues for each vertical slice; include tests from TESTING_STRATEGY, update traceability and user docs, obtain review. No phase completion until actual evidence is recorded. Out of scope: unrelated later-phase features and external integrations.
