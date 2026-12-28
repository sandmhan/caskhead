# Security policy

## Report a vulnerability privately

Use **Report a vulnerability** on the [repository Security page](https://github.com/sandmhan/caskhead/security) if private reporting is enabled. If it isn't, contact the repository owner privately. Don't post vulnerability details, credentials or a private backup in an issue, pull request or public discussion.

Include the affected revision and platform, launch mode (private desktop, standalone browser service, paired phone, Docker Compose or rootless Podman), owner UI mode (default or legacy) if relevant, impact, and the smallest steps you can describe using synthetic data. Don't include PINs, one-time sign-in files, cookies, personal collection data or private network addresses. Caskhead is an Alpha project and does not guarantee a response or maintenance SLA.

## Run Caskhead privately

- Prefer the [Linux desktop app](docs/user/INSTALLATION.md#linux-desktop). It opens only a per-window loopback listener. Lock your screen or close every window when away. The [loopback browser UI](docs/user/OWNER_UI.md) requires a private one-time sign-in file in both the default and legacy views.
- Enable the [phone preview](docs/user/USER_GUIDE.md#pair-a-phone-native-preview) only on trusted private Wi-Fi. Pairing doesn't encrypt HTTP. Never use public Wi-Fi, forward a port, use host networking or expose Caskhead to the internet. Revoke phone access before signing out, or stop the service. Browser owner sign-out alone does not revoke a phone session.
- Use the [Docker Compose or rootless Podman launcher](docs/user/CONTAINERS.md) only on a trusted local engine with a dedicated bridge, loopback publishing and no direct routing. Neither launcher enables phone pairing. Protect `data` and the one-time file. A bridge is not an authentication boundary; never attach untrusted workloads or forward the owner port.
- Keep the data directory local and private. ZIP, JSON and CSV transfers are unencrypted; use separate protected storage and [verify backups](docs/user/BACKUP_RESTORE.md#verify-a-backup). Never open raw CSV in a spreadsheet, and restore only a trusted archive. Checksums detect damage; they do not authenticate a sender.

See the [threat model](docs/architecture/NETWORK_SECURITY.md) and [qualification status](docs/ACCEPTANCE.md) for boundaries and outstanding checks.
