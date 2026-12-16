---
name: llm-config
description: Maintains this repo's coding-agent configuration — the canonical OpenCode agents, commands, skills and AGENTS.md under doc_curation/llm/configurer/data, and their generated forms for antigravity, copilot, kilo, muse and vibe. Use when editing agents, commands, skills or AGENTS.md, when another harness's config must be regenerated, or to review a skill after an update.
---

Maintain the coding-agent config in `doc_curation/llm/configurer/`.

## Edit only the canonical files

Everything under `data/opencode/` is canonical:

- `AGENTS.md` — global rules.
- `agents/*.md` — subagent definitions; frontmatter needs `name` and `description`.
- `commands/*.md` — slash commands; the **filename stem is the command name** and frontmatter needs `description`.
- `skills/<name>/SKILL.md` — skills; the frontmatter `name` must match the directory.

Everything under `data/antigravity/`, `data/copilot/`, `data/kilo/`, `data/muse/`, `data/vibe/` is **generated**. Never edit those by hand — `sync` overwrites them and prunes stale files.

## After editing agents or commands

```bash
~/gitland/python_venv/bin/python -m doc_curation.llm.configurer sync --dry-run
~/gitland/python_venv/bin/python -m doc_curation.llm.configurer sync
```

`sync` converts agents for antigravity, copilot, kilo, muse and vibe, converts commands to Gemini-CLI-style TOML for antigravity, prunes stale output, and copies Muse agents to `~/.config/muse/agents` (Muse rejects a symlinked agent source and silently falls back to its built-ins).

`symlinks` creates or repairs the per-harness links into `data/` (run it after adding a skill or a harness, or with `--prune` to drop unmanaged links). `python -m doc_curation.llm.configurer all` runs both. Both accept `--dry-run`.

**Skills need no sync**: every harness symlinks the whole `data/opencode/skills` directory, so a new skill directory is live immediately.

### Private skills

A skill that must not live in the public `doc_curation` repo (personal/family data, tokens-adjacent tooling) lives in a private vault instead.

- Current vault: `~/gitland/vishvAsa/rahaShTippanyaH/content/opencode/skills/<name>/` (`PRIVATE_SKILLS_ROOT` in the configurer `common` module; override with env `DOC_CURATION_PRIVATE_SKILLS_ROOT`).
- Management is identical to canonical skills, via one relative symlink:

- The canonical dir holds only a symlink `data/opencode/skills/<name> -> <relative path to the private dir>`.
  - It is stored relative so the tracked link stays portable.
  - `symlinks` compares resolved paths, so an absolute link to the same target is left unchanged.
- `symlinks` scans `PRIVATE_SKILLS_ROOT` for dirs containing `SKILL.md` and creates/repairs those canonical links.
  - It warns when a private `SKILL.md` frontmatter `name` ≠ directory name.
  - A real (non-symlink) dir at the canonical place is a reported conflict, never deleted.
  - `--prune` additionally removes dangling canonical private links whose private dir has vanished.
- To privatize an existing skill: `mv` its canonical dir into the private root, then run `symlinks` — it creates the link. To un-privatize, reverse it.
- Private skills so far: `money` (personal finance; scripts included — renamed from `investment` 2026-12-13) `docs` (locating personal/family ID documents in the Dropbox vault + the sAMsthAnika-vivaraNAni sheet), and `upavishvAsa` (personal assistant: vyApAraH TODO.md + Google Calendar reminder sync via misc-rust). Tests: `tests/configurer_symlinks_test`.

## Updating derived AI prompts

`data/opencode/skills/proofreader-hyphenator/SKILL.md` is the canonical main copy of the proofreading and hyphenation rules.
Two standalone prompts in `dyumatsyAH` (read by `doc_curation.llm.get_prompt(path, block_index=0)`) are derived from it and should be regenerated with an LLM coding agent whenever rules in `proofreader-hyphenator/SKILL.md` change:

- `~/gitland/vishvAsa/sanskrit/content/lekhanam/proofreader/llm/prompt/Sanskrit_devanAgarI_markdown.md`
- `~/gitland/vishvAsa/sanskrit/content/lekhanam/proofreader/llm/prompt/bare-hyphenator.md`

### Rules for regenerating those two files

