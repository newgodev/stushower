# stushower

Your own local usage stats board for **Claude Code**, **Google Antigravity**, **DeepSeek Harness (`.dsh`)**, **DeepAI Code (`.deepai-code`)**, **Cursor**, **Manus exports**, and **Grok** —
sessions, messages, tokens (`in / cache / out`), estimated API value, a 26-week multi-source heatmap,
live "running now" lanes, multi-machine merge with deduplication and health checks, auto-model detection,
and an optional **pure-Rust native desktop widget**. Built entirely from the transcripts already on your
machine. **Nothing is ever uploaded.**

**[Live Interactive Demo](https://newgodev.github.io/stushower/)**

![stushower demo](docs/demo.jpg)

Works out of the box with pure Python + HTML, accelerates ~7× with the multi-core Rust scanner
(`rust/`), and optionally renders as a standalone ~5 MB native desktop board (`board/`) with zero
WebView2 / Electron overhead and hardware-antialiased 16px transparent rounded corners.

## What's new in v0.4

- **DeepAI Code (`~/.deepai-code`) Native Rust Scanner** — parses both `pi/deepai/sessions/**/*.jsonl` (exact API token usage) and bundled `dsh/storages/session_projcache/sessions/*.json`, automatically deduplicated by session UUID against standalone `~/.dsh`.
- **Cursor IDE Support** — incrementally reads Cursor's `state.vscdb` (`cursorDiskKV` composer & bubble telemetry) read-only, deduplicated by `(composerId, bubbleId)` with zero lock contention.
- **Manus Manual Export Auto-Detection & Zero-Duplication** — automatically detects manually exported `manus-*-getSessionV2*.json` files in `~/Downloads` (or `--manus-dir`), merges progressive snapshot copies (`(1)`, `(2)`, `(3)`...) by `(session_id, event.id)`, and deduplicates across machines via `--merge-cache`.
- **Grok CLI & Export Auto-Sync** — reads exact per-turn token/cost `usage.json` (and `updates.jsonl` fallback) from `~/.grok/sessions/**`, optional exported Grok web conversation JSONs (`--grok-exports`), and optional live `grok usage --json` telemetry.
- **7-Source Dashboard UI & Native Board** — updated filter pills (`All` / `AG` / `DSH` / `DeepAI` / `Claude` / `Cursor` / `Manus` / `Grok`), distinct per-source signature heatmap & chart hues, and expanded multi-machine health checks.

## What's new in v0.3

- **DeepSeek Harness (`.dsh`) Support** — scans `~/.dsh/storages/session_projcache/sessions/*.json` alongside Claude Code and Google Antigravity, with its own `DSH` filter pill and pricing (`DeepSeek Flash`, `DeepSeek V4 Pro`).
- **Auto-Model Detection & Self-Updating Registry (`model_registry.json`)** — whenever a brand-new model appears in any transcript, `stushower-core` automatically registers it, generates a clean display name, routes its source bucket, assigns a distinct golden-angle HSL chart color, infers API pricing, and dynamically reprices existing totals on the fly.
- **Multi-Machine Merge & Coverage Health Check (`--merge-cache`)** — combine caches from a second workstation with per-source file/token coverage counters and a live `SYNC` / `+N NEW` status badge.
- **Pure-Rust Native Desktop Board (`board/`)** — `eframe` / `egui` native app with transparent viewport, 16px 4× MSAA rounded outer corners, crisp 1px glass outline, live clock, hover sync diagnostics, and position memory (0 browser processes).
- **Atomic Per-PID Writes** — prevents Windows file-lock races during concurrent scheduled scans.

## What it shows

- **Source Filter (`All` / `AG` / `DSH` / `DeepAI` / `Claude` / `Cursor` / `Manus` / `Grok`)** — inspect Google Antigravity, DeepSeek Harness, DeepAI Code, Claude Code, Cursor, Manus exports, and Grok together or separately.
- **Overview** — Sessions (with live running count), Messages (with tool calls), Total tokens (`in / cache / out`), Cache saved, API value, Favorite model, a 182-day heatmap, Top Active Sessions, and a rotating one-liner.
- **Models** — stacked daily (or hourly for Today) chart in tokens or money, source split totals, and a per-model breakdown with input / cache-read / output tokens and share.
- **Parallel** — live concurrent sessions running at once, today as dual-color lanes and over time as bars, with your all-time record.
- **Ranges & Deep Links** — `All` / `30d` / `7d` / `Today`, plus URL hashes like `#models&today&dsh`, `#models&today&ag`, or `#overview&cur=USD`.
- **Currency** — click a money tile to flip between USD and your local currency, auto-detected from your time zone with browser language fallback (27 currencies). Rates are an editable snapshot in `template.html`.

## Quick start (zero dependencies)

```bash
git clone https://github.com/newgodev/stushower
cd stushower
python stushower.py
```

That writes `board.html` + `stats-data.js` next to `stushower.py` and opens `board.html`.
(`python counter.py` also works as a backwards-compatible alias.)

Keep it live (the page polls `stats-data.js` every 15s automatically):

```bash
python stushower.py --watch 60
```

Or schedule `python /path/to/stushower.py --no-open` every minute with cron / Task Scheduler.

## Optional: Enable the Rust Multi-Core Scanner (~7× faster)

If you have thousands of transcripts or gigabytes of logs, compile the included Rust core once:

```bash
cd rust
cargo build --release
```

`stushower.py` automatically detects `rust/target/release/stushower-core` (or `.exe`) and switches
to `Rust+Py` mode — scanning across all CPU cores with Rayon, incrementally reading Antigravity
transcripts from the last committed newline byte offset, auto-detecting new models into
`model_registry.json`, and supporting multi-machine merge via `--merge-cache`. Pass `--no-rust`
anytime to force the built-in pure-Python scanner.

## Optional: Pure-Rust Native Desktop Board (Zero WebView2)

Prefer an always-on frameless desktop widget over a browser tab? Compile `board/`:

```bash
cd board
cargo build --release
./target/release/stushower-board --dir ..
```

- Single standalone executable (~5 MB), zero Python / Electron / WebView2 processes.
- Transparent OpenGL viewport with **16px 4× MSAA rounded corners** and 1px hairline border.
- Reads `stats-data.js` live every second, shows a hoverable `SYNC` / `+N NEW` health & auto-model badge in the title bar, and remembers its screen position in `pos.json`.

## Privacy

`stushower.py`, `stushower-core`, and `stushower-board` only read `~/.claude/projects`,
`~/.gemini/antigravity/`, and `~/.dsh/storages/session_projcache/sessions` on your own machine
(opening `conversation_summaries.db` strictly read-only) and write local output files. No network
calls, no telemetry, nothing leaves your computer. The repo ships only code and a demo page
(`index.html` / `docs/demo.jpg`) with synthetic fake numbers — none of your data is in it.

## How it counts

- A **session** is one top-level Claude Code transcript, one top-level Antigravity conversation, or one `.dsh` session file; **messages** counts conversation turns (`USER_INPUT` / `PLANNER_RESPONSE` in Antigravity).
- **Tokens** sum input + output + cache-read (+ cache-write for Claude Code) across every turn with usage telemetry.
- **API value** prices each turn once (de-duplicated by message id for Claude Code) using the public list prices in `stushower.py` / `rust/src/main.rs` (plus automatic family pricing for newly discovered models).
- **Cache saved** is the discount cache reads receive versus full input price.
- Subagent transcripts (`subagents/agent-*.jsonl` and nested Antigravity subagents) are included in tokens and cost without inflating top-level session counts.

## License

MIT — see [LICENSE](LICENSE).
