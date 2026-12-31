---
name: review
description: Reviews code, Sanskrit text diffs, and historical/epigraphical articles for correctness, modularity, and regressions; documents/invokes diff_san tools (`local-diff-san`, `pull_requests_san`, `pada_svara`, `edit-core-comm`) and reviews dyuganga proofreader PRs. Use when a diff, PR, Vedic accent review, core/commentary edit, proofreader PR, or historical/epigraphical article needs review or verification.
---

Review the current changes. List findings in severity order with file and line references.

## Historical review

When reviewing historical, epigraphical, or archival articles (e.g. ingested presentations, dossiers, or temple histories):

### Evidentiary checks

- **Separate thesis from primary evidence:** Identify the author's core argument, then check whether quoted primary sources (*ARIE*, *MAR*, *SII*, court judgments, archival letters) actually support the claims made from them.
- **Verify dates and calendar equivalents:** Cross-check Śaka/Vikrama/cyclic (*saṁvatsara*) dates, regnal years, and dynastic reigns (`jyotisha` or primary epigraphical indices), catching silent century jumps and mismatched dates.
- **Check lineages and titles:** Verify *gotra*, *sūtra*, *śākhā*, and parentage against quoted texts; distinguish honorific/administrative titles (e.g. *Panta*, *Dīkṣita*) and occupational roles (e.g. *Tādanambi*) from family surnames.
- **Restraint:** Flag only verifiable contradictions, misdatings, conflations, or uncorroborated claims with exact internal or primary references; never assert speculation as fact.

### Placing review notes (`<details>`)