#### `Sanskrit_devanAgarI_markdown.md`

- Keep the Hugo TOML frontmatter (`+++\ntitle = "Sanskrit devanAgarI markdown"\n\n+++`) and update only the **first** fenced ```` ```markdown ... ``` ```` code block (leaving any human-only notes below it untouched).
- Phrase the rules from `proofreader-hyphenator/SKILL.md` as a self-contained single-turn prompt ("You are an expert Sanskrit proofreader and formatter...", `"Your entire output must be a single Markdown code block."`, ending with `"Are you ready?"`):
- Include the `<details><summary>मूलम्</summary>` preservation clauses (preamble and Final Markdown formatting bullet).
- Include Part 1 (Definitions, Separation Principle, Absolute Non-Separability Veto Rule, Boundary Types & Examples) and Part 2 (Workflow: cleanup, Core Separation Algorithm across Devanagari and non-Devanagari Sanskrit, Sentence and Phrase Line Breaks, `[[OLD|NEW]]` source error handling + `[[??]]` illegible spans, Final Markdown Formatting).
- **Exclude** coding-agent-only sections (`Special hyphenation tools` and `Report`).

#### `bare-hyphenator.md`

- Keep the Hugo TOML frontmatter (`+++\ntitle = "Bare Hyphenator"\n+++`) and place the prompt inside the **first** fenced ```` ```markdown ... ``` ```` code block.
- Match the regenerated `Sanskrit_devanAgarI_markdown.md` prompt block **except**:
- **Omit** both `<details><summary>मूलम्</summary>` preservation clauses (preamble sentence and Final Markdown formatting bullet), because callers such as `process_details_with_keys` pass bare or `मूलम्` detail blocks directly to it.
- **Omit** everything after the closing ```` ``` ```` fence (no `PROMPT ENDS ABOVE...`, `Variants`, or `उदाहरणानि`).

#### Verify

- Run `~/gitland/python_venv/bin/python` to confirm `doc_curation.llm.get_prompt(path)` extracts the full prompt cleanly (`block_index=0`) from both files without any coding-agent tool references.

## Inspecting session transcripts and thought chains

JetBrains Air exports agent sessions as `.airsession` archives (zip files containing `manifest.json` and `events.jsonl`, or extracted directories). `doc_curation.llm.session` parses them (including queued follow-up prompts from `FollowUpQueueMutationApplied`) to inspect the agent's thought chain, tool invocations, and interactions:

- **CLI Usage**:
  ```bash
  # Fast high-level index of all user prompts (with turn/tool/thought counts):
  ~/gitland/python_venv/bin/python -m doc_curation.llm.session /path/to/session.airsession --list-prompts

  # Group turns by user prompt (with Prompt Index TOC) and filter by regex or prompt range:
  ~/gitland/python_venv/bin/python -m doc_curation.llm.session /path/to/session.airsession \
    --group-by-user --prompt-filter "intra word" --user --tools --no-agent
  ~/gitland/python_venv/bin/python -m doc_curation.llm.session /path/to/session.airsession \
    --group-by-user --turns "1,3-5" --user --tools --dest /path/to/transcript.md

  # Include everything (user, tool calls, thinking, and agent messages):
  ~/gitland/python_venv/bin/python -m doc_curation.llm.session /path/to/session.airsession --dest /path/to/transcript.md --all
  ```

- **Python API**:
  ```python
  from doc_curation.llm import session

  # Compact prompt index:
  index_md = session.list_airsession_prompts("/path/to/session.airsession")

  # Filtered, grouped transcript:
  transcript = session.airsession_to_transcript(
      session_path="/path/to/session.airsession",
      dest_path="transcript.md",
      include_user=True,
      include_tool_calls=True,
      include_thoughts=True,
      include_agent=False,
      group_by_user=True,
      prompt_filter="intra word",  # optional case-insensitive regex
      turns="1-5",                 # optional 1-based range/index spec
      turn_ids=None,               # optional turnId or prefix list
  )
  ```

## Free-model notifier automation

A daily pair of OpenCode **shell** automations watches for newly announced OpenCode free models.

- Notifier: `aut_2773e81ba0017c2p6pWcbZJSNp`, cron `0 8 * * *`.
- Watchdog: `aut_2773e81bd0017M4OOseKi16gJM`, cron `10 8 * * *`.
- Both run in `Asia/Kolkata` and execute the deterministic script `~/.local/state/opencode/free_model_notifier.py` (no LLM involved).
- Why a script: earlier LLM prompt versions failed silently (both 2026-12-14 subagent runs died instantly with `AI.Error.QuotaExceeded: Free usage limit reached`, no edits, no email), so **failures must never be silent** (see Email).

### Catalog scope

- Zero-cost models from providers `opencode` and `opencode-go` only; OpenRouter/Kilo/etc. free models are out of scope.
- The script intersects two lists:
  - account-available ids from the `opencode models` CLI (alone, it carries no cost);
  - zero-cost entries in `https://models.dev/api.json` (alone, it would resurrect dozens of superseded free models).
