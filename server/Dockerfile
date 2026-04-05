FROM rust:latest
RUN cargo install cargo-watch
WORKDIR /app
EXPOSE 3000
CMD ["cargo", "watch", "-x", "run --release"]

