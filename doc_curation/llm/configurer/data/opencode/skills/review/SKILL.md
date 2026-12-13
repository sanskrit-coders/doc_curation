---
name: review
description: Reviews code and Sanskrit text diffs for correctness, modularity, and regressions, documents/invokes the diff_san review and editor tools (local-diff-san, pull_requests_san, pada_svara, edit-core-comm), and reviews dyuganga human-proofreader PRs (team dyumatsyah) on vishvAsa websites. Use when a diff, PR, Vedic accent review, core/commentary editing, proofreader PR, or set of edits needs review, verification, or diff tooling before merging or handing off.
---

Review the current changes. List findings in severity order with file and line references.

## Code review rules

- **Interactive UI consistency**: any web UI in the diff must follow the website skill's UI conventions section (lookup-page pattern language, comboboxes over native dropdowns, shareable-URL views with prefilled forms and auto-loaded defaults, graceful degradation) and keep the shared keyboard shortcuts intact (`Ctrl+F`/`Ctrl+G` find, `Esc` clear, `Enter` confirm, `Alt+W` view toggle, `Alt+D` open in local-diff-san). Flag deviations and rebound reserved keys.
- **Function size**: Functions should not be too big — severity increases every 100 lines. Split into smaller functions.
- **Module size**: Modules should not be too big — severity increases every 10 functions. Convert into a package with multiple modules.
- **Data externalization**: Any significantly large data should be externalized into TOML files and such.
- **Cross-package dependencies & sister-repo release discipline**:
  - When changes depend on newly added or modified code in a sister repository (`curation_utils`, `chandas`), verify that the sister repo's `version` in `pyproject.toml` (and `Cargo.toml` for Rust crates) has been bumped, its CI has passed, and the new package version has been published to PyPI (`curl -s https://pypi.org/pypi/<package>/json | jq .info.version`).
  - Bump the minimum required version in `requirements.txt` (e.g. `curation_utils>=0.2.12`). Never commit/push consumer changes that rely on unreleased sister-package APIs while pinning an older release.
- **Optional extras isolation**:
  - Heavy or optional packages listed in `extras.txt` (e.g. `pypdf`, `scipy`, `google-api-python-client`, `google_auth_oauthlib`, `google-genai`, `pymupdf`, `cv2`, `kraken`) must **never** be imported at module top-level.
  - Import them lazily inside the specific functions/methods that use them, ensuring that importing any module under a clean base environment does not fail with `ModuleNotFoundError`.
  - Run `tests/optional_deps_test.py` (which sweeps all modules in the repo (`doc_curation` or `md_curation`), `pytest --collect-only`, `__init__.py` structure, syntax, and `package_data`), and run `scripts/verify_clean_ci.py` when packaging/dependencies change.
- **Test environment isolation**:
  - Tests must never assume local-only resources (e.g. `~/gitland/...` checkouts, `vidyut.kosha` FST data, local LLM/ONNX weights).
  - Any test that depends on local data or optional packages must be guarded with `@pytest.mark.skipif(...)` (e.g. `needs_local_data`, `@needs_vidyut_kosha`) or `pytest.importorskip(...)`.

## Sanskrit & code diff tools (`~/gitland/sanskrit-coders/diff_san`)

Tools are installed editable in `~/gitland/python_venv/bin/` (web bundles live at `https://sanskrit-coders.github.io/diff_san/`).

### 1. `local-diff-san` — Local file, directory & Git revision diff GUI

- **Package / code**: `~/gitland/sanskrit-coders/diff_san/local_diff` (`local-diff-san` / `~/gitland/python_venv/bin/python -m local_diff_san`, default port `8772`).
- **Invocations**:
  - `~/gitland/python_venv/bin/local-diff-san` — changed files in current repo vs `HEAD`
  - `~/gitland/python_venv/bin/local-diff-san <file-or-dir> [--rev HEAD~1]`
  - `~/gitland/python_venv/bin/local-diff-san <left.md> <right.md>` (add `--head` to compare both paths against `--rev` instead)
  - Flags: `--rev REV`, `--head`, `--port PORT`, `--no-browser`, `--restart`, `--export-static docs/local_diff/index.html`
