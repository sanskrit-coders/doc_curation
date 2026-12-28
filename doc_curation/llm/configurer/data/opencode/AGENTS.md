# Global instructions

## Subagents

- Delegate to subagents whenever possible — exploration, research, multi-step work, or anything matching a listed agent's description — to keep the main context small.
- When running in JetBrains Air (which does not render background wakeups after a turn ends), poll active subagents periodically within the turn (using synchronous waits and `manage_subagents` checks) rather than ending the turn, and resume polling after handling any new user messages while subagents remain active.

### Model selection

- Be careful to use a free/lightweight model whenever possible.
- For bulk, mechanical, or low-risk work (formatting, repetitive edits, simple searches, large-file scanning), prefer the best available zero-cost model as ranked in `~/gitland/vishvAsa/notes/content/math/probability/statistics/label_prediction/neural-network/large-language-model/Models.md` (currently `opencode/muse-ember-1.1-free` / `opencode-go/muse-ember-1.1-free` / `openrouter/meta/muse-ember-1.1:free` / `kilo/meta/muse-ember-1.1:free`; fallbacks `opencode/deepseek-v4.1-flash-free` — also good with Sanskrit commentary interleaving, `opencode-go/iceman-contributor-free`, `opencode/iceman-free`, or `kilo/nvidia/nemotron-3-ultra-550b-a55b:free` for non-confidential trial work) or a low-cost model (e.g. `google/antigravity-gemini-3.5-flash-lite`). You can even use `*-tui` subagents for accessing such models.
- When delegating to a subagent, pass the model explicitly via the `model` parameter, e.g. `opencode-go/muse-ember-1.1-free#high`.
- Reserve stronger/paid models for judgment calls, verification of free/lighter-model output, and tasks where the lighter model is unsuitable.

## Automations

- **Prefer non-LLM checks (`type: "shell"` or `type: "code"`):** For polling, watchdogs, and threshold monitors, use `action: { type: "shell" }` or `action: { type: "code" }` (zero LLM calls while waiting) instead of `type: "prompt"` or waking a frontier/paid session.
- **Notify via unread self-email for non-agent alerts:** When a `type: "shell"` check succeeds and only needs to alert the user, send an unread self-email (`~/gitland/python_venv/bin/python -m curation_utils.google.gmail --no-interactive send --to self --subject "..." --body-file - --mark-unread`, gated by a sentinel/state check so it alerts once) plus an optional `DISPLAY=:1 notify-send`, rather than waking an LLM session just to relay a status message.
- **No unsolicited autolaunch:** Never autolaunch interactive browsers (`chrome-agent --headed`) or heavy sessions from background automations unless explicitly requested by the user.
- **When an LLM turn *is* genuinely required on trigger:** Pass a zero-cost/lightweight model explicitly via `to: { subagent: "...", model: "..." }` (e.g., `opencode/muse-ember-1.1-free#medium`); note that automation-spawned subagents do not report back to the creating chat, so instruct them to notify via unread self-email or `~/.local/bin/ask-gui` if user action is needed.


## Compute