- Names need not contain "free" (e.g. `big-pickle`, `beam-contributor` count).
- A listed id missing from models.dev is a loud catalog failure, not a silent skip.

### Target file

`~/gitland/vishvAsa/notes/content/math/probability/statistics/label_prediction/neural-network/large-language-model/Models.md`

- Insert one grouped bullet per new base model (all its zero-cost provider ids), or minimally add a missing exact id to a same-base row, preserving existing notes.
- Never invent parameters/context/benchmarks.
- Never delete rows or commit (edits are left uncommitted for review).

### Seen-state

- File: `~/.local/state/opencode/free-model-notifier-seen.json` (ids already notified/seeded).
- A model is "newly announced" iff its id is absent from this file — the email fires on new ids **even if a Models.md row already exists**.
- Row id-sync edits happen regardless of email.
- New ids are recorded only after a successful email (atomic tmp+rename); a failed email retries next day.
- Deleting the seen file resets detection (the next run treats the whole catalog as new).
- Setup history (relevant only if the seen-state looks wrong):
  - Seeded 2026-12-13 with only the then-current ids already documented in Models.md.
  - Undocumented ids at setup (`subq-savant-1.4-free` in both providers, `flint-v1.1-free`, `iceman-free`, `big-pickle`) were missed by the two quota-failed 2026-12-14 runs.
  - They were completed manually on 2026-12-15: rows inserted/updated, unread email `1a2773c15c766b94` sent and verified `UNREAD`, seen-state advanced to all 15 then-current ids.

### Email

- Sent only on newly announced ids, to self only (Gmail profile address via `curation_utils.google.gmail`; standing approval — no per-run dry-run).
- Content: per-model ids/release/status/variants, the exact final bullet, and the row action taken.
- Unread handling:
  - Requests `labelIds: ["UNREAD"]` on `messages.send` and verifies via `messages.get`.
  - On rejection, falls back to the plain gmail CLI send (self-sent Gmail normally lands unread in the inbox).
  - Current OAuth scopes are read+send only, so never rely on `messages.modify`.
- Attribution names the deterministic script via `prepend_agent_attribution`.

### Anti-silent-failure

- The script writes a heartbeat (`~/.local/state/opencode/free-model-notifier-last-run.json`) at start and end.
- On any exception it records `status: failed` + traceback there, sends a failure-alert email to self (also unread-labelled), and exits nonzero (visible as automation `lastOutcome: failed`).
- The 08:10 watchdog (`--watchdog`) independently alerts by email and exits nonzero if today's heartbeat is missing, stale, or not `ok` — covering hangs/kills that prevent the main run from alerting itself.
- Success-with-no-new-models days stay email-silent by design, but are recorded in the heartbeat and automation output.

### Operate/inspect

- `tools.automation.list` shows status/next run/lastOutput for both ids above (`pause`/`resume`/`delete` by id).
- Heartbeat and seen files live under `~/.local/state/opencode/`; run `git diff` on Models.md after a change.
- Manual checks with `python ~/.local/state/opencode/free_model_notifier.py`:
  - `--dry-run` — plan only.
  - `--watchdog` — heartbeat check.
  - `--self-test-alert` — real test alert email.
- Changing schedule/scope/email rules means recreating the shell automations and updating this section to match.

## opencode-san Desktop plugin

