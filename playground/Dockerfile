# syntax=docker/dockerfile:1
# Build from repo root: docker build -f playground/Dockerfile .
#
# Targets (default image = last stage = dev):
#   dev     — Vite dev server. Used by repo-root docker-compose with source mounts.
#   static  — nginx serves dist; proxy /diff → service "server" on the compose network.

FROM oven/bun:1 AS builder
WORKDIR /app
COPY client/ ./client/
WORKDIR /app/client
RUN --mount=type=cache,target=/root/.bun/install/cache \
    bun install

WORKDIR /app/playground
COPY playground/package.json playground/bun.lock* ./
RUN --mount=type=cache,target=/root/.bun/install/cache \
    bun install

COPY playground/ .

ARG VITE_TURBO_SERVER=
ENV VITE_TURBO_SERVER=$VITE_TURBO_SERVER
RUN bun run build

FROM nginx:alpine AS static
COPY playground/nginx.compose.conf /etc/nginx/conf.d/default.conf
COPY --from=builder /app/playground/dist /usr/share/nginx/html
EXPOSE 80

FROM oven/bun:1 AS dev
WORKDIR /app/client
COPY client/package.json ./
RUN bun install
WORKDIR /app/playground
COPY playground/package.json playground/bun.lock* ./
RUN bun install
EXPOSE 5173
CMD ["bunx", "--bun", "vite", "--host"]
