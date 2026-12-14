# ADR 0003: Keep loopback publication at the Compose boundary

Status: implementation decision under the standing phase 00 contract, subject to review.

A listener on the container's own loopback cannot receive connections forwarded to its bridge interface. Host networking is neither required nor portable. A separate forwarding proxy would add another process, dependency and shutdown path.

Use the normal `serve` loopback listener by default, even in the image. Only builds with the `container` Cargo feature include `container-serve`. Compose explicitly invokes this command on the project's private bridge. It binds all container IPv4 interfaces on 8080; the host publishes **only** `127.0.0.1:8080`. Keep the ports identical for Host validation. Never invoke this command on the host or with host networking. Do not attach other services to the bridge. Use current Docker with loopback port isolation (Engine 28 or newer), standard NAT and no direct routing to containers.

This is not LAN support or authentication. A host process or another container on the same bridge may reach the listener and supply a valid Host. Only the health endpoint is available. Require the owner bootstrap and request protections in [network security](../NETWORK_SECURITY.md) before exposing collection data or mutations. Do not infer identity from peer addresses.

The non-root runtime uses a read-only root filesystem and writes to the pre-created `/data` bind mount. No schema change. [Compose smoke](../../../tests/compose-smoke.sh) checks publication, health, Host rejection, restart with a synthetic row and the same image without a network. Docker Desktop qualification is separate. Reverting to native `serve` requires stopping Compose first and selecting the same compatible data directory, not copying a live database.
