# The test IdP's image (#3), built by the cluster job for each run and loaded into its throwaway cluster:
# never pushed to a registry. Build it from this directory: `docker build -t testidp:run testidp`.
#
# It builds in the image build.lock pins (cargo is on its PATH) and runs on the base oauth's release image
# runs on; both by digest, so a rebuild of a commit builds and ships what was scanned. Move them with
# build.lock and with oauth's Dockerfile.
ARG BUILD_IMAGE=ghcr.io/tacplus-dev/tacplus/build:20261207-5728ae2@sha256:52a39440d2ab043326e77e579bd623ef765e71e4b305ee308136f28de3f5c859
ARG BASE_IMAGE=debian:trixie-slim@sha256:8aa5a7bf5a1955bddbe7d74fcdd0b91ab30e74362a8b73af672b0481b35b44a0

FROM ${BUILD_IMAGE} AS build
WORKDIR /workspace/testidp
COPY Cargo.toml Cargo.lock ./
COPY src src
RUN cargo build --release --locked

FROM ${BASE_IMAGE}
COPY --from=build /workspace/testidp/target/release/testidp /usr/local/bin/testidp
# No root and no file written: its codes are in memory, its config and key are mounted read-only.
USER 65532:65532
EXPOSE 8080
ENTRYPOINT ["testidp"]
# The image is for the throwaway cluster alone, behind a cluster-internal Service: it says so with
# --allow-non-loopback (a passwordless provider, testidp/README.md).
CMD ["--config", "/etc/testidp/config.json", "--key", "/etc/testidp/key.pem", "--listen", "0.0.0.0:8080", "--allow-non-loopback"]
