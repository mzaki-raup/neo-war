#!/bin/sh
# Restores a dump written by backup.sh. Runs INSIDE the nw-backup container,
# with nw-server stopped:
#
#   docker compose -p neowar stop nw-server
#   docker compose -p neowar --profile backup run --rm nw-backup \
#     "sh /restore.sh postgres_20270101_020000.sql.gz"
#   docker compose -p neowar start nw-server
#
# It restores only into an empty database, so a mistyped command cannot
# write over a game. To put a backup in place of the game that is there,
# add the word `replace` after the file name: the database is then dropped
# and created again first.
set -euo pipefail

FILE="/backups/${1:?usage: restore.sh <dump file in /backups> [replace]}"
[ -f "$FILE" ] || { echo "[restore] no such dump: $FILE"; ls /backups; exit 1; }
gzip -t "$FILE"
# pg_dump writes this as its last words. Checked before anything is dropped.
gunzip -c "$FILE" | tail -n 20 | grep -q "PostgreSQL database dump complete" \
  || { echo "[restore] not a complete dump: $FILE; nothing was changed."; exit 1; }

export PGPASSWORD="$POSTGRES_PASSWORD"
sql() { psql -h "$POSTGRES_HOST" -U "$POSTGRES_USER" -v ON_ERROR_STOP=1 -q "$@"; }

if [ "${2:-}" = replace ]; then
  echo "[restore] dropping and creating ${POSTGRES_DB}..."
  sql -d postgres -c "DROP DATABASE IF EXISTS \"$POSTGRES_DB\" WITH (FORCE)"
  sql -d postgres -c "CREATE DATABASE \"$POSTGRES_DB\""
fi

TABLES=$(sql -d "$POSTGRES_DB" -At -c "SELECT count(*) FROM pg_tables WHERE schemaname = 'public'")
if [ "$TABLES" != 0 ]; then
  echo "[restore] ${POSTGRES_DB} is not empty (${TABLES} tables); nothing was changed."
  echo "[restore] Add the word 'replace' to drop it and restore over it."
  exit 1
fi

echo "[restore] restoring $FILE into ${POSTGRES_DB}..."
gunzip -c "$FILE" | sql -d "$POSTGRES_DB"
echo "[restore] done. Start nw-server again."
