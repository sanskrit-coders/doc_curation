---
name: remote-execution
description: "Runs heavy, batch or GPU work off-machine on Kaggle (default unattended), Google Colab, or Drive-backed staging, with quota checks before launch and bidirectional Kaggle↔Colab fallback when either platform's GPU quota is exhausted. Use whenever a job goes to Kaggle/Colab, a remote batch or tunnel is staged or monitored, a kernel/session needs cleanup, or any quota (Kaggle/Colab/LLM provider) is asked. Domain commands and model choice stay in the consuming skill (text-extraction-ocr, proofreader-hyphenator, …)."
---

Run heavy work remotely. This skill is the canonical home for platform choice, quota checks, packaging and cleanup.

- The consuming skill owns the domain workflow: which model/tool, its stage/push/export commands, and its output format.
- Local-compute prohibitions (`AGENTS.md`, "Compute") are not repeated here.

## Platform choice

- **Kaggle batch (default for unattended work):** `kaggle kernels push` runs unattended; `1×T4` or `2×T4` per kernel metadata.
- **Kaggle interactive session:** only to bypass a stuck batch queue (below); still unattended — driven locally via `doc-curation remote-jobs` (`doc_curation::remote_jobs`).
- **Bidirectional fallback (Kaggle ↔ Colab):**
  - **Kaggle → Colab:** If Kaggle GPU quota is exhausted (`0.00h` remaining or estimated runtime exceeds `remaining` before `refreshAt`), continue on **Colab** (single free `T4`, dies after ~90 min idle / ~12 h; stage with Drive persistence so dropped sessions resume cleanly).
  - **Colab → Kaggle:** If Colab throttles/refuses GPU allocation (`nvidia-smi` fails), exhausts its session/daily GPU allowance, or requires `2×T4`, switch back to **Kaggle** (checking Kaggle quota first).
  - Also use **Colab** directly for a live interactive tunnel or when explicitly requested.
- **Model sizing on `1×T4` Colab fallback:** Colab's single free T4 is no substitute for `2×T4`-only workloads; either downshift to a `1×T4` variant (`Chitrapathak-2`, `surya-ocr-2`, `sansar-ocr-2b`, `Qwen3-VL-8B`) when falling back to Colab, or defer `2×T4`-only batches until Kaggle `refreshAt`.

## Quota check

Run before staging or pushing anything, before launching a quota-heavy LLM wave, and whenever quota is asked; report the result (see "Reporting"). LLM-provider quotas: see "LLM providers" below.

### Kaggle

- Check: `~/.local/bin/kaggle quota`
  - Prints weekly accelerator quota per resource (GPU and TPU are separate pools): used, remaining, total, `refreshAt`.
  - `--format json` (or `csv`) for machine-readable output.
- Estimate first: items × measured per-item rate from the consuming skill (e.g. s/page) plus model-load/staging overhead; compare against `remaining`.
- If the estimate exceeds `remaining`: split into shorter runs, fall back to **Colab** (per "Platform choice" and "Colab runs"), or defer until after `refreshAt`. Do not push and hope.
- Interactive sessions burn quota while alive, including keepalive polling: keep runs short and always cancel (see "If the batch queue sticks").

### Colab

- No quota CLI and no pre-flight dashboard number: the session itself is the check.
- Confirm the GPU runtime *before* loading weights: `!nvidia-smi`, `torch.cuda.is_available()`.
  - The default runtime is CPU; loading weights onto it wastes the session.
- Free tier throttles/refuses GPU allocation at busy times or after sustained GPU use.
  - If `nvidia-smi` fails or GPU quota is exhausted, switch back to **Kaggle** (per "Platform choice") or retry later — do not retry the job loop.

### Other remote quotas

- Google Drive OCR: quota profile in `text-extraction-ocr` (Option 1).
- Hugging Face model downloads on a remote box: org in `llm-config` skill ("Published Hugging Face models"); token location in the `keys` skill.

## LLM providers

### Quota checkers

Use the `/quota` command (or run these directly) for the requested provider/model; never display secrets (refresh/access tokens).

