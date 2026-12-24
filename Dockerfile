FROM oven/bun:1-alpine AS web
WORKDIR /src/web
COPY web/package.json web/bun.lock ./
RUN bun install --frozen-lockfile
COPY LICENSE ../
COPY web ./
RUN bun run build

FROM rust:1-alpine AS build
RUN apk add --no-cache musl-dev
WORKDIR /src
COPY . .
COPY --from=web /src/web/build web/build
RUN cargo build --release --locked -p kms-server --features web

FROM alpine:3
# Rust links libgcc dynamically or statically depending on how it was packaged.
RUN apk add --no-cache libgcc \
    && adduser -D -H kms \
    && install -d -o kms -g kms /data
COPY --from=build /src/target/release/kms-server /usr/local/bin/
RUN kms-server --version
USER kms
WORKDIR /data
VOLUME /data
EXPOSE 1688 8080
HEALTHCHECK CMD nc -z 127.0.0.1 "${KMS_PORT:-1688}"
ENTRYPOINT ["kms-server"]
