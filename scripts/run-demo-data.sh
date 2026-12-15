#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DEMO_DIR="/tmp/time-demo"
DEMO_PORT="5601"
SEED_ONLY=0

while [[ $# -gt 0 ]]; do
    case "$1" in
        --dir)
            DEMO_DIR="${2:?--dir requires a path}"
            shift 2
            ;;
        --port)
            DEMO_PORT="${2:?--port requires a port number}"
            shift 2
            ;;
        --seed-only)
            SEED_ONLY=1
            shift
            ;;
        -h|--help)
            echo "Usage: scripts/run-demo-data.sh [--dir /tmp/time-demo] [--port 5601] [--seed-only]"
            exit 0
            ;;
        *)
            echo "Unknown argument: $1" >&2
            exit 1
            ;;
    esac
done

TIME_BIN=""
for candidate in \
    "$ROOT_DIR/target/release/time" \
    "$ROOT_DIR/dist/Time.app/Contents/MacOS/time" \
    "$ROOT_DIR/target/debug/time"; do
    if [[ -x "$candidate" ]]; then
        TIME_BIN="$candidate"
        break
    fi
done

if [[ -z "$TIME_BIN" ]]; then
    echo "==> Building release `time` binary..."
    cargo build --release --manifest-path "$ROOT_DIR/Cargo.toml"
    TIME_BIN="$ROOT_DIR/target/release/time"
fi

echo "==> Initializing isolated demo data dir at $DEMO_DIR..."
rm -rf "$DEMO_DIR"
mkdir -p "$DEMO_DIR"
chmod 700 "$DEMO_DIR"

"$TIME_BIN" --data-dir "$DEMO_DIR" doctor >/dev/null

python3 - "$DEMO_DIR/config.toml" "$DEMO_DIR/time.db" "$DEMO_PORT" <<'PY'
import re
import sqlite3
import sys
import time

config_path, db_path, port = sys.argv[1], sys.argv[2], sys.argv[3]

with open(config_path, "r", encoding="utf-8") as f:
    cfg = f.read()
cfg = re.sub(r"^port\s*=\s*\d+", f"port = {port}", cfg, flags=re.MULTILINE)
with open(config_path, "w", encoding="utf-8") as f:
    f.write(cfg)

now = int(time.time())
conn = sqlite3.connect(db_path)
cur = conn.cursor()

# Build realistic spans across today (last ~7 hours) and the past 5 days.
# Negative offsets are seconds before `now`.
today_blocks = [
    # (start_offset, end_offset, bundle_id, app_name, window_title, is_afk)
    (25200, 22500, "dev.zed.Zed", "Zed", "time — src/analytics/mod.rs", 0),
    (22500, 21300, "com.googlecode.iterm2", "iTerm2", "cargo test --release", 0),
    (21300, 20700, None, "Idle", None, 1),
    (20700, 18300, "com.figma.Desktop", "Figma", "Time Control Plane — Design System", 0),
    (18300, 17100, "com.apple.Safari", "Safari", "docs.rs/axum — Router & Middleware", 0),
    (17100, 15900, "com.tinyspeck.slackmacgap", "Slack", "#product-engineering — Release 1", 0),
    (15900, 15000, "com.linear", "Linear", "TIME-142 · Dynamic Productivity Pulse", 0),
    (15000, 14400, None, "Idle", None, 1),
    (14400, 11400, "dev.zed.Zed", "Zed", "time — apps/macos/Sources/TimeCore/ReportEngine.swift", 0),
    (11400, 10200, "com.apple.Terminal", "Terminal", "swift test --package-path apps/macos", 0),
    (10200, 9000, "com.figma.Desktop", "Figma", "Time — Invoice PDF Layout", 0),
    (9000, 8100, "com.apple.Safari", "Safari", "GitHub — JoseLArantes/time", 0),
    (8100, 7200, "us.zoom.xos", "zoom.us", "Design & Architecture Sync", 0),
    (7200, 5400, "dev.zed.Zed", "Zed", "time — docs/index.html", 0),
    (5400, 4500, "com.apple.Safari", "Safari", "YouTube — Lo-fi Focus Mix", 0),
    (4500, 3900, "com.tinyspeck.slackmacgap", "Slack", "DM — Client Feedback", 0),
    (3900, 1800, "dev.zed.Zed", "Zed", "time — apps/macos/Sources/TimeApp/FlowCanvasView.swift", 0),
    (1800, 960, "com.apple.Terminal", "Terminal", "./scripts/build-macos-app.sh", 0),
    (960, 420, "com.apple.Safari", "Safari", "Time — Local Activity & Billing", 0),
    (420, 15, "dev.zed.Zed", "Zed", "time — OverviewView.swift", 0),
]