The **`opencode-san`** plugin (`~/gitland/sanskrit-coders/opencode-san`, GitHub `sanskrit-coders/opencode-san`, enabled in `~/gitland/vvasuki-git/sysconf/homedir/.config/opencode/opencode.jsonc`) extends OpenCode Desktop without forking it. Its `README.md` is the user-facing overview; the notes below are maintenance gotchas.

- **Rust FTS5 core (`rust/src/lib.rs`, `rust/src/main.rs` → `rust/target/release/opencode-san-core`):**
  - Incrementally indexes `~/.local/share/opencode/opencode.db` (read-only: `session_v2`, `session_message` `type='user'`, `session_part`) into `~/.cache/opencode/opencode-san-sessions.db`.
  - Excludes child subagent sessions (`parent_id IS NOT NULL`) by default.
  - Excludes `/tmp`/`/var/tmp` probe sessions (like `/tmp/github-san-opencode-e2e-*/probe.md`) by default (`includeEphemeral` overrides).
  - Records `lastModel` (`providerID/modelID#variant`).
  - Subcommands: `sync [--force]`, `search`, `prompts`, `candidates`.
- **Server plugin (`src/index.ts`, `src/rpc.ts`):**
  - Thin TypeScript wrapper over `opencode-san-core` registering RPC `opencode-san.session-search` (`search`, `prompts`, `refresh`, `findUnfinished`).
  - `findUnfinished` uses `ctx.experimental.generate.text` (`google/antigravity-gemini-3.5-flash-lite`) over `candidates` to surface sessions missing a successful reply or stalled on `"continue"`.
- **Desktop GUI (`src/gui.tsx` → `dist/gui-experimental.cjs`):**
  - Auto-restores open session tabs on startup via `Store.global` (`sessionTabs`).
  - Persists Done/TBC flags (`doneSessions`, default TBC).
  - Stores Chrome-style color-coded **Bookmarked tab groups** (`bookmarks`).
  - Titlebar **All sessions** button.
  - **`Ctrl+Shift+K`** (`/history`) opens **Sessions (`YY/MM/DD` tree)** / **Open tabs** / **Bookmarked tab groups**; **`Ctrl+Shift+B`** opens tab groups.
  - Dialog keyboard: `ArrowLeft`/`ArrowRight` expand/collapse tree date headers; `PageUp`/`PageDown` → `ArrowUp`/`ArrowDown` edge selection; `Space`/`Ctrl+Space` toggles the checkbox; `Alt+C` closes open tabs of a bookmark group.
  - `Ctrl/Shift+Click` + right-click directly on OpenCode's tab bar (`[data-titlebar-tab-slot][data-tab-key]`) or dialog rows bookmarks into groups.
- **Build, test & reload after edits:**
  ```bash
  nice -n 19 ionice -c3 cargo test --release --manifest-path rust/Cargo.toml
  nice -n 19 ionice -c3 cargo build --release --manifest-path rust/Cargo.toml
  bun run typecheck && bun run build && bun test
  ~/.config/ai.opencode.desktop/cli/$(ls ~/.config/ai.opencode.desktop/cli | tail -1)/opencode-cli reload
  ```
  *(In Desktop, click **Reload** under **Settings → Extensions → Plugins** if an already-open window needs the new `dist/gui-experimental.cjs`.)*

## Quota checkers

Use the `/quota` command (or run these directly) for the requested provider/model; never display secrets (refresh/access tokens).

- **Antigravity / Google (`opencode-antigravity-auth`)**
  - Source (Rust, canonical): `src/llm/antigravity_quota.rs` (`doc_curation::llm::antigravity_quota`); CLI binary `src/bin/antigravity_quota.rs` → `target/release/antigravity-quota`.
  - Command: `~/gitland/sanskrit-coders/doc_curation/target/release/antigravity-quota` (build: `nice -n 19 ionice -c3 cargo build --release --manifest-path ~/gitland/sanskrit-coders/doc_curation/Cargo.toml --bin antigravity-quota`).
  - Reports per-account quota groups and, via `retrieveUserQuotaSummary`, the separate **5-hour** and **weekly** windows (remaining/used %, reset time) with soft-threshold warnings.
  - Flags: `--account <substr>`, `--json`, `--help`.
