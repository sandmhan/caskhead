# ADR 0003: Keep loopback publication at the Compose boundary

Updated for #204 (N02, N03): Docker Compose and local rootless Podman. The browser is an alternative to, not a replacement for, the native window.

A listener on the container's own loopback cannot receive connections forwarded to its bridge interface. Host networking is neither required nor portable. A separate forwarding proxy would add another process, dependency and shutdown path.

Use the normal `serve` loopback listener by default, even in the image. Only builds with the `container` Cargo feature include `container-serve`. Both [launchers](../../user/CONTAINERS.md) explicitly invoke `container-serve --owner` on a dedicated bridge. Omitting `--owner` preserves the health-only diagnostic. It binds all container IPv4 interfaces on 8080; the host publishes **only** `127.0.0.1:8080`. Keep the ports identical for Host validation. Never invoke this command on the host or with host networking. Do not attach other services to the bridge. Use current Docker with loopback port isolation (Engine 28 or newer), standard NAT and no direct routing to containers.

This is not LAN support or authentication. A host process or another container on the same bridge may reach the listener and supply a valid Host. Reuse the [one-time file, session and mutation protections](../NETWORK_SECURITY.md) of the browser owner router. Match the public loopback authority, never infer identity from peer addresses or forwarded headers, and never start the separate phone listener. Only give the owner access to the bind mount. Trust the local host, engine, image and bridge: plaintext HTTP cannot protect against their compromise. Do not use a remote daemon or shared bridge.

The non-root runtime uses a read-only root filesystem and writes to the pre-created `/data` bind mount. No schema change. [Compose smoke](../../../tests/compose-smoke.sh) checks publication, health, Host rejection, restart with a synthetic row and the same image without a network. Docker Desktop qualification is separate. Reverting to native `serve` requires stopping Compose first and selecting the same compatible data directory, not copying a live database.