- **Capabilities**: Default Single-pane inline word flow (toggleable to 2-pane LHS/RHS), `Word` / `Char (\X)` (`Alt+W`, keeping combining Vedic accent marks such as `U+1CD3` `᳓` attached) / `Codept` modes, Unicode normalization (`NFC`/`NFD`/`NFKC`/`NFKD`), `No punct`, Sandhi diff highlighting (`Alt+Shift+↑`/`↓`), `Tab`/`Shift+Tab` diff stepping, `Ctrl+Space` **"Checked until here"** marker, inline Row 3 codepoint-exact Find (`Ctrl+F`, `Ctrl+G`/`Ctrl+Shift+G`, `Esc` clears), `Tiro Devanagari Sanskrit` typography, scoped `git commit --only` & push (`Ctrl+A` selects all dirty files, reloads to 0 changed files after commit+push), GoldenDict (`📖 GD`), IntelliJ IDEA `--line` links, and browser `localStorage` location persistence.

### 2. `pull_requests_san` — Multi-repo / single-repo GitHub PR reviewer

- **Package / code**: `~/gitland/sanskrit-coders/diff_san/pull_requests` (`pull_requests_san` / `~/gitland/python_venv/bin/python -m pull_requests_san`, default port `8770`).
- **Invocations**:
  - `~/gitland/python_venv/bin/pull_requests_san [--owner vishvAsa] [--state pend_comm|open|merged|all] [--repo REPO] [--local-org-dir DIR]`
  - Flags: `--token TOKEN`, `--port PORT`, `--no-browser`, `--restart`, `--export-static docs/pull_requests/index.html`
- **Capabilities**: Same Sanskrit diff engine + GitHub PR review workflow (`Pend+Comm` default filter; `Alt+O`/`Alt+C`/`Alt+M`/`Alt+L`), `Alt+S` resolve/unresolve selected thread & `Alt+Shift+S` reply, `Ctrl+D`/`Ctrl+Shift+D` (`Alt+D`/`Alt+Shift+D` unresolved) comment navigation, `Ctrl+Click` / line-range draft comments, 3-way merge conflict diffs, `Alt+B` open PR in browser, `Alt+Shift+M` merge, `Alt+Shift+C` close/reopen, inline Row 3 Find (`Ctrl+F`), and browser `localStorage` location persistence.

### 3. `pada_svara` — Vedic accent (`[[OLD|NEW]]`) & feedback reviewer

- **Package / code**: `~/gitland/sanskrit-coders/diff_san/vishvAsa/pada_svara` (`pada_svara` / `~/gitland/python_venv/bin/python -m pada_svara`, default port `8765`).
- **Invocations**:
  - `~/gitland/python_venv/bin/pada_svara --dir <path> [-n CONTEXT_LINES] [--port 8765] [--no-browser] [--restart]`
- **Capabilities**: Pairs `विश्वास-प्रस्तुतिः` (US accents `᳓`/`᳙`) and `सर्वाष् टीकाः` / `पद-पाठः (यान्त्रिकः)` blocks (`2`-leaf expanded card header tree, active `विश्वास-प्रस्तुतिः` sidebar highlight), `Accept`/`Reject`/`Feedback` (`Alt+1`/`Alt+2`/`Alt+3`, `Enter`, `Ctrl+Enter`), per-block **Accept All** (`Alt+Shift+1`), `Ctrl+Z` undo, `Ctrl+R` rescan, `js_include` prefill sync, `ashtadhyayi.com/sutraani/<a>/<p>/<n>` Pāṇini sūtra links, GoldenDict chips, IntelliJ IDEA & `[V]` VS Code links, and scoped `git commit --only` (`Ctrl+A`).

