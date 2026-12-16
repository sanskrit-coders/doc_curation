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

- LLM-provider quota checkers and the Free-model notifier automation live in the `remote-execution` skill, "LLM providers" section (subsections "Quota checkers", "Free-model notifier automation"); remote-platform (Kaggle/Colab) quotas are its "Quota check" section. The `/quota` command follows those sections.

## Published Hugging Face models

- **Canonical organization:** `https://huggingface.co/sanskrit-coders` (publish custom models/adapters here, e.g. `https://huggingface.co/sanskrit-coders/qwen3-14b-sanskrit-lora`).
- **Source & auth:** local weights under `doc_curation/data/models/`; org uploads require a classic Write token or org-scoped permissions (tokens live in `~/gitland/vvasuki-git/sysconf/kunchikA/tokens.toml` under `[hugging_face]`).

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
