FROM docker.io/library/rust:1.98.1-trixie@sha256:a8a5f0a1e5fe7dfe1d352591e4a1c7dd2c08fd70475cae872cf3458ba0df0546 AS build
WORKDIR /build
COPY Cargo.toml Cargo.lock ./
COPY src/ src/
COPY migrations/ migrations/
RUN cargo build --release --locked --features container

# CI-only prototype. The runtime below copies from build, not this stage.
FROM build AS decoder-test
COPY tests/decoder.rs tests/
COPY fixtures/retail-codes.txt fixtures/
RUN cargo test --release --locked --features container --test decoder --no-run
RUN --network=none cargo test --release --locked --offline --features container --test decoder

# Only --target owner-ui needs the Node builder. No registry packages or demo inputs.
FROM docker.io/library/node:24.20.0-trixie-slim@sha256:50c3b2f6988dfc307b86e5301d69611af31f4789bdf232863b07d3b02fe55ae0 AS ui-node
FROM build AS ui-build
COPY --from=ui-node /usr/local/bin/node /usr/local/bin/node
COPY build.rs ./
COPY frontend/owner/ frontend/owner/
RUN --network=none cargo build --release --locked --offline --features container,owner-ui

FROM docker.io/library/debian:trixie-slim@sha256:8aa5a7bf5a1955bddbe7d74fcdd0b91ab30e74362a8b73af672b0481b35b44a0 AS runtime
COPY LICENSE /usr/share/doc/caskhead/LICENSE
ENV CASKHEAD_DATA_DIR=/data
USER 1000:1000
HEALTHCHECK --interval=5s --timeout=3s --retries=5 CMD ["/bin/bash", "-ec", "exec 3<>/dev/tcp/127.0.0.1/8080; printf 'GET /healthz HTTP/1.1\r\nHost: 127.0.0.1:8080\r\nConnection: close\r\n\r\n' >&3; read -r proto status rest <&3; test \"$status\" = 200"]
ENTRYPOINT ["/usr/local/bin/caskhead"]
CMD ["serve"]

FROM runtime AS owner-ui
COPY --from=ui-build /build/target/release/caskhead /usr/local/bin/caskhead

FROM runtime AS legacy
COPY --from=build /build/target/release/caskhead /usr/local/bin/caskhead