- Do NOT run CPU-heavy or RAM-heavy tasks (including local LLM inference/weights like `vLLM`, `Ollama`, or `Qwen3-14B`) on the local machine; offload them to Kaggle or Google Colab instead (platform choice and quota checks: the `remote-execution` skill). Avoid grinding the local CPU or pushing the machine into swap.
- **Be nice — never hog the CPU:** Run all CPU/IO-heavy shell work under `nice -n 19 ionice -c3` (or at minimum `nice -n 19`) so interactive work stays responsive. This explicitly includes `rustc`/`cargo` builds & tests, `pdftoppm`/Ghostscript PDF rendering & compression, `ffmpeg`, and OCR — these must also have their **parallelism capped** so they can't saturate all cores: `cargo build -j2` (or `CARGO_BUILD_JOBS=2`), `-P2`/`--workers 2`-style limits for batch tools, never default all-core parallelism locally. For long builds/jobs, prefer a hard cap on top of nice: `systemd-run --user --scope -p CPUQuota=200% nice -n 19 ionice -c3 <cmd>` (200% = 2 cores).
- **No orphaned background jobs:** When a shell, PTY daemon, subagent, or `*-tui` parent exits, its surviving children are reparented to PID 1 and keep burning CPU invisibly (recurring `python -`, `grep -rn`, and `find` orphans). Prevent escapes:
  - Write non-trivial or long-running scripts to files (e.g. `/tmp/opencode/<name>.py`) instead of anonymous `python - <<EOF` heredocs, so the process is identifiable from its cmdline and killable by name.
  - Wrap scans, conversions, and builds in `timeout` (e.g. `timeout 10m nice -n 19 ionice -c3 ...`) and prefer the harness's managed background mechanism (with its own timeout/log) over `(cmd &)` / bare `nohup cmd &` inside a shell call.
  - If a job must genuinely outlive the shell call, detach it explicitly (`setsid` + `nohup`, stdin from `/dev/null`, stdout/stderr to a log file), record and report its PID and log path, and poll it to completion or an explicit hand-off — never fire-and-forget silently.
  - Before ending a turn, interrupting a subagent/background task, or closing a session: list your children (`pgrep -P $$`), wait for or kill any long-runners you started, and verify none remain. Quick orphan sweep: `ps -eo pid,ppid,etime,%cpu,comm | awk '$2==1 && $4+0>50'`.
  - If you find PPID=1 CPU hogs left by earlier sessions, kill them (`TERM`, then `KILL`) and report the PIDs.
- **Vision & PDF image budget (soft cap 1 page per 5):**
  - Never perform bulk OCR locally via multimodal `read()` on page PNGs, never pre-render full books to `png/` directories alongside `drive_ocr` (render on demand only for isolated checks or Kaggle staging), and never pass bulk `png/` directories to proofreading subagents.
  - Keep local/in-session paid vision inspection (`read()` on PDF/scan images) within a **soft limit of 1 page per 5 pages** (`max(1, ceil(N / 5))`; on long books also prefer cropped paragraph strips over full pages).
  - If `> 1 in 5` pages require visual reading/re-OCR, escalate to **Kaggle/Colab VLM OCR** (`doc-curation ocr chitrapathak-stage` / `datalab-stage` via `doc_curation::pdf::ocr::{chitrapathak_ocr,datalab_ocr}`; Kaggle↔Colab fallback per the `remote-execution` skill). If paid/in-session vision genuinely helps beyond the 1-in-5 limit (e.g., Vedic svaras, dense mixed-script tables, or degraded prints where Drive and Kaggle/Colab VLMs fail), **get explicit user confirmation first** before proceeding.
- **Memory budget (32 GiB total RAM, max 4 GiB per LLM process):** Keep every single LLM process (`agy`, `opencode`, `kilo`, `copilot`, `muse`, `vibe`, and spawned `*-tui` or workflow workers) under **4 GiB RAM**:
  - Before spawning concurrent LLM runs (`*-tui`, `run_workflow`, multiple subagents), check headroom with `free -h` and cap concurrency so total memory stays comfortably within 32 GiB alongside the IDE and desktop.
  - When launching headless LLM CLI processes via shell, enforce a 4 GiB ceiling where practical — e.g. `systemd-run --user --scope -p MemoryMax=4G ...` (with `GOMEMLIMIT=3500MiB` for Go binaries such as `agy`, or `NODE_OPTIONS="--max-old-space-size=3584"` for Node CLIs).
  - Keep session footprints small (avoid loading multi-megabyte tool outputs, large binaries, or huge raw files into context), and close/retire finished heavy threads so per-session workers release memory. If an existing LLM process exceeds ~4 GiB RSS (`ps -eo pid,rss,comm`), do not spawn additional sessions/subagents inside it — finish cleanly and alert the user to restart/recycle that process.

## Asking the user