- **Muse (`/opt/ai/muse/muse`)** — Command: `nice -n 19 timeout 60 /opt/ai/muse/muse usage` (shows subscription allowance/quota as reported by Muse).
- **Other providers/models:** no local quota checker is wired here yet; check the provider's own CLI/dashboard and add the checker to this section when one exists.

## Skill review (run on every skill update)

**Trigger**: after every edit to any `skills/<name>/SKILL.md` (or a file it bundles), review that skill against the criteria below before finishing — the whole file, not just the edited lines. Each criterion is one atomic check.

### 1. No mirroring

- Every fact/rule/list has exactly one canonical home (a skill, a repo doc, or a site page).
- Everywhere else, refer to it by path/URL/section name — never copy or paraphrase it.
- Check across skills, and between a skill and repo docs/site pages (grep a distinctive phrase).
- A generated or derived copy is allowed only if the skill names its source and the regeneration rule (see "Updating derived AI prompts").

### 2. No huge paragraphs

- One rule or fact per bullet; a bullet over ~400 characters must be split.
- Move run-on explanations into short follow-up bullets: *what*, then *why*, then *exception*.
- No wall-of-text table cells; tables hold short facts only.
- Mechanical check (lines over 400 characters):

  ```bash
  awk 'length>400{print FILENAME":"FNR": "length}' ~/gitland/sanskrit-coders/doc_curation/doc_curation/llm/configurer/data/opencode/skills/<name>/SKILL.md
  ```

### 3. Subsections over deep nesting

- Lists nest at most two levels (a bullet and its sub-bullets); never three.
- When a bullet needs sub-bullets that themselves need sub-bullets, promote it to a `###`/`####` subsection (heading + flat list).
- Procedures: one `###`/`####` heading per step, with a flat numbered list of the atomic tasks inside it. Refer to steps by heading name or number.
- Headings must be descriptive enough to navigate by (they are the table of contents for humans).
- Mechanical check (list items indented 4+ spaces, i.e. third level or deeper; fenced code inside a list is fine):

  ```bash
  grep -nE '^ {4,}([-*]|[0-9]+\.) ' ~/gitland/sanskrit-coders/doc_curation/doc_curation/llm/configurer/data/opencode/skills/<name>/SKILL.md
  ```

### 4. Scope and size

- One domain per skill; split or move unrelated material.
- Persistent data (per-person histories, dated incident logs, catalogs, transcripts) lives in repo/site pages and is linked, not embedded.
- Dated notes ("as of YYYY-MM-DD") only where the date changes what to do; otherwise drop them.

### 5. Frontmatter

- `name` equals the directory name.
- `description` states what the skill does and when to use it, in one or two sentences (≤ ~700 characters).

### 6. Accuracy

- Paths, URLs, commands, flags and function names exist (check with `ls`/`--help`/`grep`).
- Remove obsolete material instead of annotating it.

### 7. No restating of global rules

- Anything already in `AGENTS.md` (niceness, Rust-first, git safety, subagent/model selection) is referenced, not repeated.

### 8. No secrets

- No tokens, passwords or private file contents; only their locations.

### 9. Refer, don't re-document code

- Point to the module/docstring/`--help` for API details; keep only the workflow and gotchas here.

### 10. After the review

- Fix every violation found in the same task.
- Skills need no `sync` (see above); re-read the file once to confirm it renders and the frontmatter is intact.

## Gotchas

- Renaming a command file renames the generated TOML too; the stale one is pruned. After a rename, run `sync` rather than editing the generated file.
- Command names must match `[a-z0-9]+([-_][a-z0-9]+)*`; agent names allow only single hyphens.
- Prompts in the generated TOML use `{{args}}` for the user's arguments, where Markdown commands use `$ARGUMENTS`.
- A new harness needs an entry in `SYNCERS` (configurer sync module) and in `MANAGED_LINKS` (configurer symlinks module).
- `sync` only propagates *frontmatter description and body*; check the generated file after a large rewrite.

## Verify

- Re-read the generated file (e.g. `data/antigravity/commands/<name>.toml`) to confirm the content landed.
- Confirm a command or skill resolves at its harness path, e.g. `~/.config/opencode/commands/<name>.md` and `~/.config/opencode/skills/<name>/SKILL.md`.