### 4. `edit-core-comm` — Core (`विश्वास-प्रस्तुतिः`) & commentary editor

- **Package / code**: `~/gitland/sanskrit-coders/diff_san/edit_core_comm` (`edit-core-comm` / `~/gitland/python_venv/bin/python -m edit_core_comm`, default port `8774`).
- **Invocations**:
  - `~/gitland/python_venv/bin/edit-core-comm <file-or-dir> [-c COMMENTARY]... [--port 8774] [--no-browser] [--restart]`
- **Capabilities**: Shows `विश्वास-प्रस्तुतिः` and selected commentary blocks (default stacked layout toggleable via `Alt+W` to side-by-side, drag-reorderable commentary picker), presents subtree files in a collapsible LCP directory tree (`Ctrl+PgUp`/`PgDn`), saves edits surgically back into canonical/static/included files while refreshing host `js_include` prefills and 409 conflict checks, optionally runs local `hyphene` (`Alt+H`, when `doc_curation.sanskrit.hyphenator` ONNX model is installed), supports codepoint-exact Find (`Ctrl+F`, `Ctrl+G`/`Ctrl+Shift+G` across textareas & headings) and `स्|स` virama cursor stepping in Devanagari conjuncts, GoldenDict (`Alt+G`), IntelliJ IDEA / VS Code links, and launches `local-diff-san` in its dedicated `--app` browser container (`Alt+D`).

### Operations, IDE integrations & gotchas

- **IDE launchers ("Github-san tools")**: JetBrains (`~/gitland/sanskrit-coders/jetbrains_san`) and VS Code / Antigravity / Cursor (`~/gitland/sanskrit-coders/vscode_san`) plugins invoke `local-diff-san` directly from editor context menus.
- **Server lifecycle & hot reload**: All four CLIs reuse an already-running server instance by default (passing `--restart` kills other running instances of that server first). UI templates and assets (`pr_review.html`, `local_diff.html`, `edit_core_comm.html`, `diff_viewer.{css,js}`, and `pada_svara/review_gui.py` `_load_rendered_html()`) reload dynamically from disk on browser tab reload (`F5` / Reload button) — only Python backend changes outside templates/assets require `--restart`.
- **Static docs & `.gitignore` note**: Regenerate GitHub Pages bundles with `--export-static docs/{local_diff,pull_requests}/index.html`. Global `.gitignore` ignores `local_diff` on bare `git`/`rg` commands, so use `rg -u` and `git add -u` when touching `local_diff/` or `docs/local_diff/`.

## Dyuganga (द्युमत्स्याः) — human-proofreader PR reviews

Reviews of PRs by the paid/volunteer proofreaders on vishvAsa websites. Team: <https://github.com/orgs/vishvAsa/teams/dyumatsyah> (secret team `dyumatsyah`, created 2026-11-26; permission `pull`, no repo list via API — assignments below are from PR history). Maintainer: `vvasuki`. Members and their usual repos (fork `content`/`static_files` → same-named base branch of `vishvAsa/<repo>`):

| Member | Usual repos / work |
|---|---|
| `kishorsharma77` | `vedAH_yajuH`, `rAmAnujIyam` (Divya-prabandham / Tiruvāymoḻi `sarva-prastutiH`), `vedAH_Rk` |
| `Vidyadharbhat` | `rAmAnujIyam` (`tattvam/venkaTa-nAtha-shAkhA/…/rahasya-traya-sAraH/…`) |
| `ShrutiShidhaye` | `purANam_vaiShNavam` (Bhāgavata 10b `sarva-prastutiH`) |
| `mrunaldatar` | `mahAbhAratam` (Anuśāsanaparva 13, `audIchya-pAThaH`; earlier `goraxapura-pAThaH`) |

### Setup and instruction sources (cite these, never the obsolete dyumatsyAH editing URLs)