- The chat client may not be able to render interactive prompts: the `question` tool can fail with "The question couldn't be shown to the user in this client" (seen with OpenCode over ACP inside IntelliJ Air). Do not treat that as a hard stop — fall back in this order:
  1. `~/.local/bin/ask-gui "Question?"` — free-text answer on stdout.
  2. `~/.local/bin/ask-gui -c "Pick one" "A" "B" ...` (or `-m` for multi-select) — chosen option(s) on stdout.
  3. Ask in the reply text and end the turn.
  The scripts pop a zenity (falling back to kdialog/yad) dialog on `DISPLAY` (default `:1`), time out after 300 s (`ASK_GUI_TIMEOUT`), and exit 1 if the user cancels. Only use them for genuine blocking decisions; otherwise make a stated assumption and continue.

## Privileged commands (sudo)

- `sudo` requires a password on this machine. Prompt for it in a GUI dialog rather than failing or asking for the password in chat: `SUDO_ASKPASS=~/.local/bin/sudo-askpass sudo -A <command>`. `sudo -A -v` primes the sudo timestamp, after which plain `sudo` keeps working for `timestamp_timeout`. `pkexec <command>` also works (the polkit-gnome agent is running).
- Never request, echo, or store the password in plain text or in files. Prefer doing the unprivileged part (download, extract, verify) first and then running a single, clearly-explained privileged command.

## Existing code

Use and maintain existing code where possible — it is installed in the venv at `~/gitland/python_venv`, so invoke `~/gitland/python_venv/bin/python` (**not** the default `python3`).

**Prefer Rust over Python wherever possible — especially for code likely to be retained AND for heavy/bulk text processing:**
- Put retained utilities, validators, parsers, and text-processing logic in the repo's Rust crate with a thin Python/PyO3 shell keeping the existing Python API. When promoting a scratch utility into a retained repo, port it to Rust rather than promoting the Python prototype as-is.
- **Never work around a bug or missing feature in a Rust-backed crate** (e.g. `sanscript.rust`, `md_curation`, `doc_curation`, `curation_utils`) via Python post-processing or caller-side string hacks — fix the underlying Rust source (and canonical data such as `common_maps`), rebuild, and run `cargo test` + `pytest`.
- **Even for one-off bulk corpus migrations, alignments, HTML/Markdown parsing, or multi-file transformations** (hundreds/thousands of files), default to a Rust binary/helper (`cargo run --release ...` or a crate function) rather than writing a Python pipeline. Reserve Python strictly for still-Python glue (network/LLM clients, scraping fetchers, OCR/subprocess wrappers) and tiny orchestration scripts calling Rust `_core` APIs.

The curation repos (`curation_utils`, `md_curation`, `audio_curation`, `audio_utils`, `indic-transliteration/sanscript.rust`) are Rust-backed with PyO3 bindings: logic lives in each repo's `src/` Rust crate, PyO3 bindings in `python/src/`, and the Python packages are thin shells over the `_core` extension with unchanged Python APIs (`doc_curation` itself is now a **pure Rust** crate and CLI `doc-curation` / `llm-configurer` / `hugo-site`, with no Python package). When changing ported logic in PyO3 repos, edit the Rust sources + bindings, rebuild the extension (`cargo build --release -p <pkg>-python` and copy `target/release/lib_core.so` to `<pkg>/_core.abi3.so`, or `maturin develop --release` in the venv), and run both `cargo test` and `pytest`. Still-Python areas (network/LLM clients, OCR/subprocess glue, scraping fetchers) remain Python — check the target module's docstring for which side owns the logic.

**Editable installs for our packages only:** In `python_venv`, our own packages (`curation_utils`, `md_curation`, `doc_curation`, `audio_curation`, `audio_utils`, `indic_transliteration`, `chandas`, `dict_curation`, `jyotisha`, …) must be installed **editable** (`pip install -e <local-checkout>`), so local Rust/Python edits take effect without reinstalling. Third-party dependencies (pandas, scipy, bs4, …) always come from PyPI wheels — never editable installs or vendored copies of third-party packages. When refreshing the venv, reinstall our packages editable from their local checkouts (`pip install -e --no-deps <repo>`) and let pip/Hatch resolve third-party deps from PyPI normally.

### doc_curation / md_curation
Before writing text-processing code, check these in `~/gitland/sanskrit-coders/doc_curation` and `~/gitland/sanskrit-coders/md_curation`:

