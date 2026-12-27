#!/bin/sh
# Runs INSIDE the nw-backup container (cron, daily 02:00 UTC). Writes a
# gzipped PostgreSQL dump into the nw_backups volume and prunes anything
# older than BACKUP_RETAIN_DAYS. The whole game is in this one database.
# With pipefail a failed pg_dump ends the script here, before the old dumps are
# pruned; without it only gzip counts, which is content with nothing.
set -euo pipefail

OUT=/backups
TS=$(date +%Y%m%d_%H%M%S)
RETAIN="${BACKUP_RETAIN_DAYS:-7}"
mkdir -p "$OUT"

echo "[backup] pg_dump ${POSTGRES_DB} @ ${POSTGRES_HOST}..."
# Written under another name first, so a dump that failed halfway is never
# taken for a backup.
rm -f "$OUT"/*.part
PGPASSWORD="$POSTGRES_PASSWORD" pg_dump -h "$POSTGRES_HOST" -U "$POSTGRES_USER" -d "$POSTGRES_DB" \
  | gzip > "$OUT/postgres_${TS}.sql.gz.part"
mv "$OUT/postgres_${TS}.sql.gz.part" "$OUT/postgres_${TS}.sql.gz"

echo "[backup] pruning dumps older than ${RETAIN} days..."
find "$OUT" -maxdepth 1 -name 'postgres_*.sql.gz' -mtime +"$RETAIN" -delete 2>/dev/null || true

echo "[backup] done: ${TS}"
ls -lh "$OUT"