- **General setup**: <https://vishvasa.github.io/dyumatsyAH/> (homepage `+आन्तरिकम्` is a stub linking the internal Google Doc and Google Group `dyuganga-antarikam`; contents of the Doc are not verifiable unauthenticated). Working setup: <https://vishvasa.github.io/dyumatsyAH/prakriyA/git-workflow/> (local: `~/gitland/vishvAsa/dyumatsyAH/content/prakriyA/git-workflow/`) — fork with all branches, work on `content` (or `static_files`), **sync fork every workday before editing, send the PR the same workday**, online editing via vscode.dev by default; defect protocol `5_sUchita-doSha-parihAra-prativachane`: fix + push **first**, then reply per thread stating what changed (e.g. `समाहितम्। "नास्त्य् एव" इति कृतम्।`), **never click "Resolve conversation"** (maintainer does), always *Submit* pending comments.
- **General editing instructions**: `~/gitland/vishvAsa/sanskrit/content/lekhanam/proofreader/` → <https://vishvasa.github.io/sanskrit/lekhanam/proofreader/> (workflow `यान्त्रिक-शोधनम्` → `मूल-प्रधान-शोधनम्` → `टङ्कित-पाठ-प्रधान-शोधनम्`, never blindly trust AI/OCR output; contribution levels; symbol rules `।` not `|`, `ः` not `:`, `॰` not `०`). Markdown sub-instructions in its `markdown/` subdir: `Spacing_paragraph-vivekaH` (paragraphs = empty line, 2 trailing spaces inside a paragraph, sentence-break lines ≠ paragraph breaks), `Quotes` (long quotation only in `>` blocks with blank lines around, quote-unit continuity, short quotes inline never backticks), `Footnotes` (unique `[^n]` per file, definition at nearest logical spot, never mid-word), `Interleaving_commentary`, `Preserving_page_numbers` (`[[123]]`/`[[Pnn]]` only at paragraph breaks — never mid-paragraph/sentence/pada, nudge to nearest break), `figures`, `file_includes`, `math`, `Tables_and_charts`.
- **Punctuation instructions**: `~/gitland/vishvAsa/sanskrit/content/lekhanam/punctuation/` → <https://vishvasa.github.io/sanskrit/lekhanam/punctuation/> — `pada-separation.md` (no space inside a pada; spaces between padas; **never alter letters when splitting sandhi** (`ह्यस्तु` → `ह्य् अस्तु`, never `हि अस्तु`); compound members joined by `-`, sub-compounds by `--`; exceptions: ekādeśa sandhi, after upasargas, taddhitānta, before pratyaya; non-compound `-` takes spaces on both sides) and `whitespace.md` (spacing conventions and rationale), plus the browser hyphenator under `punctuation/hyphenator/`.
- **Understand-or-ask protocol**: `proofreader/understand_ask.md` — strive to understand every sentence; doubtful reading → mark `[[??]]` in-file **and** ask with the source image; current forum is the dyumatsyAH GitHub Discussions site <https://github.com/vishvAsa/dyumatsyAH/discussions> — the Q&A + announcement board for all proofreaders (Q&A category: <https://github.com/vishvAsa/dyumatsyAH/discussions/categories/q-a>; announcements are posted there too; Telegram is obsolete for doubts), checked daily before work, with reactions/replies to relevant threads; maintainer response codes `s`/`स्` = "typed text correct, remove `[[??]]`", `??` = keep the doubt / blunder signalled. Also `multi-script-proofreading.md` (proofread in two scripts to catch script-specific confusables) and `svara-correction.md` (`[[OLD|NEW]]` accent markup must be fully resolved, leaving only the final reading; skip `js_include` divs).
- **Obsolete links (do not cite; fixed 2026-12-13 in both content submodules)**: the dyumatsyAH URLs `/dyumatsyAH/prakriyA/proofreading/editing`, `…/editing/markdown`, `…/editing/understand_ask`, `…/editing/markdown/Quotes/` have 404'd since commit `a05c214` ("Move proofreading/editing to sanskrit lekhanam/proofreader", 2026-12-06) moved the pages to the sanskrit repo; likewise the old bare `pada-separation` links from proofreader pages (now under `lekhanam/punctuation/pada-separation/`). Always cite the sanskrit-site URLs above.

