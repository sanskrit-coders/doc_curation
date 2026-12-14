---
name: llm-config
description: Maintains this repo's coding-agent configuration — the canonical OpenCode agents, commands, skills and AGENTS.md under doc_curation/llm/configurer/data, and their generated forms for antigravity, copilot, kilo, muse and vibe. Use when editing agents, commands, skills or AGENTS.md, or when another harness's config must be regenerated.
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

A skill that must not live in the public `doc_curation` repo (personal/family data, tokens-adjacent tooling) lives in a private vault instead — currently `~/gitland/vishvAsa/rahaShTippanyaH/content/opencode/skills/<name>/` (`PRIVATE_SKILLS_ROOT` in the configurer `common` module; override with env `DOC_CURATION_PRIVATE_SKILLS_ROOT`). Management is identical to canonical skills, via one relative symlink:

- The canonical dir holds only a symlink `data/opencode/skills/<name> -> <relative path to the private dir>` (stored relative so the tracked link stays portable; `symlinks` compares resolved paths, so an absolute link to the same target is left unchanged).
- `symlinks` scans `PRIVATE_SKILLS_ROOT` for dirs containing `SKILL.md`, creates/repairs those canonical links, and warns when a private `SKILL.md` frontmatter `name` ≠ directory name. A real (non-symlink) dir at the canonical place is a reported conflict, never deleted. `--prune` additionally removes dangling canonical private links whose private dir has vanished.
- To privatize an existing skill: `mv` its canonical dir into the private root, then run `symlinks` — it creates the link. To un-privatize, reverse it.
- Private skills so far: `money` (personal finance; scripts included — renamed from `investment` 2026-12-13) and `docs` (locating personal/family ID documents in the Dropbox vault + the sAMsthAnika-vivaraNAni sheet). Tests: `tests/configurer_symlinks_test`.

## Updating derived AI prompts

`data/opencode/skills/proofreader-hyphenator/SKILL.md` is the canonical main copy of the proofreading and hyphenation rules.
Two standalone prompts in `dyumatsyAH` (read by `doc_curation.llm.get_prompt(path, block_index=0)`) are derived from it and should be regenerated with an LLM coding agent whenever rules in `proofreader-hyphenator/SKILL.md` change:

- `~/gitland/vishvAsa/sanskrit/content/lekhanam/proofreader/llm/prompt/Sanskrit_devanAgarI_markdown.md`
- `~/gitland/vishvAsa/sanskrit/content/lekhanam/proofreader/llm/prompt/bare-hyphenator.md`

### Rules for regenerating those two files

1. **`Sanskrit_devanAgarI_markdown.md`:**
   - Keep the Hugo TOML frontmatter (`+++\ntitle = "Sanskrit devanAgarI markdown"\n\n+++`) and update only the **first** fenced ```` ```markdown ... ``` ```` code block (leaving any human-only notes below it untouched).
   - Phrase the rules from `proofreader-hyphenator/SKILL.md` as a self-contained single-turn prompt ("You are an expert Sanskrit proofreader and formatter...", `"Your entire output must be a single Markdown code block."`, ending with `"Are you ready?"`):
     - Include the `<details><summary>मूलम्</summary>` preservation clauses (preamble and Final Markdown formatting bullet).
     - Include Part 1 (Definitions, Separation Principle, Absolute Non-Separability Veto Rule, Boundary Types & Examples) and Part 2 (Workflow: cleanup, Core Separation Algorithm across Devanagari and non-Devanagari Sanskrit, Sentence and Phrase Line Breaks, `[[OLD|NEW]]` source error handling + `[[??]]` illegible spans, Final Markdown Formatting).
     - **Exclude** coding-agent-only sections (`Special hyphenation tools` and `Report`).