- **Antigravity / Google (`opencode-antigravity-auth`)**
  - Source (Rust, canonical): `src/llm/antigravity_quota.rs` (`doc_curation::llm::antigravity_quota`); CLI binary `src/bin/antigravity_quota.rs` → `target/release/antigravity-quota`.
  - Command: `~/gitland/sanskrit-coders/doc_curation/target/release/antigravity-quota` (build: `nice -n 19 ionice -c3 cargo build --release --manifest-path ~/gitland/sanskrit-coders/doc_curation/Cargo.toml --bin antigravity-quota`).
  - Reports per-account quota groups and, via `retrieveUserQuotaSummary`, the separate **5-hour** and **weekly** windows (remaining/used %, reset time) with soft-threshold warnings.
  - Flags: `--account <substr>`, `--json`, `--help`.
- **Muse (`/opt/ai/muse/muse`)** — Command: `nice -n 19 timeout 60 /opt/ai/muse/muse usage` (shows subscription allowance/quota as reported by Muse).
- **Other providers/models:** no local quota checker is wired here yet; check the provider's own CLI/dashboard and add the checker to this subsection when one exists.

### Free-model notifier automation

A daily pair of OpenCode **shell** automations watches for newly announced OpenCode free models.

- Notifier: `aut_2c011af91001hQPGjUQ0gS60vc`, cron `0 8 * * *` (recreated 2026-12-29 after earlier `aut_2773e81ba0017c2p6pWcbZJSNp` disappeared after 2026-12-18).
- Watchdog: `aut_2773e81bd0017M4OOseKi16gJM`, cron `10 8 * * *`.
- Both run in `Asia/Kolkata` and execute the deterministic script `~/.local/state/opencode/free_model_notifier.py` (no LLM involved).
- Why a script: earlier LLM prompt versions failed silently (both 2026-12-14 subagent runs died instantly with `AI.Error.QuotaExceeded: Free usage limit reached`, no edits, no email), so **failures must never be silent** (see Email).

#### Catalog scope

- Zero-cost models from providers `opencode` and `opencode-go` only; OpenRouter/Kilo/etc. free models are out of scope.
- The script intersects two lists:
  - account-available ids from the `opencode models` CLI (alone, it carries no cost);
  - zero-cost entries in `https://models.dev/api.json` (alone, it would resurrect dozens of superseded free models).
- Names need not contain "free" (e.g. `big-pickle`, `beam-contributor` count).
- A listed id missing from models.dev is a loud catalog failure, not a silent skip.

#### Target file

`~/gitland/vishvAsa/notes/content/math/probability/statistics/label_prediction/neural-network/large-language-model/Models.md`

- Insert one grouped bullet per new base model (all its zero-cost provider ids), or minimally add a missing exact id to a same-base row, preserving existing notes.
- Never invent parameters/context/benchmarks.
- Never delete rows or commit (edits are left uncommitted for review).

#### Seen-state

- File: `~/.local/state/opencode/free-model-notifier-seen.json` (ids already notified/seeded).
- A model is "newly announced" iff its id is absent from this file — the email fires on new ids **even if a Models.md row already exists**.
- Row id-sync edits happen regardless of email.
- New ids are recorded only after a successful email (atomic tmp+rename); a failed email retries next day.
- Deleting the seen file resets detection (the next run treats the whole catalog as new).
- Setup history (relevant only if the seen-state looks wrong):
  - Seeded 2026-12-13 with only the then-current ids already documented in Models.md.
  - Undocumented ids at setup (`subq-savant-1.4-free` in both providers, `flint-v1.1-free`, `iceman-free`, `big-pickle`) were missed by the two quota-failed 2026-12-14 runs.
  - They were completed manually on 2026-12-15: rows inserted/updated, unread email `1a2773c15c766b94` sent and verified `UNREAD`, seen-state advanced to all 15 then-current ids.

#### Email

- Sent only on newly announced ids, to self only (Gmail profile address via `curation_utils.google.gmail`; standing approval — no per-run dry-run).
- Content: per-model ids/release/status/variants, the exact final bullet, and the row action taken.
- Unread handling:
  - Requests `labelIds: ["UNREAD"]` on `messages.send` and verifies via `messages.get`.
  - On rejection, falls back to the plain gmail CLI send (self-sent Gmail normally lands unread in the inbox).
  - Current OAuth scopes are read+send only, so never rely on `messages.modify`.
- Attribution names the deterministic script via `prepend_agent_attribution`.

#### Anti-silent-failure

