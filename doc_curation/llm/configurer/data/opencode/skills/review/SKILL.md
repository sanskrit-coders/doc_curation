---
name: review
description: Reviews code and Sanskrit text diffs for correctness, modularity, and regressions, and documents/invokes the diff_san review and editor tools (local-diff-san, pull_requests_san, pada_svara, edit-core-comm). Use when a diff, PR, Vedic accent review, core/commentary editing, or set of edits needs review, verification, or diff tooling before merging or handing off.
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
