#!/usr/bin/env bash
# ==============================================================================
# Safe Full-Rust Production Deployment Script for Lovelog (lovelog.my.id)
# - Protects all uploaded images by syncing to /var/www/lovelog-uploads first
# - Compiles single native Rust binary (SSR + API + Uploads)
# - Runs idempotent PostgreSQL index checks
# - Reloads PM2 cleanly and verifies /health
# ==============================================================================
set -euo pipefail

export PATH="$HOME/.cargo/bin:/root/.cargo/bin:/root/.nvm/versions/node/$(ls /root/.nvm/versions/node 2>/dev/null | tail -n 1)/bin:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin:$PATH"

APP_DIR="${APP_DIR:-/var/www/personal-memory-journal}"
UPLOAD_DIR="${UPLOAD_DIR:-/var/www/lovelog-uploads}"
BRANCH="${BRANCH:-main}"

echo "=================================================================="
echo "  Starting Lovelog Full-Rust Deployment ($(date -u +"%Y-%m-%dT%H:%M:%SZ"))"
echo "=================================================================="

cd "$APP_DIR"

# 0. Safety guard: non-destructively preserve any untracked uploads before git reset
mkdir -p "$UPLOAD_DIR"
if [ -d "${APP_DIR}/public/uploads" ]; then
  echo "[0/5] Preserving existing uploads into ${UPLOAD_DIR} (non-destructive)..."
  cp -an "${APP_DIR}/public/uploads/." "${UPLOAD_DIR}/" || true
fi

# 1. Fetch & reset cleanly to latest commit on origin/$BRANCH
echo "[1/5] Fetching latest code from origin/${BRANCH}..."
git fetch origin "$BRANCH"
git reset --hard "origin/${BRANCH}"

# 2. Load env & verify DB indexes (never drops or alters existing data)
echo "[2/5] Verifying PostgreSQL indexes..."
if [ -f ".env.local" ]; then
  set -a && source .env.local && set +a
elif [ -f ".env" ]; then
  set -a && source .env && set +a
fi

if [ -n "${DATABASE_URL:-}" ] && command -v psql >/dev/null 2>&1; then
  CLEAN_DB_URL="${DATABASE_URL%%\?*}"
  psql "$CLEAN_DB_URL" -f ops/database/db-optimization.sql >/dev/null 2>&1 || true
fi

# 3. Build optimized Rust binary
echo "[3/5] Building Rust release binary..."
cargo build --release --locked 2>/dev/null || cargo build --release

# 4. Reload PM2 with single Rust process (replaces Node web + API)
echo "[4/5] Reloading PM2 process (lovelog-rust)..."
export UPLOAD_DIR
pm2 stop lovelog-web lovelog-api memory-api 2>/dev/null || true
pm2 startOrReload ops/pm2/ecosystem.rust.config.cjs --update-env
pm2 save

# 5. Verify health endpoint
echo "[5/5] Verifying health check..."
sleep 2
curl -fsS http://127.0.0.1:3000/health && echo ""
echo "=================================================================="
echo "  Full-Rust Deployment Completed Successfully!"
echo "=================================================================="
