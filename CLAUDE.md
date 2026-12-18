# enegy-project
> Initialized by project-init — last scan: 2026-12-18 — 1 file

## 1. Overview
- Purpose (user-stated): manage annual electricity consumption from hourly CSV data; seasonal / time-of-day summaries; forecast next 12 months; terminal alerts.
- Technology: Rust (Cargo workspace), chrono, csv, clap, rusqlite (SQLite), thiserror/anyhow. Forecast = additive Holt-Winters implemented in-house.
- Content language: English (code, docs).
- Build/test/run: `cargo build`, `cargo test`, `cargo run -p energy-cli -- <gen-sample|import|forecast>` (see README.md).

## 2. Folder map
| Path | Contents | Role |
|---|---|---|
| `README.md` | usage, CSV format, alert rules | reference |
| `Cargo.toml` | workspace manifest | source |
| `crates/energy-core/` | aggregate, forecast, alert modules (pure logic, tests) | source |
| `crates/energy-cli/` | `energy` binary: sample generator, SQLite store, report | source |
| `data/sample_hourly.csv` | synthetic 3-year hourly data (generated, seed 42) | input (sample) |

Stats: see `.harness/inventory.json` (rescan with "quét lại").

## 4. Working process (harness)
Apply to every non-trivial request in this folder:

1. **Analyze the input** — clarify goal, scope, output format, definition of done. Read relevant `.harness/memory/` files. If a wrong guess means costly rework, ask one question first.
2. **Search for information** — folder first (section 2, grep glossary terms) → reference docs → web/connectors. Cite a source for every fact. Raw results go in `.harness/work/`.
3. **Propose** — for multi-direction decisions give 2–3 options + pros/cons + a recommendation; for clear tasks go straight to a draft.
4. **Check & revise** — meets the request? matches sources? terms match glossary? no conflict with decisions.md? numbers recomputed? output file opened? Fix before delivering.
5. **Optimize the output** — cut excess, follow section 5, name/version it, save to `.harness/output/`.
6. **Remember** — update decisions / glossary / lessons; write a 3–5 line summary in `.harness/memory/sessions/`.

## 5. Output conventions
- Reply / confirmation language: Vietnamese (unless the user asks otherwise)
- File naming: `<type>_<topic>_v<N>.<ext>`
- Git: develop on branch `claude/jolly-dirac-is81t3`; no PR unless asked.

## 6. Memory
- Read at session start: `CLAUDE.md` → `.harness/memory/context.md` → others as needed.
- Write only what the user said/decided or what was verified; no guesses, no secrets. Memory files are in English.
- When a file exceeds ~200 lines, merge and summarize old parts.

## 7. Natural-language commands
| User says | Action |
|---|---|
| "quét lại", "init lại", "cập nhật CLAUDE.md" | Re-run project-init in update mode |
| "tóm tắt dự án" | Answer from sections 1–3 + context.md |
| "tìm <X>" | Harness step 2, return results with paths |
| "đề xuất cho <X>" | Steps 1→3, wait for the user's choice |
| "làm <X>" | Run all 6 steps; for ~3+ steps use the orchestrate skill |
| "tiếp tục", "làm tiếp" | Resume the unfinished orchestrate run |
| "review <file>" | Step 4 on that file |
| "ghi nhớ: <...>" / "quên <...>" | Update / delete in memory |
| "hôm qua làm gì" | Read the latest sessions/ |

## 8. Notes & items to confirm
- Repo/name spelling "enegy" kept as given; user confirmed the topic is energy.
- Real (non-sample) data source and format details are unknown; alert channel is terminal only for now.

## User notes
<!-- Written by the user; project-init never overwrites this section -->
