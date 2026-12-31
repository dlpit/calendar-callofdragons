#!/usr/bin/env bash
# Chạy Worker local với D1 trống + máy chủ giả Telegram/Discord (cổng 8799). Dùng cho test tích hợp.
set -e
cd "$(dirname "$0")/.."
pkill -f "wrangler dev" 2>/dev/null || true
pkill -f "/tmp/mock.py" 2>/dev/null || true
sleep 1
rm -rf .wrangler/state /tmp/mock.jsonl
(python3 /tmp/mock.py >/dev/null 2>&1 &)
CI=1 WRANGLER_SEND_METRICS=false npx wrangler d1 migrations apply moc-sync --local >/dev/null 2>&1
(CI=1 WRANGLER_SEND_METRICS=false npx wrangler dev --local --test-scheduled --port 8787 > /tmp/wrangler-dev.log 2>&1 &)
for i in $(seq 1 30); do curl -sf http://127.0.0.1:8787/health >/dev/null && exit 0; sleep 1; done
echo "wrangler dev không lên"; exit 1