- The script writes a heartbeat (`~/.local/state/opencode/free-model-notifier-last-run.json`) at start and end.
- On any exception it records `status: failed` + traceback there, sends a failure-alert email to self (also unread-labelled), and exits nonzero (visible as automation `lastOutcome: failed`).
- The 08:10 watchdog (`--watchdog`) independently alerts by email and exits nonzero if today's heartbeat is missing, stale, or not `ok` — covering hangs/kills that prevent the main run from alerting itself.
- Success-with-no-new-models days stay email-silent by design, but are recorded in the heartbeat and automation output.

#### Operate/inspect

- `tools.automation.list` shows status/next run/lastOutput for both ids above (`pause`/`resume`/`delete` by id).
- Heartbeat and seen files live under `~/.local/state/opencode/`; run `git diff` on Models.md after a change.
- Manual checks with `python ~/.local/state/opencode/free_model_notifier.py`:
  - `--dry-run` — plan only.
  - `--watchdog` — heartbeat check.
  - `--self-test-alert` — real test alert email.
- Changing schedule/scope/email rules means recreating the shell automations and updating this section to match.

## Kaggle batch runs

### Stage and push

1. Stage the dataset and kernel in the project (see "Shared job rules").
2. After `kaggle datasets create` / `version`, wait until `~/.local/bin/kaggle datasets status <owner/slug>` reports `ready` *before* `kaggle kernels push`.
   - Pushing while the dataset is still processing can wedge the kernel in `QUEUED` while holding one of the 2 concurrent batch GPU slots.
3. Push and run: `~/.local/bin/kaggle kernels push -p <kernel-dir>`
4. Poll `~/.local/bin/kaggle kernels status <owner/slug>`; on completion pull outputs with `~/.local/bin/kaggle kernels output <owner/slug> -p <out-dir>`.

- Kaggle publishes no logs or outputs until a kernel finishes, so `RUNNING` says nothing about progress.
- Prefer several short, targeted runs over one long one; print per-chunk progress lines in the script (visible in the final logs).
- Domain tools usually wrap steps 1–4 in their own `stage` / `push-kernel` / `export` CLI (often waiting for dataset readiness themselves); those commands stay in the consuming skill. This section is the manual-CLI path.

### If the batch queue sticks

- **Bypassing a stuck Kaggle batch queue (unattended):** if `kaggle kernels push` stays `QUEUED` despite available GPU quota (`kagglesdk` batch-scheduler incident), run the script unattended via Kaggle's interactive session API (`create_kernel_session` + Jupyter REST/WebSocket) using `doc-curation remote-jobs` (`doc_curation::remote_jobs`):

```bash
doc-curation remote-jobs kaggle-run \
  --slug vishvasvasuki/<kernel-slug> --script path/to/run \
  --out-dir /tmp/opencode/out --output-files results.jsonl
```

- It uploads the script, launches it detached, polls PID liveness (acting as keepalive) while snapshotting `run.log` + `--output-files` every 60 s, and always cancels the GPU session in `finally`.
- Flags (see `--help`): `--machine-shape NvidiaTeslaT4|NvidiaTeslaP100|Tpu1VmV38`, `--poll-interval`, `--max-wait`.
- Manual cleanup: `doc-curation remote-jobs kaggle-cancel --session-id <id>`
- Always cancel queued sessions before `kaggle kernels delete`, so Kaggle doesn't retain phantom sessions.

## Colab runs

- Use Colab when Kaggle GPU quota is exhausted (per "Platform choice"), for a live interactive tunnel, or when explicitly requested.
- Launch steps: open the staged notebook, **Runtime → Change runtime type → T4 GPU**, make the batch zip available (Drive copy, or upload into the **Files** pane), then **Run all** — or drive it unattended via the pure-Rust `chrome-agent` CDP runner (`doc_curation::colab_cdp`):
  ```bash
  doc-curation remote-jobs colab-run --notebook <drive-id-or-url> --per-cell-timeout-s 1800
  ```
  (`colab-run` ensures `chrome-agent` is running, runs code cells sequentially, auto-approves `"Run anyway"` / `"Connect to Google Drive"` / Google OAuth popups, disconnects the runtime, and closes the tab).
- Shared plumbing lives in `doc_curation::remote_jobs`: `prepare_colab_batch` (= `zip_batch` + `build_colab_notebook` + `upload_to_drive`), plus `unpack_results`.
  - Reuse it for any new Colab job instead of writing another notebook generator; API details in the module docstring.