day = 86400
multi_day_blocks = [
    (1 * day + 24000, 1 * day + 19800, "dev.zed.Zed", "Zed", "time — src/storage/mod.rs", 0),
    (1 * day + 19800, 1 * day + 16800, "com.figma.Desktop", "Figma", "Time — Menu Bar Popover", 0),
    (1 * day + 16800, 1 * day + 14400, "com.apple.Safari", "Safari", "Apple Developer — AXUIElement", 0),
    (1 * day + 14400, 1 * day + 12600, "com.tinyspeck.slackmacgap", "Slack", "#design-review", 0),
    (2 * day + 22000, 2 * day + 17000, "com.microsoft.VSCode", "Visual Studio Code", "time — Cargo.toml", 0),
    (2 * day + 17000, 2 * day + 14000, "com.apple.Terminal", "Terminal", "cargo clippy --all-targets", 0),
    (2 * day + 14000, 2 * day + 11500, "md.obsidian", "Obsidian", "Release Notes & Roadmap", 0),
    (3 * day + 20000, 3 * day + 15000, "dev.zed.Zed", "Zed", "time — src/pipeline/mod.rs", 0),
    (3 * day + 15000, 3 * day + 12200, "com.linear", "Linear", "TIME-128 · Reports & Invoices", 0),
    (4 * day + 21000, 4 * day + 16000, "com.figma.Desktop", "Figma", "Time — App Icon Vectors", 0),
    (4 * day + 16000, 4 * day + 13500, "com.apple.Safari", "Safari", "Stripe Billing & Invoice PDF Specs", 0),
]

for start_off, end_off, bundle_id, app_name, title, is_afk in today_blocks + multi_day_blocks:
    cur.execute(
        """
        INSERT INTO activity_spans (start_ts, end_ts, bundle_id, app_name, window_title, domain, is_afk)
        VALUES (?, ?, ?, ?, ?, NULL, ?)
        """,
        (now - start_off, now - end_off, bundle_id, app_name, title, is_afk),
    )

# Resolve category IDs by name for manual entries
cat_map = {
    row[0]: row[1]
    for row in cur.execute("SELECT name, id FROM categories").fetchall()
}

def cat_id(*names):
    for n in names:
        if n in cat_map:
            return cat_map[n]
    return None

dev_cat = cat_id("Software Development", "Development")
design_cat = cat_id("Design & Graphics", "Design")
writing_cat = cat_id("Writing & Documentation", "Writing", "Productivity & Notes")
comm_cat = cat_id("Communication", "Meetings")

manual_rows = [
    # Running timer (~24m ago)
    ("Landing page & dynamic Pulse polish", dev_cat, now - 1458, None),
    # Completed entries today
    ("Client architecture & API review", dev_cat, now - 18000, now - 12780),
    ("Control Plane UI & Figma tokens", design_cat, now - 11400, now - 7020),
    ("Sprint planning & scope sync", comm_cat, now - 6600, now - 4080),
    # Past days
    ("ReportExporter HTML/PDF invoice engine", dev_cat, now - 1 * day - 16000, now - 1 * day - 8800),
    ("App icon & menu bar glyph vector pass", design_cat, now - 1 * day - 7200, now - 1 * day - 3600),
    ("Release 1 documentation & README", writing_cat, now - 2 * day - 14400, now - 2 * day - 9000),
    ("SQLite WAL schema & rule caching", dev_cat, now - 3 * day - 18000, now - 3 * day - 10800),
]

for desc, cid, start_ts, end_ts in manual_rows:
    cur.execute(
        """
        INSERT INTO manual_entries (description, category_id, start_ts, end_ts)
        VALUES (?, ?, ?, ?)
        """,
        (desc, cid, start_ts, end_ts),
    )

conn.commit()
conn.close()
PY

TOKEN="$(tr -d '\r\n' < "$DEMO_DIR/api_token")"
echo ""
echo "Demo database ready at: $DEMO_DIR/time.db"
echo "In Time.app -> Settings, connect to:"
echo "  API URL:   http://127.0.0.1:$DEMO_PORT"
echo "  API Token: $TOKEN"
echo ""

if [[ "$SEED_ONLY" -eq 1 ]]; then
    echo "Seed-only mode complete. Run without --seed-only to start the demo daemon."
    exit 0
fi

echo "Starting isolated demo daemon on http://127.0.0.1:$DEMO_PORT (Ctrl+C to stop)..."
exec "$TIME_BIN" --data-dir "$DEMO_DIR" daemon
