FROM rust:1.94.1-bookworm AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY src ./src
COPY migrations ./migrations
COPY static ./static
COPY templates ./templates
RUN cargo build --release --locked

FROM debian:bookworm-slim
RUN groupadd --gid 10001 scrapyard && useradd --uid 10001 --gid 10001 --no-create-home scrapyard && mkdir /data && chown 10001:10001 /data
COPY --from=build /src/target/release/scrapyard /usr/local/bin/scrapyard
COPY config /etc/scrapyard
ENV SCRAPYARD_CONFIG=/etc/scrapyard/scrapyard.toml SCRAPYARD_DB=/data/accounts.sqlite3
USER 10001:10001
WORKDIR /data
EXPOSE 8741
ENTRYPOINT ["scrapyard"]
CMD ["serve", "--bind", "0.0.0.0:8741"]
