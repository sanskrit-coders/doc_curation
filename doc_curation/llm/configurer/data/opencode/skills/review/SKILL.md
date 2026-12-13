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
- **Understand-or-ask protocol**: `proofreader/understand_ask.md` — strive to understand every sentence; doubtful reading → mark `[[??]]` in-file **and** ask with the source image; current forum is GitHub Discussions Q&A <https://github.com/vishvAsa/dyumatsyAH/discussions/categories/q-a> (Telegram is obsolete for doubts), checked daily before work; maintainer response codes `s`/`स्` = "typed text correct, remove `[[??]]`", `??` = keep the doubt / blunder signalled. Also `multi-script-proofreading.md` (proofread in two scripts to catch script-specific confusables) and `svara-correction.md` (`[[OLD|NEW]]` accent markup must be fully resolved, leaving only the final reading; skip `js_include` divs).
- **Obsolete links (do not cite; fixed 2026-12-13 in both content submodules)**: the dyumatsyAH URLs `/dyumatsyAH/prakriyA/proofreading/editing`, `…/editing/markdown`, `…/editing/understand_ask`, `…/editing/markdown/Quotes/` have 404'd since commit `a05c214` ("Move proofreading/editing to sanskrit lekhanam/proofreader", 2026-12-06) moved the pages to the sanskrit repo; likewise the old bare `pada-separation` links from proofreader pages (now under `lekhanam/punctuation/pada-separation/`). Always cite the sanskrit-site URLs above.

### Review procedure

1. **Find the open PRs**: easiest from recent Gmail GitHub notifications (`notifications@github.com`, via `curation_utils.google.gmail`), cross-checked/authoritative via `gh search prs --owner vishvAsa --state open --author <member>` (or `pull_requests_san --owner vishvAsa`). Note which PRs vvasuki already reviewed/commented (reviews, inline comments, issue comments) — do not duplicate settled threads.
2. **Get the diff and head files**: `gh pr diff <n> --repo <owner/repo>`; fetch head versions at `headRefOid` (raw.githubusercontent from the fork) for exact line numbers. Run systematic checks on every touched file before reading prose: footnote labels (duplicate `[^n]:` definitions, dangling refs, refs paired to the wrong definition after renumbering), `[[P…]]` page/leaf markers (sequence, duplicates across files, out-of-order, mid-sentence placement, deleted/renumbered markers), unresolved `[[OLD|NEW]]` or stray `[[??]]` left in touched regions, OCR junk lines (e.g. lone `""`, `A`, `HODAI`), deletions/moves of lines or blocks vs base.
3. **Judge against the instruction sources above**, plus the general-error list below. Without the source scan you cannot confirm a doubtful reading: phrase such findings as "verify against the source image; if not certain, mark `[[??]]` and attach the image" — never invent a scan reading. Confident findings are internal: format-rule violations, duplicated/garbled text, suggestion markup resolved to the wrong side or to neither, footnote/page-marker breakage, deletions and reordering visible in the diff.
4. **Commenting**: submit one `COMMENT` review per PR (do not merge, close, approve, or resolve threads unless the user asks). Findings in severity order with `file:line` references; group a recurring fault once (representative line + list of all locations) instead of commenting per instance. **Every comment body — review body and each inline comment — must be prefixed with `{<MODEL_NAME> ← विश्वासादेशेन}`**, using the actual underlying LLM model name (never the harness name), e.g. `{Muse Ember 1.1 Free ← विश्वासादेशेन}`. Mirror the maintainer's standing demands where relevant: fix **everywhere** (सर्वत्र), not only at flagged spots, and await vvasuki's permission (मद्-अनुज्ञा) before continuing work / sending the next PR.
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

### `kishorsharma77` — recurring errors

Recent PRs: rAmAnujIyam #513 (open 2026-12-11, `परिष्काराः`, Tiruvāymoḻi 4.09–10; agent review posted 2026-12-13, citation point withdrawn — see below), #511/#504/#501/#491/#489/#481 (merged), vedAH_Rk #78 (closed unmerged — vvasuki incorporated the content himself, cleaned).

