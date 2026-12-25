# Glossary

| Term | Meaning |
| --- | --- |
| Release | Shared catalog entry for a product or batch. Purchases may share a release without sharing prices, photos or history. Retiring a release blocks new purchases against it, not access to existing purchases. |
| Bottle | One physical owned instance, including a bottle or can of a non-whiskey drink. A Bottle ID does not identify its release or its physical label. Archiving hides it from default views without deleting history. |
| Revision | Version of a stored record used to detect changes since review. A stale edit is rejected rather than overwriting a newer one. |
| GTIN-14 | Normalized 14-digit retail identifier used as the barcode lookup key. A local match also has a release and package size. |
| Flight | Ordered tasting draw. The private host view knows the assignments; the anonymous sheet shows numbered slots without bottle identities. |
| Infinity bottle | Blend built from recorded additions and withdrawals. Its ledger retains the source label and strength for each addition. |
| Full backup | Private ZIP containing SQLite data and referenced photos, including historical versions. Unlike logical JSON or CSV, it can recover the collection with photos. |
| LAN | Local area network. Phone access explicitly opens a listener on a trusted private LAN; it is separate from the loopback owner interface. |
| ADR | Architecture decision record. |
| Gate | Verified phase completion, distinct from implementation or test preparation. |

See [caskhead(1)](user/CASKHEAD.md) for user controls and the [data model](architecture/DATA_MODEL.md) for storage details.
