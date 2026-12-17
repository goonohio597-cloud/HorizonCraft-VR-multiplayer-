FROM rust:1.90-bookworm AS build
WORKDIR /app
COPY crates/horizon-friends/ ./crates/horizon-friends/
COPY crates/horizon-relay/ ./crates/horizon-relay/
COPY services/horizon-presence/ ./services/horizon-presence/
WORKDIR /app/services/horizon-presence
RUN cargo build --release

FROM debian:bookworm-slim
COPY --from=build /app/services/horizon-presence/target/release/horizon-presence /usr/local/bin/horizon-presence
ENV PRESENCE_BIND=0.0.0.0:10000
EXPOSE 10000
CMD ["/usr/local/bin/horizon-presence"]