### Review procedure

1. **Find the open PRs**: easiest from recent Gmail GitHub notifications (`notifications@github.com`, via `curation_utils.google.gmail`), cross-checked/authoritative via `gh search prs --owner vishvAsa --state open --author <member>` (or `pull_requests_san --owner vishvAsa`). Note which PRs vvasuki already reviewed/commented (reviews, inline comments, issue comments) — do not duplicate settled threads.
2. **Get the diff and head files**: `gh pr diff <n> --repo <owner/repo>`; fetch head versions at `headRefOid` (raw.githubusercontent from the fork) for exact line numbers. Run systematic checks on every touched file before reading prose: footnote labels (duplicate `[^n]:` definitions, dangling refs, refs paired to the wrong definition after renumbering), `[[P…]]` page/leaf markers (sequence, duplicates across files, out-of-order, mid-sentence placement, deleted/renumbered markers), unresolved `[[OLD|NEW]]` or stray `[[??]]` left in touched regions, OCR junk lines (e.g. lone `""`, `A`, `HODAI`), deletions/moves of lines or blocks vs base.
3. **Judge against the instruction sources above**, plus the general-error list below. Without the source scan you cannot confirm a doubtful reading: phrase such findings as "verify against the source image; if not certain, mark `[[??]]` and attach the image" — never invent a scan reading. Confident findings are internal: format-rule violations, duplicated/garbled text, suggestion markup resolved to the wrong side or to neither, footnote/page-marker breakage, deletions and reordering visible in the diff.
4. **Commenting**: submit one `COMMENT` review per PR (do not merge, close, approve, or resolve threads unless the user asks). Findings in severity order with `file:line` references; group a recurring fault once (representative line + list of all locations) instead of commenting per instance. **Every comment body — review body and each inline comment — must be prefixed with `{<MODEL_NAME> ← विश्वासादेशेन}`**, using the actual underlying LLM model name (never the harness name), e.g. `{Muse Ember 1.1 Free ← विश्वासादेशेन}`. Mirror the maintainer's standing demands where relevant: fix **everywhere** (सर्वत्र), not only at flagged spots, and await vvasuki's permission (मद्-अनुज्ञा) before continuing work / sending the next PR. **Corrections to posted comments**: if any part of a posted agent comment turns out mistaken (e.g. the maintainer says the flagged change is actually expected), do not leave it standing unmarked — strike the mistaken part through with `~~...~~` **in the original comment** (edit that comment) so contributors/readers are not confused, and add a one-line correction note. GitHub's API cannot edit pull-request *review* bodies (`PATCH .../pulls/:n/reviews/:id` returns 404; web-UI only), so for review bodies post/edit a follow-up comment quoting the mistaken part struck through (as done for the withdrawn citation point on #513, 2026-12-13).
5. **Velocity/context (as of 2026-12-13)**: ~20 proofreader PRs merged 2026-12-04→12-12, all merged by vvasuki; only ~40% carried inline review comments (several merged with none), so absence of comment ≠ checked. Titles are usually bare locus numbers/slugs (Kishor, Shruti, Mrunal) or uniformly `Content` (Vidyadhar) — do not nitpick titles.

### General errors (all contributors; maintainer complaints collated from PR comments)