2. **`bare-hyphenator.md`:**
   - Keep the Hugo TOML frontmatter (`+++\ntitle = "Bare Hyphenator"\n+++`) and place the prompt inside the **first** fenced ```` ```markdown ... ``` ```` code block.
   - Match the regenerated `Sanskrit_devanAgarI_markdown.md` prompt block **except**:
     - **Omit** both `<details><summary>मूलम्</summary>` preservation clauses (preamble sentence and Final Markdown formatting bullet), because callers such as `process_details_with_keys` pass bare or `मूलम्` detail blocks directly to it.
     - **Omit** everything after the closing ```` ``` ```` fence (no `PROMPT ENDS ABOVE...`, `Variants`, or `उदाहरणानि`).

3. **Verify:** Run `~/gitland/python_venv/bin/python` to confirm `doc_curation.llm.get_prompt(path)` extracts the full prompt cleanly (`block_index=0`) from both files without any coding-agent tool references.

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

A daily OpenCode automation, **"Daily OpenCode free-model notifier"** (`aut_26daefacf0017hT7Z0g9tIv5Hi`, cron `0 8 * * *` in `Asia/Kolkata`, prompt action targeted at a fresh `general` subagent per run), watches for newly announced OpenCode free models:

- **Catalog scope:** zero-cost models (every cost tier $0 input/output) from providers `opencode` and `opencode-go` only, via the Code Mode `opencode.models` tool (`all: true`, paged). Names need not contain "free" (e.g. `big-pickle`, `beam-contributor` count); OpenRouter/Kilo/etc. free models are out of scope.
- **Target file:** `~/gitland/vishvAsa/notes/content/math/probability/statistics/label_prediction/neural-network/large-language-model/Models.md` — insert one grouped bullet per new base model (all its zero-cost provider ids) or minimally add a missing exact id to a same-base row, preserving existing notes; never invent parameters/context/benchmarks; never delete rows or commit (edits are left uncommitted for review).
- **Seen-state:** `~/.local/state/opencode/free-model-notifier-seen.json` (ids already notified/seeded). A model is "newly announced" iff its id is absent from this file — the email fires on new ids **even if a Models.md row already exists**. Row id-sync edits happen regardless of email. Seeded at setup (2026-12-13) with only the then-current ids already documented in Models.md, so the first run inserts/emails the then-undocumented current ids (at setup: `subq-savant-1.4-free` in both providers, `flint-v1.1-free`, `iceman-free`, `big-pickle`). New ids are recorded only after a successful email (atomic tmp+rename); a failed email retries next day. Deleting the seen file resets detection (next run treats the whole catalog as new).
- **Email:** only on newly announced ids, to self only (Gmail profile address via `curation_utils.google.gmail`, standing approval — no per-run dry-run), with per-model ids/release/status/variants, the exact final bullet, and the row action taken. Unread: requests `labelIds: ["UNREAD"]` on `messages.send` and verifies via `messages.get`; on rejection it falls back to the plain gmail CLI send (self-sent Gmail normally lands unread in the inbox). Current OAuth scopes are read+send only, so `messages.modify` must not be relied on. Attribution uses the run's actual LLM model name via `prepend_agent_attribution`.
- **Operate/inspect:** `tools.automation.list` (status/next run/lastOutput), `pause`/`resume`/`delete` by the id above; check the seen file and `git diff` on Models.md after a run. Changing schedule/scope/email rules means recreating the automation (prompt action, cron trigger) and updating this section to match.

## opencode-san Desktop plugin

The **`opencode-san`** plugin (`~/gitland/sanskrit-coders/opencode-san`, GitHub `sanskrit-coders/opencode-san`, enabled in `~/gitland/vvasuki-git/sysconf/homedir/.config/opencode/opencode.jsonc`) extends OpenCode Desktop without forking it:

- **Rust FTS5 core (`rust/src/lib.rs`, `rust/src/main.rs` → `rust/target/release/opencode-san-core`):**
  - Incrementally indexes `~/.local/share/opencode/opencode.db` (read-only: `session_v2`, `session_message` `type='user'`, `session_part`) into `~/.cache/opencode/opencode-san-sessions.db`.
  - Excludes child subagent sessions (`parent_id IS NOT NULL`) and `/tmp`/`/var/tmp` probe sessions (like `/tmp/github-san-opencode-e2e-*/probe.md`) by default (`includeEphemeral`), and records `lastModel` (`providerID/modelID#variant`).
  - Subcommands: `sync [--force]`, `search`, `prompts`, `candidates`.
- **Server plugin (`src/index.ts`, `src/rpc.ts`):**
  - Thin TypeScript wrapper over `opencode-san-core` registering RPC `opencode-san.session-search` (`search`, `prompts`, `refresh`, `findUnfinished`).
  - `findUnfinished` uses `ctx.experimental.generate.text` (`google/antigravity-gemini-3.5-flash-lite`) over `candidates` to surface sessions missing a successful reply or stalled on `"continue"`.
- **Desktop GUI (`src/gui.tsx` → `dist/gui-experimental.cjs`):**
  - Auto-restores open session tabs on startup via `Store.global` (`sessionTabs`), persists Done/TBC flags (`doneSessions`, default TBC), and stores Chrome-style color-coded **Bookmarked tab groups** (`bookmarks`).
  - Titlebar **All sessions** button, **`Ctrl+Shift+K`** (`/history`) for **Sessions (`YY/MM/DD` tree)** / **Open tabs** / **Bookmarked tab groups**, and **`Ctrl+Shift+B`** for tab groups.
  - Supports `ArrowLeft`/`ArrowRight` expand/collapse on tree date headers, `PageUp`/`PageDown` → `ArrowUp`/`ArrowDown` edge selection, `Space`/`Ctrl+Space` checkbox toggle, `Alt+C` to close open tabs of a bookmark group, and `Ctrl/Shift+Click` + right-click directly on OpenCode's tab bar (`[data-titlebar-tab-slot][data-tab-key]`) or dialog rows to bookmark into groups.
- **Build, test & reload after edits:**
  ```bash
  nice -n 19 ionice -c3 cargo test --release --manifest-path rust/Cargo.toml
  nice -n 19 ionice -c3 cargo build --release --manifest-path rust/Cargo.toml
  bun run typecheck && bun run build && bun test
  ~/.config/ai.opencode.desktop/cli/$(ls ~/.config/ai.opencode.desktop/cli | tail -1)/opencode-cli reload
  ```
  *(In Desktop, click **Reload** under **Settings → Extensions → Plugins** if an already-open window needs the new `dist/gui-experimental.cjs`.)*

## Gotchas

- Renaming a command file renames the generated TOML too; the stale one is pruned. After a rename, run `sync` rather than editing the generated file.
- Command names must match `[a-z0-9]+([-_][a-z0-9]+)*`; agent names allow only single hyphens.
- Prompts in the generated TOML use `{{args}}` for the user's arguments, where Markdown commands use `$ARGUMENTS`.
- A new harness needs an entry in `SYNCERS` (configurer sync module) and in `MANAGED_LINKS` (configurer symlinks module).
- `sync` only propagates *frontmatter description and body*; check the generated file after a large rewrite.

## Verify

- Re-read the generated file (e.g. `data/antigravity/commands/<name>.toml`) to confirm the content landed.
- Confirm a command or skill resolves at its harness path, e.g. `~/.config/opencode/commands/<name>.md` and `~/.config/opencode/skills/<name>/SKILL.md`.