- `md_curation.library` has `apply_function` which is especially useful for bulk processing Markdown files within a path. Use it in combination with other functions as needed.
- `doc_curation` (pure Rust crate/CLI `doc-curation` in `~/gitland/sanskrit-coders/doc_curation/src/sanskrit/`) includes `accent::sandhi_check` (forward-sandhi verification), `accent::reconciler` for `[[OLD|NEW]]` suggestions, `accent::validator` (for block integrity), and `fixer`.

For files and images you save to Hugo sites (standard Optitrans descriptive filenames via `curation_utils.file_helper.get_storage_name(SANSKRIT_TEXT, source_script=sanscript.IAST)`, avoiding text-only screenshots when text can be quoted), read and follow the `website` skill.


### Other libraries

For meters, there is `chandas`. For archive.org work and "source to site-page" catalog updates, use the `archival-cataloging` skill.

### Environment & Dependency Hygiene (Local Venv vs. Clean CI)

The local `~/gitland/python_venv` contains editable checkouts of sister repos (`curation_utils`, `chandas`), optional extras, and local corpora. **Tests passing locally in `python_venv` does not guarantee CI passes on GitHub Actions!** Follow these rules:

1. **Sister-repo dependencies (`curation_utils`, `chandas`)**: If your changes rely on new or modified code in a sister repo, you must:
   - Bump `version` in the sister repo's `pyproject.toml` (and the Rust crate's `Cargo.toml` version when the change is in Rust code).
   - Ensure the sister repo's CI passes and publishes the new release to PyPI.
   - Bump `requirements.txt` in the consuming repo (e.g. `curation_utils>=0.2.12`).
   - Never push a consuming repo while pointing to an older PyPI release for newly added APIs.
2. **Optional extras must be imported lazily**: Never import packages listed in `extras.txt` (like `pypdf`, `scipy`, `googleapiclient`, `google-genai`, `pymupdf`, `cv2`) at module top level. Use function-local imports so module imports and test collection succeed on a bare `pip install .`.
3. **Guard local-only data in tests**: Tests requiring local checkouts (`~/gitland/...`), local corpora, or `vidyut.kosha` FST data must be guarded with `@pytest.mark.skipif(...)` or `pytest.importorskip(...)`.
4. **Verify packaging & clean-CI parity before pushing**: For Rust crates (e.g. `doc_curation`), run `cargo test --lib --bins` and `cargo run --bin verify-clean-ci`. For Python/PyO3 sister crates (`curation_utils`, `md_curation`), run `tests/optional_deps_test` and `scripts/verify_clean_ci.py`, plus `cargo test --release` in the crate.

## Git

See the git skill for single-repo rules plus bulk `github_helper` workflows (`status`/`push`/`pull-all`). Core safety rules (always apply):

- **Always edit, commit, and push in the shared checked-out directories (`~/gitland/...`):** All sessions must work on the same checked-out files. Never create temporary `git worktree`s or separate clones to work around dirty or behind state — pushing from a detached worktree advances `origin` while leaving the main checkout stale, causing conflicts for later sessions.
- **Keep `.git/index` and upstream in sync without `--autostash`:** Before editing, fetch/fast-forward if clean; commit only your own paths (`git commit --only ...`), try `git push` directly (after `git fetch`), and only rebase when `git rev-list --count HEAD..@{u} > 0` after checking `git status --porcelain` for `AD` or unrelated dirty entries. Do **not** run `git pull --rebase --autostash` unconditionally: on an `AD` entry (staged in `.git/index`, deleted on disk), `--autostash` re-materializes the stale staged blob onto disk.
- **Keep `.git/index` in sync on file moves and deletes:** When relocating or deleting tracked/staged files via scripts or shell, use `git mv` / `git rm` (or `git rm --cached` on the old path) so `.git/index` does not retain an `AD` ghost of the old path.

## Final report
- Guess what the user may want to do next and next steps.
- **Suggest retaining useful tooling:** When work produces a reusable utility, validator, parser, or workflow (even if prototyped as a scratch script), suggest promoting it into the appropriate shared repository (such as `md_curation` or `doc_curation`) with tests rather than leaving it ephemeral.
