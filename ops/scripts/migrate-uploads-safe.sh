#!/usr/bin/env bash
# ==============================================================================
# Safe One-Time Backup & Upload Migration Script for Lovelog VPS
# - Never deletes any original files (uses cp -an)
# - Creates full backup of public/uploads and PostgreSQL before migrating
# - Copies all uploads outside Git into /var/www/lovelog-uploads
# ==============================================================================
set -euo pipefail

APP_DIR="${APP_DIR:-/var/www/personal-memory-journal}"
SRC_UPLOADS="${APP_DIR}/public/uploads"
DEST_UPLOADS="${UPLOAD_DIR:-/var/www/lovelog-uploads}"
BACKUP_DIR="${BACKUP_DIR:-/var/backups/lovelog}"
TIMESTAMP="$(date -u +"%Y%m%dT%H%M%SZ")"

echo "=================================================================="
echo "  Lovelog Safe Upload & Database Backup ($TIMESTAMP)"
echo "=================================================================="

mkdir -p "$BACKUP_DIR" "$DEST_UPLOADS"

# 1. Backup existing uploads directory
if [ -d "$SRC_UPLOADS" ]; then
  UPLOADS_ARCHIVE="${BACKUP_DIR}/uploads-${TIMESTAMP}.tar.gz"
  echo "[1/3] Archiving ${SRC_UPLOADS} -> ${UPLOADS_ARCHIVE}..."
  tar -czf "$UPLOADS_ARCHIVE" -C "${APP_DIR}/public" uploads
  echo "      Backup created: $(du -h "$UPLOADS_ARCHIVE" | awk '{print $1}')"
else
  echo "[1/3] WARNING: ${SRC_UPLOADS} not found, skipping upload archive."
fi

# 2. Backup PostgreSQL database
if [ -f "${APP_DIR}/.env.local" ]; then
  set -a && source "${APP_DIR}/.env.local" && set +a
elif [ -f "${APP_DIR}/.env" ]; then
  set -a && source "${APP_DIR}/.env" && set +a
fi

if [ -n "${DATABASE_URL:-}" ] && command -v pg_dump >/dev/null 2>&1; then
  DB_BACKUP="${BACKUP_DIR}/postgres-${TIMESTAMP}.sql.gz"
  CLEAN_DB_URL="${DATABASE_URL%%\?*}"
  echo "[2/3] Dumping PostgreSQL database -> ${DB_BACKUP}..."
  pg_dump "$CLEAN_DB_URL" | gzip > "$DB_BACKUP"
  echo "      DB backup created: $(du -h "$DB_BACKUP" | awk '{print $1}')"
else
  echo "[2/3] Skipping pg_dump (DATABASE_URL or pg_dump unavailable)."
fi

# 3. Non-destructive copy to external UPLOAD_DIR (never overwrites existing files)
if [ -d "$SRC_UPLOADS" ]; then
  echo "[3/3] Copying uploads safely (cp -an) to ${DEST_UPLOADS}..."
  cp -an "${SRC_UPLOADS}/." "${DEST_UPLOADS}/"
  SRC_COUNT=$(find "$SRC_UPLOADS" -maxdepth 1 -type f | wc -l)
  DEST_COUNT=$(find "$DEST_UPLOADS" -maxdepth 1 -type f | wc -l)
  echo "      Source files: ${SRC_COUNT} | External UPLOAD_DIR files: ${DEST_COUNT}"
fi

echo "=================================================================="
echo "  Safe backup & upload migration complete!"
echo "  Add to .env.local: UPLOAD_DIR=${DEST_UPLOADS}"
echo "=================================================================="
