# Build: docker build -t framework-axum .
# Run with DATABASE_URL, SECURITY_DATABASE_URL, JWT_SECRET and, on first start, MIGRATE=1.
# PG_VERSION must not be older than the server's, or pg_dump refuses to back it up.
ARG PG_VERSION=17

FROM rust:1.89-bookworm AS build
RUN apt-get update && apt-get install -y --no-install-recommends postgresql
WORKDIR /src
COPY . .
# Queries are checked against a real schema while compiling: a throwaway database holds the migrations.
RUN set -e; PG=$(ls -d /usr/lib/postgresql/*/bin); \
    su postgres -c "$PG/initdb -D /tmp/db -A trust"; \
    su postgres -c "$PG/pg_ctl -D /tmp/db -l /tmp/db.log -w start"; \
    psql -q -h 127.0.0.1 -U postgres -c "create database build"; \
    for f in migrations/main/*.sql migrations/security/*.sql; do \
      psql -q -v ON_ERROR_STOP=1 -h 127.0.0.1 -U postgres -d build -f "$f"; \
    done; \
    DATABASE_URL=postgres://postgres@127.0.0.1/build \
      cargo build --release --locked -p fw-app -p fw-backup -p fw-crud; \
    su postgres -c "$PG/pg_ctl -D /tmp/db -w stop"

# The postgres image brings the matching pg_dump for scheduled backups.
FROM postgres:${PG_VERSION}-bookworm
COPY --from=build /src/target/release/fw-app /src/target/release/fw-backup /src/target/release/fw-crud /usr/local/bin/
RUN useradd --system app && mkdir /data && chown app /data
USER app
WORKDIR /data
ENV BIND=0.0.0.0:8080 FILE_UPLOAD_DIR=/data/uploads BACKUP_DIR=/data/backups
EXPOSE 8080
ENTRYPOINT []
CMD ["fw-app"]