- **Continuing without permission**: after correction requests, the contributor keeps working/sends more PRs instead of fixing, reporting, and awaiting vvasuki's permission (`मद्-अनुज्ञाम् प्रतीक्षताम्` — Kishor #511/#504, Vidyadhar #509, Shruti #361, Mrunal #192).
- **Fixing only the flagged spot**: maintainer repeatedly clarifies सर्वत्र means *also* everywhere else similar, and demands a full re-check + report (`एवम् अन्यत्रापि`, Mrunal #192, Kishor #511, Shruti #361/#369).
- **No sync before editing → maintainer edits overwritten / lines lost**: edits are based on a stale fork, deleting vvasuki's committed corrections (Shruti #351/#360; Vidyadhar #509 `मत्कृतपरिष्कारालाभेन`). Audit must be on GitHub **Files changed**, not VSCode alone (Vidyadhar #509/#505).
- **Doubt-protocol failures**: `[[??]]`/`?` without a source image actually visible in the PR thread; doubt not posted/linked in the dyumatsyAH Discussions Q&A (Shruti: fresh thread per doubt, link must be shown); `??` markers silently removed (Shruti #348); doubtful readings asserted with no marker at all (Vidyadhar #495); replying with a promise instead of inserting the fix, or not stating what was done (Shruti #360/#365).
- **Claiming "corrected" without sending a PR**, next-day sending of previous-day work, ignoring Telegram/Discussions instructions (Kishor #458/#455).
- **Deletions and reordering without necessity**: lines/blocks deleted (Vidyadhar #505/#509, Shruti #360), content moved (`वितीयस्थानान् निष्कास्य … प्रथमस्थाने स्थापितम्। मैवम्। स्थानपरिवर्तनम् मा भूत्`, Vidyadhar #505); maintainer demand is restore in place and preserve positions.
- **Bulk/regex "corrections" too broad**: careless regex touches unrelated words across many files/commentaries; must be reverted everywhere and regex used `अत्यन्तजागरूकतया` (Kishor #504/#511).
- **Mechanical copying without understanding**: OCR/yantra text copied including its errors (wrong sandhi splits, dropped letters); invoking "transcribe exactly as in the book" is explicitly rejected — `अन्धवद् ग्रन्थानुसरणं नेति` was already discussed (Mrunal #192/#195). Likewise vvasuki's own words must not be inserted literally without understanding (Mrunal #191: `यत् किञ्चिद् अहं वदामि, अवगत्यानवगत्य वा न स्थापनीयम्`).
- **Hyphen/space/sandhi punctuation**: `-` only inside a samāsa, spaces around `-` otherwise (`समासाभावे -चिह्नम् परितो रिक्तावकाश इष्यते`, Kishor #511; `-चिह्नं समासमध्ये हि योग्यम्`, Kishor #475; Mrunal #187); sandhi joined/split deliberately and matching the source (Mrunal passim; Shruti #360 `अत आह इत्येव सन्धौ। पुनर् यन्त्रपाठ एव साधुः।`); comma inserted where sandhi does not occur (Shruti #361, Kishor #475 `, iti कुतः?`); en-dash `–` never in Devaṇāgarī text (Mrunal #186); anusvāra not substituted for `ṅ` etc. (Kishor #481 `कुरंग-पुर इति न साधु … ङकारादिस्थाने नानुस्वारः`).
- **Quotation markup**: long quotation shown only with `> ` (Kishor #489); `iti` is not part of the quotation so it takes no bold (Shruti #369); vigraha/compound analysis must be supplied on request (Shruti #369 `यद्-वाञ्छया इति समस्तपदम्। … विग्रहवाक्यम् अपि।`).
- **Nothing beyond the mūla**: no additions without source basis; other-edition/variant readings must be cited, not silently substituted (Shruti #361/#348 `संस्करणान्तरे किम् अस्ति?`). Same doctrine for non-team contributor `shruthivis` (rAmAyaNam #24: if the meaning would have to change, just mark `[[??]]` so readers may doubt).
- **Marker discipline**: page numbers `[[P…]]` and footnote labels belong where the source/rules place them — watch for page markers/footnote labels being renumbered, duplicated, disordered, or deleted during bulk cleanup (observed across #513 on 2026-12-13); verify against the source pagination before accepting any renumbering. **Exception: scripture-citation numbers being changed or transplanted between files is expected, sanctioned work — do NOT flag citation changes/transplants as errors** (maintainer confirmed for Kishor #513, 2026-12-13).

### Contributor profiles (canonical — individual pages on the dyumatsyAH site)

Per-contributor mistake profiles live as individual pages under `~/gitland/vishvAsa/dyumatsyAH/content/prakriyA/profiles/` (site: <https://vishvasa.github.io/dyumatsyAH/prakriyA/profiles/>), **not** in this skill. Link to them when reviewing; do not duplicate their contents here.

- Current team `dyumatsyah`:
  - [kishorsharma77](https://vishvasa.github.io/dyumatsyAH/prakriyA/profiles/kishorsharma77/) — bulk/regex over-correction, proceeding without permission, footnote/page-marker renumbering breakage (#513); scripture-citation renumbering is expected work, do not flag.
  - [Vidyadharbhat](https://vishvasa.github.io/dyumatsyAH/prakriyA/profiles/Vidyadharbhat/) — line deletions / VSCode-only checking, doubtful readings without `?`+image, `[[OLD|NEW]]` resolved wrong, Tamil `ṉ` loss (#514).
  - [ShrutiShidhaye](https://vishvasa.github.io/dyumatsyAH/prakriyA/profiles/ShrutiShidhaye/) — sync loss overwriting maintainer edits (signature fault), `[[??]]` without image/Discussions link, additions beyond mūla.
  - [mrunaldatar](https://vishvasa.github.io/dyumatsyAH/prakriyA/profiles/mrunaldatar/) — recurrent sandhi/space faults across PRs and recensions, blind yantra copying; #196 reviewed clean and merged 2026-12-13.
- Past contributors (more than 4 PRs across vishvAsa sites; full set as of 2026-12-13):
  - [joshi1004](https://vishvasa.github.io/dyumatsyAH/prakriyA/profiles/joshi1004/) (mahAbhAratam/rAmAnujIyam/rAmAyaNam, to 2026-09)
  - [surekhasamskrit](https://vishvasa.github.io/dyumatsyAH/prakriyA/profiles/surekhasamskrit/) (vedAH_yajuH/vedAH_Rk/sanskrit, to 2026-11)
  - [veeravijaya](https://vishvasa.github.io/dyumatsyAH/prakriyA/profiles/veeravijaya/) (rAmAnujIyam/mahAbhAratam, 2026)
  - [Veerasimha](https://vishvasa.github.io/dyumatsyAH/prakriyA/profiles/Veerasimha/) (devaH/vedAH_yajuH/vedAH, to 2026-01)
  - [shruthivis](https://vishvasa.github.io/dyumatsyAH/prakriyA/profiles/shruthivis/) (rAmAyaNam, 2026-10–12; resolve-thread and variant-reading doctrine)
  - [rigvedi0208-collab](https://vishvasa.github.io/dyumatsyAH/prakriyA/profiles/rigvedi0208-collab/) (rAmAnujIyam, 2026-06–09)

**Update rule (mandatory): every time an LLM review is ordered** (including the agent reviews in this skill's procedure), update the reviewed contributor's profile page in the same task: prepend new mistake rows (date, PR link, short evidence quote), **merge duplicates into the existing row (one row per mistake; bump its date to the most recent occurrence)**, keep rows **recent-first**, update the page's "Last updated" line, then commit+push the dyumatsyAH `content` submodule and bump/push the outer repo pointer. Create a new profile page (and add it to `profiles/_index.md`) whenever a contributor crosses more than 4 PRs across vishvAsa sites. The Q&A + announcement board for all proofreaders is <https://github.com/vishvAsa/dyumatsyAH/discussions> (Q&A category linked from `understand_ask`); it must be checked daily before work.
