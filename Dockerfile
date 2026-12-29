# kabel 2.0 — PWA statique (interface Rust → WebAssembly) servie par nginx non root, racine en lecture seule :
#   docker build -t kabel .   puis   docker run -p 8080:8080 --read-only --tmpfs /tmp kabel
# (HTTPS requis devant pour le Web Bluetooth).
# Étape 1 : compile kabel-core + kabel-app en WebAssembly et prépare build/ (scripts/build-web.sh).
FROM rust:1-bookworm AS build
RUN rustup target add wasm32-unknown-unknown \
 && cargo install --locked wasm-bindgen-cli --version 0.2.130
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY .cargo .cargo
COPY core core
COPY app app
COPY public public
COPY scripts/build-web.sh scripts/build-web.sh
RUN bash scripts/build-web.sh

# Étape 2 : nginx (même nginx.conf qu'en 1.x, CSP avec 'wasm-unsafe-eval' pour WebAssembly).
FROM nginxinc/nginx-unprivileged:1.27-alpine
ARG VERSION=dev
LABEL org.opencontainers.image.title="kabel" \
      org.opencontainers.image.description="Server and network cable labels for Niimbot printers, web app" \
      org.opencontainers.image.version="${VERSION}" \
      org.opencontainers.image.licenses="AGPL-3.0-or-later" \
      org.opencontainers.image.source="https://github.com/komavil/kabel" \
      org.opencontainers.image.vendor="Gregory Roche"
COPY nginx.conf /etc/nginx/nginx.conf
COPY --from=build /src/build /usr/share/nginx/html
EXPOSE 8080
HEALTHCHECK --interval=60s --timeout=3s CMD wget -qO- http://127.0.0.1:8080/health || exit 1
