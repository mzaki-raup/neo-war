# The Neo War server with the browser build of the game client.
#
# Published as git.zacx.net/owner/nw-server by the Forgejo workflow, and run
# by infra/docker-compose.yml. By hand:
#
#   docker build -t git.zacx.net/owner/nw-server:latest .
#   docker push git.zacx.net/owner/nw-server:latest

FROM rust:1-bookworm AS build
WORKDIR /src
RUN rustup target add wasm32-unknown-unknown
# The wasm-bindgen CLI must be the version Cargo.lock names. Only the lock
# file is copied first, so this slow step is rebuilt only when it changes.
COPY Cargo.lock .
RUN cargo install wasm-bindgen-cli --locked --version \
    "$(awk '/^name = "wasm-bindgen"$/ { getline; gsub(/[^0-9.]/, ""); print; exit }' Cargo.lock)"
COPY . .
RUN cargo build --locked --release -p neowar-server
RUN cargo build --locked -p neowar-client --target wasm32-unknown-unknown --profile web-release \
 && wasm-bindgen --target web --no-typescript --out-dir web/pkg \
      target/wasm32-unknown-unknown/web-release/neowar-client.wasm \
 # The server sends this smaller copy to browsers that accept gzip.
 && gzip -9 -k web/pkg/neowar-client_bg.wasm

FROM debian:bookworm-slim
# curl is for the health check in the compose file.
RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates curl \
 && rm -rf /var/lib/apt/lists/* \
 && useradd --system --uid 10001 neowar
WORKDIR /app
COPY --from=build /src/target/release/neowar-server /app/neowar-server
COPY --from=build /src/web /app/web
USER neowar
ENV NEOWAR_LISTEN=0.0.0.0:8080 \
    NEOWAR_WEB_DIR=/app/web
EXPOSE 8080
CMD ["/app/neowar-server"]
