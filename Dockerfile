# syntax=docker/dockerfile:1
# One development image for the whole project: Node for the UI, Rust for the
# Tauri app, the Linux libraries Tauri links against, and MinGW so Windows code
# can be type-checked (and cross-compiled) from Linux.
ARG RUST_IMAGE=rust:1-bookworm
ARG NODE_IMAGE=node:24-bookworm-slim

FROM ${NODE_IMAGE} AS node

FROM ${RUST_IMAGE}
RUN apt-get update \
  && apt-get install -y --no-install-recommends \
    libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libxdo-dev \
    libudev-dev libssl-dev file mingw-w64 \
  && rm -rf /var/lib/apt/lists/*
COPY --from=node /usr/local/bin/node /usr/local/bin/node
COPY --from=node /usr/local/lib/node_modules /usr/local/lib/node_modules
RUN ln -s ../lib/node_modules/npm/bin/npm-cli.js /usr/local/bin/npm \
  && ln -s ../lib/node_modules/npm/bin/npx-cli.js /usr/local/bin/npx \
  && rustup component add clippy rustfmt \
  && rustup target add x86_64-pc-windows-gnu

COPY docker/dev-entrypoint.sh /usr/local/bin/dev-entrypoint
RUN sed -i 's/\r$//' /usr/local/bin/dev-entrypoint && chmod +x /usr/local/bin/dev-entrypoint
WORKDIR /app
ENTRYPOINT ["dev-entrypoint"]
CMD ["npm", "run", "verify"]
