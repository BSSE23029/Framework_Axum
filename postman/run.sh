#!/bin/sh
# Runs the Postman collection with newman against a server on a fresh pair of databases.
# Needs psql, python3 and newman; PGHOST/PGPORT/PGUSER select the server (defaults below).
# Mail goes to a local catcher and outbound HTTP to a closed port, so no real mail or provider is reached.
set -eu
cd "$(dirname "$0")/.."
export PGHOST="${PGHOST:-127.0.0.1}" PGPORT="${PGPORT:-55432}" PGUSER="${PGUSER:-fw}"
base="postgres://$PGUSER@$PGHOST:$PGPORT"
db="fwtest_newman_$$"
tmp="$(mktemp -d)"
server= sink=
cleanup() {
    status=$?
    set +e
    [ -n "$server" ] && kill "$server" 2>/dev/null && wait "$server" 2>/dev/null
    [ -n "$sink" ] && kill "$sink" 2>/dev/null
    dropdb --if-exists --force "$db" && dropdb --if-exists --force "${db}_sec"
    rm -rf "$tmp"
    exit "$status"
}
trap cleanup EXIT

# Always rebuilt, from the committed query cache: the database in .env may be behind the migrations.
SQLX_OFFLINE=true cargo build -q -p fw-app
createdb "$db"
createdb "${db}_sec"
python3 -I postman/sink.py 18125 18126 "$tmp/mail.log" & sink=$!
env -i PATH="$PATH" HOME="$HOME" \
    DATABASE_URL="$base/$db" SECURITY_DATABASE_URL="$base/${db}_sec" \
    JWT_SECRET=newman-secret-newman-secret-newman MIGRATE=1 BIND=127.0.0.1:18099 RATE_PER_MINUTE=100000 \
    SMTP_HOST=127.0.0.1 SMTP_PORT=18125 SMTP_PLAIN=1 EMAIL_USER=dev.by.raza+sender@gmail.com EMAIL_PASS= \
    FILE_UPLOAD_DIR="$tmp/uploads" FILE_TOKEN_KEY=newman-file-key-newman-file-key-01 \
    HTTP_PROXY=http://127.0.0.1:9 HTTPS_PROXY=http://127.0.0.1:9 NO_PROXY=127.0.0.1,localhost \
    ./target/debug/fw-app > "$tmp/server.log" 2>&1 & server=$!
for _ in $(seq 1 100); do
    curl -sf http://127.0.0.1:18099/health > /dev/null && break
    kill -0 "$server" 2>/dev/null || { cat "$tmp/server.log"; exit 1; }
    sleep 0.2
done
psql -q -v ON_ERROR_STOP=1 -d "$db" -f postman/seed.sql
status=0
newman run postman/collection.json --working-dir postman --env-var base=http://127.0.0.1:18099 \
    --env-var mail=http://127.0.0.1:18126 "$@" || status=$?
echo "mail caught locally: $(wc -l < "$tmp/mail.log" 2>/dev/null || echo 0)"
if grep -q 'Email sent: 250' "$tmp/server.log"; then echo "UNEXPECTED: a real mail server answered"; status=1; fi
[ -n "${SERVER_LOG:-}" ] && cp "$tmp/server.log" "$SERVER_LOG"
exit "$status"
