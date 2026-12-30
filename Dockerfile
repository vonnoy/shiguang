# syntax=docker/dockerfile:1
#
# 拾光（shiguang）多阶段构建：
#   1) web：Node 构建 React 前端产物 web/dist
#   2) builder：Rust release 构建，rust-embed 在编译期把 web/dist 嵌入二进制
#   3) runtime：Debian slim + system ffmpeg，非 root 运行
#
# 构建：docker compose build   或   docker build -t shiguang .
# 运行：docker compose up -d    （先准备 .env、./photos、./data，详见 DEPLOYMENT.md）

ARG NODE_IMAGE=node:24-alpine
ARG RUST_IMAGE=rust:1.100.1-bookworm
ARG RUNTIME_IMAGE=debian:bookworm-slim

# ---------- 1. 前端 ----------
FROM ${NODE_IMAGE} AS web
WORKDIR /src/web
ARG NPM_REGISTRY=https://registry.npmmirror.com
COPY web/package.json web/package-lock.json ./
RUN npm ci --registry="${NPM_REGISTRY}" --no-audit --no-fund
COPY web/ ./
RUN npm run build

# ---------- 2. 后端 ----------
FROM ${RUST_IMAGE} AS builder
WORKDIR /src
# 依赖镜像（项目约定：USTC crates 镜像）；如无需镜像可覆盖为空
ARG CARGO_MIRROR=https://mirrors.ustc.edu.cn/crates.io-index/
RUN if [ -n "${CARGO_MIRROR}" ]; then \
      printf '[source.crates-io]\nreplace-with = "mirror"\n[source.mirror]\nregistry = "sparse+%s"\n' "${CARGO_MIRROR}" \
        > /usr/local/cargo/config.toml; \
    fi
COPY Cargo.toml Cargo.lock build.rs ./
COPY crates ./crates
COPY src ./src
COPY migrations ./migrations
COPY --from=web /src/web/dist ./web/dist
RUN cargo build --release --bin shiguang

# ---------- 3. 运行时 ----------
FROM ${RUNTIME_IMAGE} AS runtime
ARG DEBIAN_MIRROR=http://mirrors.ustc.edu.cn
RUN if [ -n "${DEBIAN_MIRROR}" ]; then \
      sed -i "s|http://deb.debian.org|${DEBIAN_MIRROR}|g" /etc/apt/sources.list.d/debian.sources 2>/dev/null || true; \
    fi
RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates curl ffmpeg tini \
 && rm -rf /var/lib/apt/lists/*

RUN groupadd -g 10001 shiguang \
 && useradd -m -u 10001 -g shiguang -s /usr/sbin/nologin shiguang \
 && mkdir -p /app /media /data \
 && chown -R shiguang:shiguang /app /media /data

COPY --from=builder --chown=shiguang:shiguang /src/target/release/shiguang /app/shiguang

WORKDIR /app
ENV SHIGUANG_DEPLOY_MODE=public \
    SHIGUANG_BIND=0.0.0.0 \
    SHIGUANG_MEDIA_DIR=/media \
    SHIGUANG_DATA_DIR=/data \
    SHIGUANG_PORT=8787 \
    SHIGUANG_HTTPS_PORT=0 \
    RUST_LOG=shiguang=info,tower_http=warn

USER shiguang
EXPOSE 8787

HEALTHCHECK --interval=30s --timeout=5s --start-period=20s --retries=3 \
  CMD curl -fsS http://127.0.0.1:8787/api/health >/dev/null || exit 1

ENTRYPOINT ["/usr/bin/tini", "--", "/app/shiguang"]
