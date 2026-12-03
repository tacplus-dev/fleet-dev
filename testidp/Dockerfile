# The test IdP's image (#3), built by the cluster job for each run and loaded into its throwaway cluster:
# never pushed to a registry. Build it from this directory: `docker build -t testidp:run testidp`.
#
# It builds in the image build.lock pins (cargo is on its PATH) and runs on the base oauth's release image
# runs on; both by digest, so a rebuild of a commit builds and ships what was scanned. Move them with
# build.lock and with oauth's Dockerfile.
ARG BUILD_IMAGE=ghcr.io/tacplus-dev/tacplus/build:20261202-1ce1c7b@sha256:79099d9a0e9eaff70da9f98a07db40d3126bb5d486d25b68ecc0e48f82a3c00b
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
CMD ["--config", "/etc/testidp/config.json", "--key", "/etc/testidp/key.pem"]