- Over-broad bulk *pariṣkāra* damaging unintended words ("किम् अत्र कृतम् भोः? सर्वत्र दुष्परिष्क्रियाः। शोधयित्वा वदतु, मद्-अनुज्ञाम् प्रतीक्षताम् कार्यानुवर्तने।", #511); regex touched unrelated words in other commentaries too — revert everywhere (#504, example `[[निजातान्त्र|??]]` vs the preferable `रम्याब्ज-दृग्भ्यां`).
- Proceeding/sending without permission after being told to fix and report (#511, #504).
- Hyphen/samāsa judgement: `-` inside samāsa only, spaces around `-` otherwise; bahuvrīhi analysis expected (`इत्य्-आदीति बहुव्रीहिः। एवम् अन्यत्रापि परिष्कार्यम्।`, #511/#475); `॰` not `०` (#511).
- Deleting significant letters/markers: `ळ` removed from Dravidian names (`ळकारः कुतो निश्कासितो द्राविडनाम्नः? स एव वरः`, #511); long-quotation `> ` markup removed (#489); `??` downgraded/removed without image resolution (`?? -> ?`, #491); doubt must be `?`/`??` **with source image**, in the specified forum, also retroactively for earlier PRs (#504).
- Writing "परिष्कृतम्" without having sent a PR; splitting work across days; ignoring instructions repeatedly communicated (Telegram/Discussions) (#458, #455).
- Misplaced insertions / stray markup (`<!--`, `""|"` symbols), text belonging at a different locus (e.g. p.664 area) (#470, #458).
- #513 (2026-12-13 agent review): **scripture-citation numbers changed/transplanted in this PR are expected/sanctioned — NOT an error** (maintainer confirmed 2026-12-13; do not flag). Remaining findings stand: footnote labels renumbered causing duplicate definitions `10_4_1`/`10_4_2` and dangling ref `10_4_3` in `04/10/04_…md`; `[[P176]]` duplicated (09/11 and 10/_index) and out of order in 10/_index; deleted `[[P158]]`/`[[P171]]`/`[[P180]]`/`[[P185]]`; `>` removed from sahasragīti verses; garbled resolutions (`कांश्चन`→`कांश्र्वन` 09/02, `तच्चरण- यो` 09/11, duplicated `अवसर-प्रतीक्षे अवसर-प्रतीक्षायाम्` 10/01, `स्थित आदिनाथे` for suggested `स्थिते` in the verse, insertion `महाछिद्रया नावा सह…` 10/04). Lesson: run the systematic footnote/page-marker checks (procedure step 2) on every Kishor PR — bulk marker/footnote renumbering is his highest-risk pattern, while citation renumbering is intended work.

### `Vidyadharbhat` — recurring errors

Recent PRs: all rAmAnujIyam `Content`, #514 (open 2026-12-12), #512/#510/#509/#505/#495/#490/#488 (merged).

- Lines accidentally deleted, plausibly from editing without pulling vvasuki's corrections; sudden deletions must be restored in place ("इदम् अकस्मान् निष्कासितम् भाति। पुनस् स्थापनीयम्।", #505; `इदम् … भवता केन कारणेन निष्कासितम्? जागरूकतया वर्तनीयम्। परिहृत्य मद्-अनुज्ञयैवाग्रे ऽनुवर्तताम्।`, #509). Checking only in VSCode misses this — must inspect GitHub **Files changed** (`?plain=1#L…` links given by maintainer, #509/#505).
- Content moved/reordered (2nd place → 1st): "स्थानपरिवर्तनम् मा भूत्" (#505).
- Doubtful readings proposed **without `?` marker and without a visible source image** — image link must be verified visible in-thread ("चित्रं क्व?", "चित्रं न दृश्यतेऽत्र। पुनः सावधानं प्रेषयित्वा, प्रेषितं सूत्रे दृश्यते वेति परीक्ष्य वदतु।", #505/#510; #480 "भवतु - निष्कासयतु" when no image). Unmarked wrong reading example: `मनुजार्` for `मनुजान् मोचयेत्` (#495: "प्रश्नचिह्नं कुतो न स्थापितम्?").
- Editing text already consolidated, needless changes (#469: "अस्य सम्पादनेन किम् प्रयोजनम्? सर्वं पूर्वम् एव संवलितं खलु?").
- #514 (2026-12-13 agent review, pending maintainer confirmation): resolving `[[OLD|NEW]]` suggestions to the wrong side/neither — `ऐप्पसि`→`अल्पिसि` (×3), `खड्गांशरागि`→`खड्गान्तरागि`, `चेङ्गलुनीर्`→`कन्नैदिलॆ`, `सुदर्शनांशावतार` dropped, `ब्रह्मस्थान`→`ब्रह्म-ज्ञान`, insertion `अष्टू` before `अल्लदॆ`; Tamil `ṉ` (ன) repeatedly lost (`पाणनाथऩ्`→`पाणनातन्`/`नम् पाणनाथन्`, `अमलनादिप्पिराऩ्`→`अमलनाद पिरान्`, `…गिऩिल्`→`…गनिल्`, `तॆळिगिऩ्ऱोमे`→`तॆळिगिन्ऱोमे`); one unresolved `[[कारस्यवन्नु ग्रहि निद|स्वारस्यवन्नु ग्रहिसिद]]` left in touched text; three junk `""` lines added after `[[P028]]`; new `[[P010]]`–`[[P028]]` markers mostly mid-sentence (contra `Preserving_page_numbers`), and new `[[P027]]` duplicates an existing marker later in the file. Lesson: diff every resolved `[[OLD|NEW]]` against its suggestion; check Tamil special letters (ळ/ऴ/ṉ/ṟ) survive.

### `ShrutiShidhaye` — recurring errors

Recent PRs: purANam_vaiShNavam Bhāgavata 10.x series (#369 merged 2026-12-09 with 2 vvasuki comments; #368/#365/#363/#361/#360 merged; #364/#351 closed). No open PR as of 2026-12-13.

- **Sync loss (her signature fault)**: editing without pull/sync destroys vvasuki's own commits ("मम परिवर्तनानि भवत्या नाशितानि - प्रायेणाकर्षणाभावात्। स्वपरिवर्तनान्य् अन्यत्र रक्षित्वा, पुनर् आकृष्य (sync कृत्वा), यथास्थानं स्थापयित्वा प्रेषयतु।", #351; #360 "मया कृतम् भवत्या निष्कासितम् इत्येव दोषः।"). First check on her PRs: does the diff delete maintainer text?
- `[[??]]` without the source image; doubt not posted/linked in dyumatsyAH Discussions Q&A ("??चिह्नं स्थापयित्वा चित्रं कुतो न प्रेषितम्?", #365; #356); `??` markers removed (#348). Protocol demanded: new thread per doubt, show the link, follow the thread's second image, first image's reading into a footnote (#365).
- Replying with promises instead of inserting the fix ("स्थापयित्वा प्रतिवाच्यम्, न प्रतिज्ञा लेख्या।", #360); not stating clearly what was done; maintainer questions left unanswered (#360 twice).
- Correcting without understanding; the machine reading is often right ("अनवगत्य परिष्कृतं वा? यन्त्रोक्तम् अत्रापि साधु।", #360).
- Additions beyond the mūla ("मूले यद् अस्ति, ततोऽधिकं न किमपि योजनीयम्।", #361); variant readings asserted without citing the other edition (#348 ×4).
- Sandhi/comma: where sandhi does not occur, insert the comma too, everywhere, then await permission (#361).
- Quotation/compound markup: `iti` outside the quote takes no bold; supply vigraha for compounds when asked (#369).

### `mrunaldatar` — recurring errors

Recent PRs: mahAbhAratam #196 (open 2026-12-11, `462 changes`, 1-line diff — agent review 2026-12-13 found the pada-split consistent with neighbouring lines, no defect), #195/#192/#191/#189… (merged), #194/#182 (closed unmerged).

- **Sandhi (dominant fault, recurrent)**: sandhi missing vs yantra/source reading, sandhi wrongly split, spaces between padas destroyed — same fault after repeated warnings across PRs and recensions ("सन्धिः?", "रिक्तावकाशनाशे किं कारणम्? पुनस् त एव दोषाः।", #195; "सन्धिविच्छेदः कुतो जातः? कति वारं खल्व् अयम् एव दोषो वाच्यः?", #194; #192 `सर्वत्र` explained as also beyond the flagged spots). Expect to re-flag sandhi on every Mrunal PR until a PR passes clean.
- Blind copying of machine/OCR text including its errors (wrong splits `जगताम् अन्यो`, dropped `सकारः`, invented `पुरति`, recurrent `तकारीकरण` t-kāra fault, #192); doubtful readings without showing the source image (`मूलचित्रं दर्शयतु`, #192).
- Invoking "transcribe exactly as in the book" as justification — rejected ("अन्धवद् ग्रन्थानुसरणं नेति … पूर्वं चर्चितम्", #195); inserting vvasuki's words mechanically without understanding (#191).
- Sending/continuing the PR before vvasuki accepts it ("यदा ऽहं तृप्त आकर्षणाभ्यर्थनं स्वीकरिष्यामि, ततः परम् एवानुवर्तताम्, न ततः प्राक्", #192).
- Punctuation: `-` only inside samāsa, spaced otherwise (#187 `ततः - टिलोपः` is not a samāsa); en-dash `–` banned in Devaṇāgarī (#186); sūtra number after the sūtra (#182).