- **Appropriate in-place locations:** Record findings in `<details><summary><MODEL_NAME></summary>...</details>` blocks placed directly at the relevant sections inside each affected article (plural blocks across articles/sections when multiple files or sections have issues).
- **Model title:** Use your actual active underlying LLM model name as the `<summary>` title (e.g. `Gemini 4 Hydrogen`, never the harness name or another session's model).

## Code review rules

- **Interactive UI consistency**: any web UI in the diff must follow the website skill's UI conventions section.
  - Required patterns: lookup-page pattern language, comboboxes over native dropdowns, shareable-URL views with prefilled forms and auto-loaded defaults, graceful degradation.
  - Shared keyboard shortcuts stay intact: `Ctrl+F`/`Ctrl+G` find, `Esc` clear, `Enter` confirm, `Alt+W` view toggle, `Alt+D` open in local-diff-san.
  - Flag deviations and rebound reserved keys.
- **Function size**: Functions should not be too big — severity increases every 100 lines. Split into smaller functions.
- **Module size**: Modules should not be too big — severity increases every 10 functions. Convert into a package with multiple modules.
- **Data externalization**: Any significantly large data should be externalized into TOML files and such.
- **Cross-package dependencies, optional extras & test isolation**: follow `AGENTS.md` ("Environment & Dependency Hygiene"); verify PyPI releases with `curl -s https://pypi.org/pypi/<package>/json | jq .info.version`.

## Sanskrit & code diff tools (`~/gitland/sanskrit-coders/diff_san`)

Tools are installed editable in `~/gitland/python_venv/bin/` (web bundles live at `https://sanskrit-coders.github.io/diff_san/`).

### 1. `local-diff-san` — Local file, directory & Git revision diff GUI

- **Package / code**: `~/gitland/sanskrit-coders/diff_san/local_diff` (`local-diff-san` / `~/gitland/python_venv/bin/python -m local_diff_san`, default port `8772`).
- **Invocations**:
  - `~/gitland/python_venv/bin/local-diff-san` — changed files in current repo vs `HEAD`
  - `~/gitland/python_venv/bin/local-diff-san <file-or-dir> [--rev HEAD~1]`
  - `~/gitland/python_venv/bin/local-diff-san <left.md> <right.md>` (add `--head` to compare both paths against `--rev` instead)
  - Flags: `--rev REV`, `--head`, `--port PORT`, `--no-browser`, `--restart`, `--export-static docs/local_diff/index.html`
- **Capabilities**:
  - Views: single-pane inline word flow (default; toggleable to 2-pane LHS/RHS); modes `Word` / `Char (\X)` (`Alt+W`; keeps combining Vedic accent marks such as `U+1CD3` `᳓` attached) / `Codept`.
  - Text options: Unicode normalization (`NFC`/`NFD`/`NFKC`/`NFKD`), `No punct`, `Tiro Devanagari Sanskrit` typography.
  - Navigation: sandhi diff highlighting (`Alt+Shift+↑`/`↓`), `Tab`/`Shift+Tab` diff stepping, `Ctrl+Space` **"Checked until here"** marker, browser `localStorage` location persistence.
  - Find: inline Row 3 codepoint-exact Find (`Ctrl+F`, `Ctrl+G`/`Ctrl+Shift+G`, `Esc` clears).
  - Git: scoped `git commit --only` & push (`Ctrl+A` selects all dirty files; reloads to 0 changed files after commit+push).
  - Links: GoldenDict (`📖 GD`), IntelliJ IDEA `--line` links.

### 2. `pull_requests_san` — Multi-repo / single-repo GitHub PR reviewer

- **Package / code**: `~/gitland/sanskrit-coders/diff_san/pull_requests` (`pull_requests_san` / `~/gitland/python_venv/bin/python -m pull_requests_san`, default port `8770`).
- **Invocations**:
  - `~/gitland/python_venv/bin/pull_requests_san [--owner vishvAsa] [--state pend_comm|open|merged|all] [--repo REPO] [--local-org-dir DIR]`
  - Flags: `--token TOKEN`, `--port PORT`, `--no-browser`, `--restart`, `--export-static docs/pull_requests/index.html`
- **Capabilities**:
  - Same Sanskrit diff engine as `local-diff-san`, plus the GitHub PR review workflow (`Pend+Comm` default filter; `Alt+O`/`Alt+C`/`Alt+M`/`Alt+L`).
  - Threads: `Alt+S` resolve/unresolve selected thread, `Alt+Shift+S` reply, `Ctrl+D`/`Ctrl+Shift+D` (`Alt+D`/`Alt+Shift+D` unresolved) comment navigation, `Ctrl+Click` / line-range draft comments.
  - PR actions: `Alt+B` open in browser, `Alt+Shift+M` merge, `Alt+Shift+C` close/reopen; 3-way merge conflict diffs.
  - Also: inline Row 3 Find (`Ctrl+F`), browser `localStorage` location persistence.

### 3. `pada_svara` — Vedic accent (`[[OLD|NEW]]`) & feedback reviewer

- **Package / code**: `~/gitland/sanskrit-coders/diff_san/vishvAsa/pada_svara` (`pada_svara` / `~/gitland/python_venv/bin/python -m pada_svara`, default port `8765`).
- **Invocations**:
  - `~/gitland/python_venv/bin/pada_svara --dir <path> [-n CONTEXT_LINES] [--port 8765] [--no-browser] [--restart]`
- **Capabilities**:
  - Pairs `विश्वास-प्रस्तुतिः` (US accents `᳓`/`᳙`) and `सर्वाष् टीकाः` / `पद-पाठः (यान्त्रिकः)` blocks (`2`-leaf expanded card header tree, active `विश्वास-प्रस्तुतिः` sidebar highlight).
  - Actions: `Accept`/`Reject`/`Feedback` (`Alt+1`/`Alt+2`/`Alt+3`, `Enter`, `Ctrl+Enter`), per-block **Accept All** (`Alt+Shift+1`), `Ctrl+Z` undo, `Ctrl+R` rescan.
  - Sync: `js_include` prefill sync; scoped `git commit --only` (`Ctrl+A`).
  - Links: `ashtadhyayi.com/sutraani/<a>/<p>/<n>` Pāṇini sūtra links, GoldenDict chips, IntelliJ IDEA & `[V]` VS Code links.

### 4. `edit-core-comm` — Core (`विश्वास-प्रस्तुतिः`) & commentary editor

- **Package / code**: `~/gitland/sanskrit-coders/diff_san/edit_core_comm` (`edit-core-comm` / `~/gitland/python_venv/bin/python -m edit_core_comm`, default port `8774`).
- **Invocations**:
  - `~/gitland/python_venv/bin/edit-core-comm <file-or-dir> [-c COMMENTARY]... [--port 8774] [--no-browser] [--restart]`
- **Capabilities**:
  - Shows `विश्वास-प्रस्तुतिः` and selected commentary blocks (default stacked layout; `Alt+W` toggles side-by-side; drag-reorderable commentary picker).
  - Presents subtree files in a collapsible LCP directory tree (`Ctrl+PgUp`/`PgDn`).
  - Saves edits surgically back into canonical/static/included files, refreshing host `js_include` prefills, with 409 conflict checks.
  - Optional local `hyphene` (`Alt+H`, when the `doc_curation::sanskrit::hyphenator` ONNX model is installed).
  - Find: codepoint-exact (`Ctrl+F`, `Ctrl+G`/`Ctrl+Shift+G` across textareas & headings); `स्|स` virama cursor stepping in Devanagari conjuncts.
  - Links: GoldenDict (`Alt+G`), IntelliJ IDEA / VS Code; launches `local-diff-san` in its dedicated `--app` browser container (`Alt+D`).

### Operations, IDE integrations & gotchas

- **IDE launchers ("Github-san tools")**: JetBrains (`~/gitland/sanskrit-coders/jetbrains_san`) and VS Code / Antigravity / Cursor (`~/gitland/sanskrit-coders/vscode_san`) plugins invoke `local-diff-san` directly from editor context menus.
- **Server lifecycle & hot reload**:
  - All four CLIs reuse an already-running server instance by default; `--restart` kills other running instances of that server first.
  - UI templates and assets reload from disk on browser tab reload (`F5` / Reload button): `pr_review.html`, `local_diff.html`, `edit_core_comm.html`, `diff_viewer.{css,js}`, and the `pada_svara` review GUI `_load_rendered_html()`.
  - Backend changes outside templates/assets require `--restart`.
  - **Reload yourself**: after editing templates/assets or restarting any `diff_san` server, reload and verify the live UI yourself (e.g. via the in-app browser `tools.browser.*` `open`/`reload`/`evaluate` + `tabs.close`, or `chrome-agent` closing the tab after use) instead of asking the user to reload.
- **Static docs & `.gitignore` note**: Regenerate GitHub Pages bundles with `--export-static docs/{local_diff,pull_requests}/index.html`. Global `.gitignore` ignores `local_diff` on bare `git`/`rg` commands, so use `rg -u` and `git add -u` when touching `local_diff/` or `docs/local_diff/`.

## Dyuganga (द्युमत्स्याः) — human-proofreader PR reviews

Reviews of PRs by the paid/volunteer proofreaders on vishvAsa websites. Team: <https://github.com/orgs/vishvAsa/teams/dyumatsyah> (secret team `dyumatsyah`, created 2026-11-26; permission `pull`, no repo list via API — assignments below are from PR history). Maintainer: `vvasuki`. Members and their usual repos (fork `content`/`static_files` → same-named base branch of `vishvAsa/<repo>`):

| Member | Usual repos / work |
|---|---|
| `kishorsharma77` | `vedAH_yajuH`, `rAmAnujIyam` (Divya-prabandham / Tiruvāymoḻi `sarva-prastutiH`), `vedAH_Rk` |
| `Vidyadharbhat` | `rAmAnujIyam` (`tattvam/venkaTa-nAtha-shAkhA/…/rahasya-traya-sAraH/…`) |
| `ShrutiShidhaye` | `purANam_vaiShNavam` (Bhāgavata 10b `sarva-prastutiH`) |
| `mrunaldatar` | `mahAbhAratam` (Anuśāsanaparva 13, `audIchya-pAThaH`; earlier `goraxapura-pAThaH`) |

### Instruction sources (cite these, never the obsolete dyumatsyAH editing URLs)

#### Setup and git workflow

- General setup: <https://vishvasa.github.io/dyumatsyAH/>.
- Its homepage `+आन्तरिकम्` is a stub linking the internal Google Doc and Google Group `dyuganga-antarikam`; the Doc's contents are not verifiable unauthenticated.
- Working setup: <https://vishvasa.github.io/dyumatsyAH/prakriyA/git-workflow/> (local: `~/gitland/vishvAsa/dyumatsyAH/content/prakriyA/git-workflow/`).
- Fork with all branches; work on `content` (or `static_files`).
- **Sync the fork every workday before editing; send the PR the same workday.**
- Online editing via vscode.dev by default.

#### Defect protocol (`5_sUchita-doSha-parihAra-prativachane`)

- Fix + push **first**, then reply per thread stating what changed (e.g. `समाहितम्। "नास्त्य् एव" इति कृतम्।`).
- **Never click "Resolve conversation"** (the maintainer does).
- Always *Submit* pending comments.

#### General editing instructions

Source: `~/gitland/vishvAsa/sanskrit/content/lekhanam/proofreader/` → <https://vishvasa.github.io/sanskrit/lekhanam/proofreader/>.

- Workflow: `यान्त्रिक-शोधनम्` → `मूल-प्रधान-शोधनम्` → `टङ्कित-पाठ-प्रधान-शोधनम्`; never blindly trust AI/OCR output; contribution levels.
- Symbol rules: `।` not `|`, `ः` not `:`, `॰` not `०`.

#### Markdown instructions (`proofreader/markdown/`)

- `Spacing_paragraph-vivekaH`: paragraphs = empty line; 2 trailing spaces inside a paragraph; sentence-break lines ≠ paragraph breaks.
- `Quotes`: long quotation only in `>` blocks with blank lines around; quote-unit continuity; short quotes inline, never backticks.
- `Footnotes`: unique `[^n]` per file; definition at the nearest logical spot; never mid-word.
- **Footnotes exception: for `bhAgavatam`/critical apparatus, both mid-word refs like `गुरु[^m123]र्हरिः` and surrounding span refs like `[^m104]मय्यकामाय[^m104]` are allowed.**
- `Preserving_page_numbers`: `[[123]]`/`[[Pnn]]` only at paragraph breaks — never mid-paragraph/sentence/pada; nudge to the nearest break.
- Also: `Interleaving_commentary`, `figures`, `file_includes`, `math`, `Tables_and_charts`.

#### Punctuation instructions

Source: `~/gitland/vishvAsa/sanskrit/content/lekhanam/punctuation/` → <https://vishvasa.github.io/sanskrit/lekhanam/punctuation/>.

- `pada-separation.md`: no space inside a pada; spaces between padas.
- **Never alter letters when splitting sandhi** (`ह्यस्तु` → `ह्य् अस्तु`, never `हि अस्तु`).
- Compound members joined by `-`, sub-compounds by `--`; a non-compound `-` takes spaces on both sides.
- Exceptions to splitting: ekādeśa sandhi, after the 22 Pāṇinian upasargas (`प्र`..`उप`; **not** non-upasarga prefixes such as `कु-` in `कु-दृष्टिः`), taddhitānta, before pratyaya.
- `whitespace.md`: spacing conventions and rationale.
- Browser hyphenator under `punctuation/hyphenator/`.

#### Understand-or-ask protocol

Source: `proofreader/understand_ask.md`.

- Strive to understand every sentence; doubtful reading → mark `[[??]]` in-file **and** ask with the source image.
- Forum: the dyumatsyAH GitHub Discussions site <https://github.com/vishvAsa/dyumatsyAH/discussions> — the Q&A + announcement board for all proofreaders.
- Q&A category: <https://github.com/vishvAsa/dyumatsyAH/discussions/categories/q-a>; announcements are posted there too; Telegram is obsolete for doubts.
- Proofreaders check it daily before work, with reactions/replies to relevant threads.
- **The pics for `[[??]]`s are usually sent to Discussions** (often linked from the PR thread): when reviewing, check every `[[??]]` in touched files against Discussions/the PR thread and flag missing pics in the draft.
- Maintainer response codes: `s`/`स्` = "typed text correct, remove `[[??]]`"; `??` = keep the doubt / blunder signalled.
- Also in `proofreader/`: `multi-script-proofreading.md` (proofread in two scripts to catch script-specific confusables) and `svara-correction.md` (`[[OLD|NEW]]` accent markup must be fully resolved, leaving only the final reading; skip `js_include` divs).

#### Obsolete links (do not cite)

- Dead dyumatsyAH URLs (fixed 2026-12-13 in both content submodules): `/dyumatsyAH/prakriyA/proofreading/editing`, `…/editing/markdown`, `…/editing/understand_ask`, `…/editing/markdown/Quotes/`.
- Cause: commit `a05c214` ("Move proofreading/editing to sanskrit lekhanam/proofreader", 2026-12-06) moved the pages to the sanskrit repo; the old bare `pada-separation` links now live under `lekhanam/punctuation/pada-separation/`.
- Always cite the sanskrit-site URLs above.

### Auto-Review procedure

Each numbered item below is **one atomic task**: do the steps in order, one at a time; do not merge or skip. Cross-references use the step numbers in the headings.

#### 1. Refresh profiles

1. Call the **Profile update procedure** (below) for every earlier-reviewed PR whose comments vvasuki has since approved/posted but that is not yet recorded in the contributor and team profiles.
2. Never record unapproved findings (approval gate, step 9).

#### 2. Find the open PRs

1. List recent GitHub notification mails (`notifications@github.com`, via `curation_utils.google.gmail`) — quick pointer only.
2. Cross-check authoritatively: `gh search prs --owner vishvAsa --state open --author <member>` (or `pull_requests_san --owner vishvAsa`).
3. Per PR, note what vvasuki already reviewed/commented (reviews, inline comments, issue comments); do not duplicate settled threads.
4. **Merged PRs on request**: even an already-merged PR is liable to be reviewed (and receive inline/follow-up comments) when specially requested.

#### 3. Sweep old threads of every author with a new PR

Do this every autoreview round. Workers are directed to answer old threads before starting fresh work.

1. List the author's prior PRs (merged or open): `gh search prs --owner vishvAsa --author <member> --commenter vvasuki`.
2. For each PR, fetch `reviewThreads` and `comments` via GraphQL.
3. Collect unresolved review threads whose last comment is vvasuki's.
4. Collect trailing PR comments by vvasuki with no contributor reply.
5. Exclude pure approvals such as `साधु`.
6. Re-check each collected thread right before posting: skip it if the contributor has replied since, or if an agent reminder is already the last comment.
7. Write one short reminder per unanswered thread, prefixed per step 10, item 3.
8. **Post the reminders directly** (no approval needed). Review thread: reply in the thread (`POST repos/:o/:r/pulls/:n/comments` with `in_reply_to`). Trailing PR comment: reply as an issue comment (`POST repos/:o/:r/issues/:n/comments`).
9. Note links to these threads for the pending review of the new PR.

#### 4. Summarize new threads in dyumatsyAH Discussions

Board: <https://github.com/vishvAsa/dyumatsyAH/discussions>.

1. Fetch discussions created or updated since the previous autoreview round (default: last 7 days) via GraphQL `repository(owner:"vishvAsa",name:"dyumatsyAH"){discussions(first:30,orderBy:{field:UPDATED_AT,direction:DESC}){nodes{number title url category{name} author{login} createdAt updatedAt answer{id} comments(last:5){nodes{author{login} createdAt body}}}}}`.
2. Per thread, write one line: link, category, author, the question/announcement in a few words, and its state (answered / awaiting a maintainer answer / contributor-only).
3. Flag threads that wait on vvasuki, and doubts (`[[??]]` pics) belonging to PRs under review.
4. Include the summary in the chat notification (step 11); post nothing there unless asked.

#### 5. Get the diff and head files

1. `gh pr diff <n> --repo <owner/repo>` for the diff.
2. Fetch the head version of each touched file at `headRefOid` (raw.githubusercontent from the fork) for exact line numbers.
3. Before finalizing or submitting an existing draft, re-check commits pushed to `headRefOid` since the draft was created.

#### 6. Run systematic checks

Use `doc-curation proofread-check` (`doc_curation::sanskrit::proofread_check`) on every touched file, before reading prose. One check per task:

1. Footnote labels: duplicate `[^n]:` definitions, dangling refs, unused definitions, refs paired to the wrong definition after renumbering.
2. `[[P…]]` page/leaf markers: sequence, duplicates across files, out-of-order, mid-sentence placement, deleted/renumbered markers.
3. Unresolved `[[OLD|NEW]]` or stray `[[??]]` left in touched commentary blocks.
4. For every `[[??]]` in touched files: whether its source picture exists on <https://github.com/vishvAsa/dyumatsyAH/discussions> or is linked in the PR thread (missing picture = draft finding).
5. Changes made inside `<div class="js_include" ...>...</div>` blocks instead of the included canonical files (`find_js_include_edits`).
6. OCR junk lines (lone `""`, `A`, `HODAI` — except triple `""` used intentionally by `Vidyadharbhat` as an "only proofread until here" bookmark; see his profile).
7. Deletions/moves of lines or blocks versus base.
8. Scope findings to the lines and commentary `<details>` block(s) the PR actually edits — never flag untouched `[[OLD|NEW]]` or `(यान्त्रिक-पाठः)` inside sibling commentaries (`व्याख्यानान्तरम्`).

#### 7. Judge against the rules

1. Read the instruction sources above and the **General errors** + **Agent review mistakes & calibration notes** sections of the team profile (`~/gitland/vishvAsa/dyumatsyAH/content/prakriyA/profiles/_index.md`; site: <https://vishvasa.github.io/dyumatsyAH/prakriyA/profiles/#general-errors-all-contributors>).
2. Read the contributor's own profile page — both `Mistakes` and `Agent review mistakes & calibration notes` (links below) — so known false positives are not repeated.
3. Confident findings are internal: format-rule violations, duplicated/garbled text, suggestion markup resolved to the wrong side or to neither, footnote/page-marker breakage, deletions and reordering visible in the diff.
4. Doubtful readings or unusual print-like punctuation (e.g. `!।`) cannot be confirmed without the source scan: phrase as "verify against the source image; if not certain, mark `[[??]]` and attach the image" — never invent a scan reading or assert a literal print quirk as a typo.
5. **Account for boundary sandhi (including *anunāsika* sandhi)**: before flagging a word ending (e.g. `निहतत्वान् नेट्` ← `निहतत्वात् + नेट्`, Pāṇini 8.4.45) as a typo or trusting `[[OLD|NEW]]`, check the *following word* — *pada-separation* preserves sandhi-altered letters (`निहतत्वान्नेट्` → `निहतत्वान् नेट्`).
6. **Check grammatical synonyms**: verify technical terms (e.g. `निहत` = *anudātta*, so `निहतत्वात्` = *anudāttet-tvāt*) before rejecting them in favor of a machine `[[OLD|NEW]]` gloss (`[[निहतत्वान्|अनिदित्वात्/अनिट्त्वात्]]`).
7. **Only the 22 Pāṇinian *prādi* upasargas disallow hyphens**: `प्र, परा, अप, सम्, अनु, अव, निस्, निर्, दुस्, दुर्, वि, आङ्, नि, अधि, अपि, अति, सु, उत्, अभि, प्रति, परि, उप`. Never flag `कु-` (e.g. `कु-दृष्टिः`, `कुगतिप्रादयः`) or other non-upasarga compound members as upasarga hyphen errors.

#### 8. Draft the findings

1. Order by severity, each with `file:line`.
2. **One line per inline comment (never bundle multiple lines)**: anchor a separate inline comment directly on each distinct in-diff line/location instead of grouping multiple lines (`:293`, `:297`, `:144`) or files into one numbered comment.
3. Apply the maintainer's standing demand where relevant: fix **everywhere** (सर्वत्र), not only at flagged spots.
4. Do **not** append `मद्-अनुज्ञाम् प्रतीक्षताम्` by default — only where vvasuki explicitly demanded permission-gating for that contributor/PR.
5. **Quote clearly (3+ words) & state concrete fixes**: when locating a passage, always quote **at least 3 words** (never a clipped fragment like `...हागॆ`); explain formatting fixes concretely (with an example or doc link rather than bare jargon like `0-space`).

#### 9. Approval gate (mandatory)

1. Post nothing publicly — no submitted review, inline comment or follow-up — until vvasuki explicitly approves in chat.
2. Exception: old-thread reminders (step 3, item 8) are posted directly.
3. Update no profile page until approval.

#### 10. Insert the draft (pending) review

1. One unsubmitted GitHub pending review per outstanding PR: `POST .../pulls/:n/reviews` **omitting `event`** (editable via `PUT .../reviews/:id`, `DELETE .../pulls/comments/:id`) so vvasuki can inspect it on `/changes`.
2. **Inline-only**: every finding is an inline comment anchored on an in-diff head line (`line` + `side:"RIGHT"`); for findings about untouched/unanchorable lines, anchor a short comment on the nearest in-diff line.
3. Prefix **every** comment (inline comment and old-thread reminder) with `{<MODEL_NAME> ← विश्वासादेशेन}`, using **your actual active underlying LLM model name** from this session's system prompt/runtime (never the harness name; **never copy an example or another session's model name**; e.g. `{Gemini 4 Hydrogen ← विश्वासादेशेन}` only when running Gemini 4 Hydrogen).
4. Review body: empty (or the one-line prefix only) — never a lengthy non-inline summary.
5. Reminders on old threads: short, one thread each.
6. Whenever posting reviews (draft or submitted), refresh any open `pull_requests_san` (`pr-san`) page (`POST http://127.0.0.1:8770/api/refresh` with `{"owner":"vishvAsa","state":"pend_comm","broadcast":true}` if running, plus reload any open `pr-san` browser tab).

#### 11. Notify in chat

1. Per PR: link to `/changes`, review id, inline count, headline findings.
2. List the old-thread reminders posted (links).
3. Add the Discussions summary (step 4).
4. Say what is awaiting approval.

#### 12. After approval

1. Submit/post exactly as approved: one `COMMENT` review per PR.
2. Refresh any open `pull_requests_san` (`pr-san`) page per step 10, item 6.
3. Do not merge, close, approve, or resolve threads unless the user asks.
4. Run the Profile update procedure for each reviewed contributor and the team profile.

#### 13. Corrections to posted comments (when needed)

1. If any part of a posted agent comment turns out mistaken (e.g. the maintainer says the flagged change is actually expected), strike the mistaken part through with `~~...~~` **in the original comment** (edit it) and add a one-line correction note.
2. Inline comments: edit via the API.
3. Review bodies: GitHub's API cannot edit them (`PATCH .../pulls/:n/reviews/:id` returns 404); use the web UI steps below.
4. Connect: `pw.chromium.connect_over_cdp("http://127.0.0.1:9222")` (profile `~/.config/google-chrome-agent`, logged in as `vvasuki`; the in-app browser is NOT logged into GitHub — do not use it; mechanics: `browser` skill's agent-driven Chrome section).
5. Open the PR; in `#pullrequestreview-<id>.timeline-comment-group` click *Show options* (`summary.timeline-comment-action`) → *Edit* (`button.js-comment-edit-button`).
6. Fill the `pull_request_review[body]` textarea with the corrected (struck-through) text → *Update comment*.
7. Verify via `gh api .../pulls/:n/reviews`.
8. Fallback if the UI edit is unavailable: post a follow-up comment quoting the mistaken part struck through (as for the withdrawn citation point on #513, 2026-12-13).

#### 14. Velocity/context (as of 2026-12-13)

- ~20 proofreader PRs merged 2026-12-04→12-12, all merged by vvasuki.
- Only ~40% carried inline review comments, so absence of comment ≠ checked.
- Titles are usually bare locus numbers/slugs (Kishor, Shruti, Mrunal) or uniformly `Content` (Vidyadhar) — do not nitpick titles.

### General errors

The list of general errors (maintainer complaints collated from PR comments) lives **only** in the team profile.

- File: `~/gitland/vishvAsa/dyumatsyAH/content/prakriyA/profiles/_index.md`, section "General errors (all contributors)" (site: <https://vishvasa.github.io/dyumatsyAH/prakriyA/profiles/#general-errors-all-contributors>).
- Read it there when reviewing; add/edit entries there (Profile update procedure). Never copy it into this skill.

### Contributor profiles (canonical — individual pages on the dyumatsyAH site)

Per-contributor mistake profiles live as individual pages under `~/gitland/vishvAsa/dyumatsyAH/content/prakriyA/profiles/` (site: <https://vishvasa.github.io/dyumatsyAH/prakriyA/profiles/>), **not** in this skill. Link to them when reviewing; do not duplicate their contents here.

#### Current team `dyumatsyah`

- [kishorsharma77](https://vishvasa.github.io/dyumatsyAH/prakriyA/profiles/kishorsharma77/) — bulk/regex over-correction, proceeding without permission, footnote/page-marker renumbering breakage (#513); scripture-citation renumbering is expected work, do not flag.
- [Vidyadharbhat](https://vishvasa.github.io/dyumatsyAH/prakriyA/profiles/Vidyadharbhat/) — line deletions / VSCode-only checking, doubtful readings without `?`+image, `[[OLD|NEW]]` resolved wrong, Tamil `ṉ` loss (#514).
- [ShrutiShidhaye](https://vishvasa.github.io/dyumatsyAH/prakriyA/profiles/ShrutiShidhaye/) — sync loss overwriting maintainer edits (signature fault), `[[??]]` without image/Discussions link, additions beyond mūla.
- [mrunaldatar](https://vishvasa.github.io/dyumatsyAH/prakriyA/profiles/mrunaldatar/) — recurrent sandhi/space faults across PRs and recensions, blind yantra copying; #196 reviewed clean and merged 2026-12-13.

#### Past contributors (more than 4 PRs across vishvAsa sites; full set as of 2026-12-13)

- [joshi1004](https://vishvasa.github.io/dyumatsyAH/prakriyA/profiles/joshi1004/) (mahAbhAratam/rAmAnujIyam/rAmAyaNam, to 2026-09)
- [surekhasamskrit](https://vishvasa.github.io/dyumatsyAH/prakriyA/profiles/surekhasamskrit/) (vedAH_yajuH/vedAH_Rk/sanskrit, to 2026-11)
- [veeravijaya](https://vishvasa.github.io/dyumatsyAH/prakriyA/profiles/veeravijaya/) (rAmAnujIyam/mahAbhAratam, 2026)
- [Veerasimha](https://vishvasa.github.io/dyumatsyAH/prakriyA/profiles/Veerasimha/) (devaH/vedAH_yajuH/vedAH, to 2026-01)
- [shruthivis](https://vishvasa.github.io/dyumatsyAH/prakriyA/profiles/shruthivis/) (rAmAyaNam, 2026-10–12; resolve-thread and variant-reading doctrine)
- [rigvedi0208-collab](https://vishvasa.github.io/dyumatsyAH/prakriyA/profiles/rigvedi0208-collab/) (rAmAnujIyam, 2026-06–09)

### Profile update procedure

Run this **every time an LLM review is ordered** (including the agent reviews in the Auto-Review procedure). Each step is one atomic task, in order.

#### P1. Precondition

- Only after vvasuki has approved/posted the review comments (Auto-Review step 9); until then notify in chat only and change neither GitHub nor any profile.

#### P2. Re-fetch the PR's comments

1. vvasuki may have manually edited or deleted agent inline comments (as on #513, 2026-12-13: 1 deleted, 2 replaced with his own).
2. Never record a withdrawn/deleted agent finding as a contributor mistake; strike such examples through in the profile row and note the manual edit.

#### P3. Update the contributor's profile page (`profiles/<login>.md`)

1. Prepend a row per new mistake (date, PR link, short evidence quote).
2. Merge duplicates into the existing row — one row per mistake; bump its date to the most recent occurrence.
3. Keep rows recent-first and update the "Last updated" line.
4. Update `Agent review mistakes & calibration notes` whenever contributor replies or maintainer edits reveal an agent false positive or calibration rule.

#### P4. Update the overall team error profile (`~/gitland/vishvAsa/dyumatsyAH/content/prakriyA/profiles/_index.md`)

1. Mistakes table (same style as the individual pages): one row per mistake type aggregated across all contributors, recent-first; add date, PR links, contributor names, short evidence; merge duplicates; bump dates.
2. **General errors section** (the single canonical copy; the skill only refers to it): add any new recurring cross-contributor fault, or add evidence/PR refs to an existing one.
3. **Agent review mistakes & calibration notes**: record cross-contributor calibration rules (linking to individual pages).
4. Update its "Last updated" lines and keep its contributor link list current.

#### P5. New profile pages

1. Create `profiles/<login>.md` whenever a contributor crosses more than 4 PRs across vishvAsa sites.
2. Add it to the link list in `profiles/_index.md` and to the lists under "Contributor profiles" above.

#### P6. Commit and push

1. Commit only the touched profile paths in the dyumatsyAH `content` submodule (`git commit --only -- <paths>`; leave unrelated dirty files alone) and push.
2. Bump the `content` pointer in the outer dyumatsyAH repo and push.

### Worker management (clocking)

Workers clock in via the dyumatsyAH Shift Clock (<https://vishvasa.github.io/dyumatsyAH/clocking/clock/>).

- Backed by the private Dyuganga spreadsheet <https://docs.google.com/spreadsheets/d/1QxaP2bOIECnTphgmYgjxlD1tVyZA1zbHJKx4b78VKl0/edit>; setup: `~/gitland/vishvAsa/dyumatsyAH/content/clocking/clock-setup.md`.
- The **Personnel** sheet has a `Daily Max` (or `Max hours`) column per worker, in hours.
- Empty cell = no daily limit; a positive value caps that day's hours (enforced at shift start only).

#### Attention lever — `Daily Max = 0`

- Setting a worker's Daily Max cell to explicit `0` means they cannot clock in at all; pressing Start shows the refusal `You can't start any shift today. Contact admin for details.` — i.e. they are directed to contact vvasuki.
- This is sometimes necessary to draw a worker's attention (e.g. unanswered old PR threads, absences without notice).

#### Only when specially requested

- Never set Daily Max to 0 proactively or as a routine sanction — only when vvasuki specially requests it for a named worker.
- Restore the cell (empty or the agreed daily hours) only when asked to, once the worker has made contact / the reason is resolved.
- The sheet edit follows the same approval discipline as posting comments: confirm the exact worker/cell change in chat before applying, unless the special request already names them.

#### Sheets API details (use the API first, not the Sheets UI)

- Google Sheets API v4 on spreadsheet `1QxaP2bOIECnTphgmYgjxlD1tVyZA1zbHJKx4b78VKl0`, tab `Personnel`.
- Credentials and Sheets API auth snippet (`drive`-scoped token, `from_authorized_user_file` without extra `scopes`): use the `keys` skill in `~/gitland/python_venv/bin/python`.
- Never print/log credentials or `pw` values — at most pw-set booleans.

#### Setting or restoring the value

1. `values().get` on `Personnel!A1:Z40` (or wider).
2. Find the Daily Max column by header: normalized header containing `daily`+`max`, or `max`+`hour`/`day`. Here the header is literally `daily-max` (column J as of 2026-12-13); do not hardcode the letter.
3. Find the worker's row by `Name`.
4. **Set the value only on row(s) with a non-empty `pw`**: only pw rows appear in the clock login dropdown; leave duplicate no-pw rows untouched (e.g. ShrutiShidhaye has an active row 7 with pw and a disabled duplicate row 8 without; block only row 7).
5. Write with `values().update(range="Personnel!<col><row>", valueInputOption="RAW", body={"values": [[0]]})`.
6. Re-read the cell to verify (displays `0.00`).
7. To restore: update with `[[""]]` (empty = no limit) or the agreed hours, and verify likewise.