- Mount Drive *before* the batch and write results under `MyDrive/…`: `/content` and pip installs are lost each session, Drive output survives.
- Flush results per item (and use the domain tool's `--resume` where it has one) so a dropped session continues without redoing GPU work; stage a session-sized slice per run, not the whole job.
- Domain stage/package/load commands stay in the consuming skill:
  - OCR: `text-extraction-ocr` (`sansar_ocr` / `qwen_vl` `--colab --drive-upload`, `package-colab`, result loaders).
  - Proofreader batch: `proofreader-hyphenator` (`kaggle_runner.prepare_colab_batch` / `apply_colab_results`).

### Multi-account Colab rotation

When the `default` Colab account hits GPU usage limits (`Cannot connect to GPU backend`), rotate to another Google account configured via `chrome-agent --account <alias>` (account table, ports `9222–9227`, and `--headed` sign-in flow live in the private `browser` skill):

1. Start the secondary agent profile headlessly: `~/.local/bin/chrome-agent --account <alias>`.
2. Share the staged Drive notebook and batch zip with the secondary account (or make the batch zip link-readable so the notebook can fetch it with `gdown <file_id>`).
   - Secondary accounts mount *their own* `MyDrive/`, not the primary account's `MyDrive/` — either fetch the batch zip by Drive file ID (`gdown`) or add a Drive shortcut to the shared folder in the secondary account's `MyDrive/`.
3. Run `colab-run` with automatic multi-account rotation (`--accounts all` or a comma list) and built-in persistent `BrowserDownloadGuard` (`--wait-download` verifies `.crdownload` completion before disconnecting):
   ```bash
   doc-curation remote-jobs colab-run \
     --accounts all \
     --notebook <drive-id-or-url> \
     --cells 1,3,4,5,6 --wait-download <results.zip> --per-cell-timeout-s 7200
   ```
   *(Or target a single port/account explicitly via `--cdp-url http://127.0.0.1:<port> --account-hint <email>`.)*
4. Retrieve the results zip either from `~/Downloads` via Colab's `files.download` (`BrowserDownloadGuard` is active by default — lets you skip `drive.mount` with `--cells` to avoid first-time Drive OAuth loops) or from the secondary account's Drive.

### Live tunnel (interactive endpoint)

- When a job must serve a model to a local client (e.g. a `vLLM` tunnel for the proofreader/interleaver), the domain README owns the serve command (`doc_curation/llm/proofreader/kaggle_jobs/README.md`, section A).
- Quota/idle limits above still apply; tear down the tunnel and session when done, and report which platform served it.

## Shared job rules

- Keep run scripts, dataset staging and a short README (kernel/dataset IDs and commands) **in the project**, not only in `/tmp` — `/tmp` is wiped on session restart.
- Install dependencies inside every run: each remote session starts with a fresh environment; apt/pip installs never persist.
  - OCR example: `poppler-utils` for `pdf2image`, language data via `tessdata_best/<lang>.traineddata` when apt lacks it (e.g. `tesseract-ocr-san`); confirm with `tesseract --list-langs`.
- Wrap each item in `subprocess.run(..., timeout=…)` (or flush each result immediately as one JSONL row per item) so one pathological item cannot hang the session and partial results survive.
- Run CPU/Tesseract OCR **sequentially**: on a 4-vCPU remote box, 4 workers turn a 7 s page into a >120 s timeout — parallelism is a pessimisation for OCR.
- If a bulk job stalls twice, stop retrying: count exactly which items are actually needed and run only those.

## Web UI control

- **Agent-driven Chrome for Kaggle/Colab web UI control** (checking/stopping stuck sessions in Kaggle **Active Events**, clicking **Run all** / Drive OAuth in Colab): mechanics in the `browser` skill (chrome-agent CDP launch/connect, login pattern, never the user's main profile). Not repeated here.

## Reporting

For remote GPU jobs, report:

- Platform, and Kaggle kernel slug/id (or Colab notebook/session); dataset slug.
- Quota checked before launch: remaining + `refreshAt` (Kaggle), GPU-check result (Colab), or provider windows (LLM).
- Where the batch zip and results zip live, and where outputs landed.
- Items completed / skipped / resumed; interactive session cancelled (or its id, if deliberately left running).
- The consuming skill's own report format still applies (e.g. OCR `text_extraction_tools` metadata).
