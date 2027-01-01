# Genera los paquetes de Linux (.deb, .rpm y ejecutable suelto) desde cualquier
# sistema con Docker. Antes hay que haber creado dist/ con `npm run build`.
#   docker build -f packaging/linux.Dockerfile --output release/linux .
FROM ubuntu:22.04 AS build
RUN apt-get update && apt-get install -y --no-install-recommends \
    build-essential ca-certificates curl file libssl-dev libwebkit2gtk-4.1-dev \
    librsvg2-dev libxdo-dev rpm xz-utils
RUN curl -fsSL https://sh.rustup.rs | sh -s -- -y --profile minimal
RUN curl -fsSL https://nodejs.org/dist/v22.12.0/node-v22.12.0-linux-x64.tar.xz | tar -xJ -C /usr/local --strip-components=1
ENV PATH=/root/.cargo/bin:$PATH
WORKDIR /src
COPY package.json package-lock.json ./
RUN npm ci --no-audit --no-fund
COPY Cargo.toml Cargo.lock ./
COPY crates crates
COPY desktop desktop
COPY dist dist
RUN --mount=type=cache,id=nebula-spreadsheet,target=/src/target --mount=type=cache,target=/root/.cargo/registry \
    rm -rf target/release/bundle && npx tauri build --bundles deb,rpm --config '{"build":{"beforeBuildCommand":""}}' && \
    mkdir /out && cp target/release/bundle/*/*.deb target/release/bundle/*/*.rpm target/release/nebula-spreadsheet /out/

FROM scratch
COPY --from=build /out/ /
