---
name: website
description: Builds and maintains the vishvAsa/sanskrit Hugo sites — repo layout and CI, sidebars, URL moves, uiLib JS rules, UI conventions, js_include prefilling, theme rollout, sitemaps/IndexNow, verification, and image/filename conventions. Use for content moves, new site repos, link fixes, interactive pages, theme updates, deploys, saving images, or naming ingested files.
---

# Website

Use for work on the Hugo sites under `~/gitland/vishvAsa/` and
`~/gitland/sanskrit/` (content moves, new repos, sidebars, link fixes,
interactive pages, deploys).

## Repo layout (every site follows it)

- `master` branch: scaffold only — `config.toml`, `config_offline_android.toml`,
  `data/`, `themes/` + `content/` submodules, `.github/workflows/build.yml`,
  `.gitignore`, `<repo>.iml`.
- `content` branch (the GitHub **default** branch): site content at root plus
  `.github/workflows/build.yml` (and `check_pr.yml` where enabled; Pagefind runs
  inline inside the build job). No `.gitignore` (only `sanskrit` has one,
  repo-specific — do not copy it).
- **Centralized CI workflows:** thin (~18-line) callers with `concurrency: { group: gh-pages, cancel-in-progress: false }` and `permissions: { contents: write }`.
  - All Hugo sites (`vishvAsa/*`, `sanskrit-coders/*`, `sanskrit/*`, `subhashita/*`, `xetram/*`, `jyotisham/*`, `hindutva/hindutva.github.io`, `become-hindu/become-hindu.github.io`) call `sanskrit-coders/sanskrit-documentation-theme-hugo/.github/workflows/reusable-hugo-site.yml@master`.
  - Inputs: `check_changed_files: true` on split-branch `master`; `checkout_ref: master` on `content`; optional `hugo_args: '--minify'`, `publish_branch`, `pagefind: false`.
  - Inline Pagefind swap/memory settings (zram, `RAYON_NUM_THREADS`, `_RJEM_MALLOC_CONF`) live in `reusable-hugo-site.yml` itself — read it there, not here.
  - Exception: `vishvAsa/rahaShTippanyaH` deploys to Bitbucket via its own `.github/workflows/build_bb.yml`.
- `content/` submodule on master tracks the same repo's `content` branch;
  `themes/sanskrit-documentation-theme-hugo` tracks sanskrit-coders.
- `gh-pages` branch is the deployed build; enable Pages from it via
  `gh api repos/<org>/<repo>/pages -X POST -f 'source[branch]=gh-pages'`.
- New repo order: `gh repo create` → push `content` → push `master` →
  default-branch `content` → `git submodule add` (never hand-write
  `.gitmodules` first) → commit gitlinks → enable Pages.
- First CI runs fail until the gitlink commit lands (theme/content missing);
  this bootstrap failure is expected, not a bug.

## Interactive pages and theme JS/CSS rules

### DOM stability & event delegation

- `uiLib-bundle.js` no longer rewrites `document.body.innerHTML` on normal loads (`applyInlineComments` only updates leaf blocks containing `+++`).
- But `replaceWithQueryParam(...)` still rewrites `document.body.innerHTML`, and `collapsibleSections()` wraps headings in `<details>`.
- So still prefer delegating from `document` (`click`/`input` with id checks) rather than caching element refs or binding before `sdThemeDone`.
- Hydrate interactive widgets on `sdThemeDone` (plus `DOMContentLoaded` if needed).
- Guard inline `<script>` DOM wiring with `typeof document !== "undefined"` so Node can unit-test pure functions.

### Deferred vs sync `uiLib-bundle.js`

- `head_js.html` loads `uiLib-bundle.js` with `defer`.
- Exception: if `.RawContent` contains `<script`, it loads synchronously, so inline scripts calling `module_uiLib` or `module_dir_tree` still work at parse time.

### Code-splitting & Bootstrap-lite

- `uiLib-bundle.js` (~63 KB) excludes jQuery/Popper/Bootstrap JS.
- Bootstrap behaviour is replaced by delegated `setupBootstrapLite()`, supporting only `data-toggle="collapse"` and `data-toggle="dropdown"`.
- Heavy chunks lazy-load on demand: `spreadsheets` for `.spreadsheet`, `mdInclude` for `.md` `js_include`s, `sanscript` when transliteration/TTS is active (browser TTS engine details: see the `tts` skill), `mathjaxMacros`.
- Do not introduce dependencies on jQuery `$`, other Bootstrap JS widgets, or eager imports of heavy parsers into the entry bundle.

### Fast startup & `index.json`

- Hugo emits `pageVars.pageParams` directly (`hugo-page-vars-to-js.html`), so content prep, includes, TOC, and `sdThemeDone` run immediately without awaiting `index.json`.
- `index.json` is slimmed to `title`, `relUrl`, `_index.md` `logicalName`, `lastmod`, `practice_weight`.
- It prefetches in `<head>` and caches in the Cache API (`sd-theme-index-v1`).
- It concurrently populates the lazy sidebar (`data-recdir` folders expand on `toggle`) and the lazy `#pageDataList` (`#searchInput` focus).
- Keep `file://` (offline Android) working via the XHR fallback (`utils.fetchText`/`fetchJson`).

### MathJax & fonts

- Site-wide `js_extras = ["mathjax"]` loads `tex-svg.js` eagerly only if `.RawContent` has `@#`, `$$`, `\(`, or `\[` (or page frontmatter sets `js_extras = ["mathjax"]`), with a dynamic-load fallback after `js_include`.
- `static/css/fonts.css` serves `.woff2` (`.ttf` fallback) with `font-display: swap` and per-script `unicode-range`.

### Rebuilding theme bundles

- After editing `webpack_src/`, run `npm run build` (`webpack --env production`) inside `webpack_src/` and commit updated `static/webpack_dist/` assets.

## UI conventions (user tastes)

Apply these on every interactive page (lookup, viewers, diff/review tools) so the whole estate feels like one app. Precedent implementation: `jyotisham/jyotishar/hugo-source/static/js/calendar-lookup.js` + `year-viewer.js` and `hugo-source/content/lookup.md` styles.

### Lookup-page pattern language

Class names are `cl-*`; the page CSS inlines them per page.

- Preset row first: `cl-presets` + label (`Examples:`) + `cl-preset-btn` buttons (dynamic ones like Today compute at click time).
- Form card: `cl-form-card` > `cl-grid` of `cl-field` (label + control) > `cl-actions`.
- `cl-actions` holds a primary `cl-btn-primary` Show and a secondary `cl-btn-secondary` Reset (Reset drops query params back to defaults).
- Status line `cl-status` (`.cl-error` red variant).
- Summary bar `cl-summary-bar` with result counts + view toggles.
- Tables `cl-table` (+wrap) with sticky headers.
- Table helpers: `cl-nowrap` dates, `cl-badge` pills, `cl-sub`/`cl-sub-note` secondary text, `cl-empty` empty state.

### Comboboxes, not native dropdowns

- Every `<select>` with more than a few options becomes a type-to-filter combobox (diacritic-insensitive matching over label + value).
- Keys: `×` clears; typing filters; `Enter` picks the best match and submits; `Escape` closes; `↑`/`↓` move.
- Mouse/focus: blur completes to best match; outside click closes.
- The native select stays the source of truth.
- Wire everything via document-level delegation (theme scripts can drop directly-attached listeners).

### Dropdown option labels

- Options show availability inline, e.g. locations as `Mysore — Amānta (1730–1949)`.
- Values stay opaque ids.

### Shareable URLs

- GET params (or `#...` hash) fully describe the view, and forms prefill from them.
- Bare pages auto-load sensible defaults (e.g. Bengaluru + today) instead of an empty form.
- Cross-page links (lookup day → day-details, span → year-summary, details ↔ prev/next/year) preserve params.

### Graceful degradation and single source

- No-JS still shows form + notes (CSS in page, not JS-injected).
- Widget failures link the raw data file.
- Missing data falls back (TSV card when detail bundles absent).
- Bot messages and web cards render from the same generator, so they never diverge.

### NO silent failures

- Never swallow errors in empty `catch` blocks, ignore `!resp.ok`, or report success in a `finally` block when the action failed.
- Surface every user-triggered failure (`fetch`, save, submit, scan, clipboard copy, editor launch) visibly in the UI via an error banner, inline error text, or red status pill.
- Surface degraded background refreshes, async previews, and `EventSource` stream errors instead of dropping them silently.
- Reserve silent catches strictly for optional browser capability/storage probes (e.g. `localStorage` quota/private mode) or explicit fallbacks that render a degraded notice.

### Inline message boxes, not popups

- Collect user text (commit messages, annotations, anything needing a text field) in an inline box living in the same view/sidebar section — e.g. a native SCM message box in the Source Control sidebar.
- Never use popup dialogs like `showInputBox`.
- Prepopulate with a generated summary (e.g. `Update 3 files in content, vedAH_yajuH`).
- Refresh the suggestion when the underlying data/scope changes, without clobbering typed text (replace only empty or stale suggestions).
- Accept via Ctrl+Enter/✓ and clear on clean success.

### Keyboard shortcuts (consistent everywhere, including diff_san tools)

- `Ctrl+F` find, `Ctrl+G` / `Ctrl+Shift+G` next/previous match, `Esc` clear/close — reserved in every tool; never rebind them.
- `Enter` confirms the default action (submit form, pick combo match, accept review); `Ctrl+Enter` is the stronger confirm; `Ctrl+Space` sets "checked until here" markers.
- `Alt+W` toggles view mode (diff granularity; stacked/side-by-side layout).
- `Alt+D` opens the current item in `local-diff-san`; `Ctrl+A` selects all dirty files for a scoped `git commit --only`; `Ctrl+Z` undo; `Ctrl+R` rescan.
- `Tab` / `Shift+Tab` step between diffs; `Alt+Shift+↑`/`↓` step sandhi diffs; `↑`/`↓` move within lists and combos.
- Reviewer specifics live in the review skill (`Alt+1/2/3` accept/reject/feedback, PR `Alt+O/C/M/L` filters, `Alt+S` resolve, `Ctrl+D` comment navigation).

## Includes (`js_include`) and prefilling

Full attribute docs for `<div class="js_include">`, `<div class="spreadsheet">`, `<div class="audioEmbed">`, and `<div class="videoEmbed">` (`newLevelForH1`, `includeTitle`, `title`, `quote`, `fieldNames`, `metadataDetailName`, `collapsed`) live in `themes/sanskrit-documentation-theme-hugo/README.md`.
- For `md_curation`'s `include` primitive list and "never hand-parse" rules, see the `md-processing` skill.

### Source of truth and path resolution

- The source of truth lives in `static/` (or another `content/` repo).
- A `<div class="js_include" ... url="...">...</div>` block in a host `.md` file holds a prefilled inline snapshot, typically wrapped in `<details open><summary><hN>... …{Loading}…</hN></summary>`.
- The snapshot is dynamically replaced at page load.
- Resolve target files via `md_curation.content_processor.include.resolve_hugo_include_file_path(url, hugo_base_dir="/home/vvasuki/gitland/vishvAsa", current_file_path=...)` for strict Hugo runtime resolution.
- `resolve_include_file_path` adds a permissive `.md`/non-`.md` cross-tree fallback for `surgical_prefill`.
- Root-relative URLs ending in `.md` map **only** to `<hugo_base_dir>/<repo>/static/<rest>.md`.
- Root-relative URLs without `.md` map **only** to `<hugo_base_dir>/<repo>/content/<rest>.md` (or `_index.md`).

### Auditing includes

- Audit broken `js_include` URLs and `<details>`/`<div>` tag balance across repos via `include.audit_includes(dir_paths, hugo_base_dir=..., url_prefix=..., strict=True, check_tags=True)`.
- Or via the CLI: `~/gitland/python_venv/bin/python -m md_curation.content_processor.include <dirs...> --url-prefix /vedAH`.
- The Rust core is `md_curation/src/content_processor/include/seeker.rs`; the CLI entry point is the Python shell.
- It classifies `dot_md_points_to_content`, `non_md_points_to_static`, `redundant_content_or_static_prefix`, and `missing_target`.
- It excludes `.git`, `public`, `themes`, `resources`, `node_modules`, and `build_*`.

### `detailsPattern` / `detailContentPattern` behavior and prefill parity

- Default for both is `".*"`.
- When either is set to something else, only `<details>` blocks are included whose trimmed `<summary>` matches `detailsPattern` and whose trimmed body text (excluding `<summary>`) matches `detailContentPattern`.
- When `detailsPattern` contains `/`, it is matched against the `/`-joined ancestor `<summary>` path, e.g. `सर्वाष् टीकाः.*/गङ्गानथ-मूलानुवादः.*`.
- Matching outer `<details>` keep their children; non-matching `<details>` recurse into child `<details>`.
- Filtering happens before 2nd-order includes are handled.
- Browser JS compiles both with `new RegExp(pattern, "us")`, so write clean invariant prefixes (`^विश्वास-प्रस्तुतिः - ७०(?:\s|$).*` / `.*`).
- Leave out volatile `(N/P व्यत्यस्त-स्वराः)`/`(यन्त्र-स्वरः)` tags.
- Leave out invalid JS `/u` escapes (`\-`, `\ ` from `re.escape()`).
- Leave out ASCII-only `\b` next to Devanagari text; use `(?:\s|$)` (see `commentary-translation` skill and `suutra_includer.make_details_pattern`).

### Heading-level and title parameters (prefill parity)

- `newLevelForH1` is `"1"`–`"6"` or `"b[]"`; nested shifts use `min(6, (child - 1) + parent)`.
- `includeTitle` is `"true"`, `"plain"`, or `"false"` (overriding `title`).
- `quote` is an integer `n`; when `n > 0`, there are blockquotes with `n` `>` symbols in Markdown prefill/deinclude and `n` nested `<blockquote>` levels in JS.
- `class="js_include collapsed"` controls collapsed output.
- For `.md` URLs, `fieldNames` prepends selected frontmatter keys.
- For `.md` URLs, `metadataDetailName` (unless omitted or `"false"`) prepends a frontmatter `<details>` block.

### Refreshing prefilled includes

- When editing included `static/` or cross-repo `content/` sources, propagate changes across all transitive host containers: `include.surgical_prefill_transitive([static_dir, content_dir], changed_file_paths, hugo_base_dir="/home/vvasuki/gitland/vishvAsa")`.
- It preserves `{Loading}` headers, Hugo `{{< ... >}}` shortcodes, and multi-hop nested `js_include`s, without BeautifulSoup re-serialization.
- `include.surgical_prefill_includes` refreshes a single directory.
- `include.prefill_includes` / `prefill_include` is the BeautifulSoup prefiller.

### Inlining includes (`deinclude`)

- To inline matching `js_include` directives directly into host files and safely delete unreferenced included source files, use `include.deinclude(dir_path, url_filter=..., prefill=True, delete_included_files=True, reference_check_roots=..., dry_run=...)` (or `include.deinclude_content`).
- It uses balanced div slicing.
- It applies `detailsPattern`/`detailContentPattern`/`fieldNames`/`metadataDetailName`.
- It strips `{Loading}` and `<hN>` summary tags.
- It preserves open vs. collapsed `<details>` state.

### Normalizing include titles and `{Loading}` wrappers

- Use `include.fix_include_titles(dir_paths, propagate_transitive=True, hugo_base_dir="/home/vvasuki/gitland/vishvAsa", dry_run=...)` (or `include.fix_include_titles_in_content`) to normalize `title` / `includeTitle` / `collapsed` attributes and `{Loading}` wrappers.
- It normalizes unfiltered `sarvASh_TIkAH/` includes to `title="सर्वाष् टीकाः"`, adding `collapsed` on leaves while preserving custom sub-commentator/filtered includes and nested ST→ST.
- It strips `title` (`includetitle="false"`, unwrapping outer `{Loading}` wrappers) on nested `vishvAsa-prastutiH/` inside `vishvAsa-prastutiH/`.
- It fixes swapped/typo titles/wrappers on outer `js_include`s, and optionally propagates transitive prefills.
- Pass `enforce_sarva_vp_title_id_only=True` to enforce `title="विश्वास-प्रस्तुतिः"` or `title="विश्वास-प्रस्तुतिः - <ID>"` only (no incipit words, no `includetitle="true"`/`"false"`) on top-level `vishvAsa-prastutiH/` includes inside `sarva-prastutiH/` files.
- Run `include.audit_vp_include_titles(dir_paths)` to report any violations explicitly.

### Auditing and fixing `newLevelForH1` folding

- Use `include.audit_include_heading_levels(dir_paths, hugo_base_dir="/home/vvasuki/gitland/vishvAsa")` / `include.fix_include_heading_levels(dir_paths, hugo_base_dir="/home/vvasuki/gitland/vishvAsa", propagate_transitive=True, dry_run=...)` (or `_in_content` variants).
- Ensures included target headings (`skip_details=True`, respecting `detailsPattern` filters) and active emitted titles fold strictly below the enclosing host heading (`eff_min > enc_lvl`).
- Avoids unnecessary depth jumps (`eff_min > enc_lvl + 1`) and `H6` clamping.
- Uses `"b[]"` for intra-sūkta / mantra-unit / ceiling-clamped headings.
- Syncs prefilled headings and `{Loading}` `<summary><hN>` wrappers.
- See also `md_curation.content_processor.include` (Rust core `md_curation/src/content_processor/include/`, Python shell API) and `doc_curation_projects/general_tasks/content/include_fix.py`.

## Updating theme submodules across all Hugo sites

Whenever `sanskrit-documentation-theme-hugo` changes must roll out everywhere, follow these steps in order.

### Step 1: Discover all checkouts

1. Look across `~/gitland/vishvAsa/*`.
2. Also check the standalone org repos: `~/gitland/sanskrit-coders/sanskrit-coders.github.io`, `~/gitland/sanskrit-coders/llm-eval`, `~/gitland/sanskrit/sanskrit.github.io`, `~/gitland/hindutva/hindutva.github.io`, `~/gitland/become-hindu/become-hindu.github.io`, `~/gitland/jyotisham/jyotisham.github.io`, `~/gitland/subhashita/subhAShita.github.io`, `~/gitland/xetram/xetram.github.io`.
3. Verify with a directory scan for `themes/sanskrit-documentation-theme-hugo`.

### Step 2: Pre-flight checks before editing

1. Ensure the canonical theme checkout (`notes/themes/sanskrit-documentation-theme-hugo`) is clean, tested (`verify_theme` script), and pushed to `origin/master`.
2. Fetch `origin` in each site repo and verify `0 0` sync.
3. Confirm `git diff --cached --name-only` is empty (do not sweep user-staged work).
4. Check each submodule checkout is clean.
5. Inspect `.github/workflows/build*.yml` (both `master` and `content` branches when applicable), watching custom branch names/overrides, e.g. `jyotisham` uses `hugo-source`.

### Step 3: Update, verify, commit, and push

1. Inside each site's `themes/sanskrit-documentation-theme-hugo`, fetch `origin master`, switch to `master` if detached, and fast-forward (`git merge --ff-only <target_sha>`).
2. Spot-check `hugo --destination <tmpdir>` builds without clobbering `build_github/`; prioritise sites with custom `layouts/` like `rahaShTippanyaH` or special `config*.toml` like `mImAMsA`, `mahAbhAratam`.
3. Commit **only** the submodule (`git commit --only themes/sanskrit-documentation-theme-hugo -m "Update theme submodule: ..."`), never sweeping dirty `content/` or `static/` submodule pointers.
4. Push each site's branch (`git push origin <branch>`) and verify CI with `gh run list -R <org>/<repo>`.

## Content placement conventions

### Biographies and scholar/ācārya life sketches

- Place biographies of Hindu scholars, ācāryas, gurus, and notable persons under `notes/content/sapiens/branches/Aryan/satem/indo-iranian/indo-aryan/jAti-varNa-practice/v1/persons/`.
- Never place them under `rAmAnujIyam/content/paramparA/articles/` or similar sampradāya repos.
- Check existing person/gotra pages under `v1/persons/sage-bloodlines/` first (e.g., `bhRguH/.../jamadagniH/articles/` for Śrīvatsa-gotra / Śrīraṅga Mahāguru, `AngIrasaH/...`, `kashyapaH/...`, `vasiShThaH/...`, `vishvAmitraH/...`, `atriH/...`, `agastyaH/...`).
- If the person's gotra is unknown, place under `v1/persons/sage-bloodlines/ajJNAta-gotrAH/articles/` (or `v1/persons/abrAhmaNAH/` for non-Brāhmaṇa persons).

### Vaikhānasa Sūtra vs. Āgama

- Place Vaikhānasa Sūtra texts/studies (Gṛhya, Śrauta, Dharma, Mantra-saṃhitā) under `vedAH_yajuH/content/taittirIyam/sUtram/vaikhAnasaH/{gRhyam,shrautam,dharma-sUtram}/`.
- Not under `AgamaH_vaiShNavaH/content/vaikhAnasaH/`, which holds Vaikhānasa Āgama texts/studies.

### Private / not-yet-publicized works (`private/` subfolders)

- Put works that are saved to a site repo but *not to be publicized yet* in a `private/` subfolder inside the relevant branch/section folder.
- Precedents: `tattvam/venkaTa-nAtha-shAkhA/private/<author>/`, `kriyA/lokAchArya-shAkhA/private/`, `tattvam/lokAchArya-shAkhA/private/`, `kAvyam/drAviDam/private/`.
- Use the usual `author_work`-style filenames directly inside; add an author subfolder only when grouping several works by one author (cf. `private/kumAra-varadaH/`).
- Do **not** add an `_index.md` to `private/` itself.
- Mechanism (theme): `private` anywhere in the path *delists* the page.
- The section/taxonomy `list.html` templates skip pages whose `File.Dir` contains "private" (so no browse-listing/sidebar presence).
- The `index.json` template excludes `/private/` paths from site search (verified on rAmAnujIyam).
- **Caveat:** Hugo still builds and deploys the page — its direct URL returns 200 and it *does* appear in `sitemap.xml`.
- So `private/` means "unlisted", not secret or access-controlled; don't rely on it for genuinely confidential material (keep that out of the content repo entirely).
- Promote a work simply by moving it out of `private/` into its public folder when ready.

### Image galleries (`images/_index.md`)

- **No text-only screenshots:** Do not save screenshots of standard published text (e.g., epigraphical reports, books, Wikipedia, Encumbrance Certificates, or auction listings) when the text can be quoted or OCR'd in Markdown; keep only genuine photographs, scans of unpublished/private originals, inscriptions, maps, diagrams, or coin photos.
- **Descriptive Optitrans filenames (no bare/serial numbers):** Name saved images descriptively in standard Optitrans (avoid bare numbers like `p01.jpg` or leading `01_` serial prefixes unless preserving source plate/page numbers inside a descriptive stem).
- Place images in an `images/` subfolder beside the referencing Markdown files (or under a sub-gallery directory) and link them in Markdown with site-root paths (`/repo/.../images/<file>`).
- Add an `_index.md` inside each `images/` directory (and any nested image subdirectories) using the standard gallery template:

```markdown
---
title: +चित्राणि
unicode_script: devanagari
---

{{< gallery dir="." figureClass="thumbnail">}}
```

## Content conventions

- **Optitrans filenames for ingested docs and books:** Name ingested Sanskrit/Indic files and directories in standard Optitrans (`curation_utils.file_helper.get_storage_name`), e.g. `dhvaja-stambha`, not informal spellings like `dwajastambha`.
- **Always transliterate Tamil to Devanāgarī:** Transliterate all Tamil text (including Maṇipravāḷam and embedded Tamil quotes) to Devanāgarī (`sanscript::tamil::{transliterate_tamil,manipravaalify}` / `indic_transliteration.aksharamukha_helper`), set `unicode_script = "devanagari"` in frontmatter, and leave Tamil-origin Devanāgarī unhyphenated.
- **Neighboring alternate versions (`_alt`):** When ingesting a work whose file already exists, add a neighboring `_alt.md` (or `-alt.md`) file in the same directory if the witness/edition is distinct (e.g. `05_yogavidhiH_alt.md`, `mUlam-alt.md`, `05_alt.md`, titled with `(पाठान्तरम्)` / `(पर्यायः)` / `२`); otherwise update the existing file in place as needed.
- **Scheduled release metadata (`publish_date`):** When ingesting newer works into `private/` with a planned publication date, set `publish_date = "YYYY-MM-DD"` in TOML frontmatter (snake_case `publish_date`, not Hugo's `publishDate`, which suppresses building future-dated pages).

## Sidebars

- Sibling list lives in `data/sidebars/*_sidebar.yml` under `सङ्ग्रहान्तरम्`
  (names vary: `home_sidebar`, `kAvya_sidebar`, `kannada_sidebar`,
  `bhAShAntara_sidebar`). Insert new-repo entries after `Book pub`.
- Outliers: `english` (anchor `भाषान्तरम्`, home link inside the list),
  `pALi`/`tipiTaka` (anchor `English Lit`), `rahaShTippanyaH` (no sibling
  list — skip), `top_bar.yml` files (topnav, not sidebars — skip),
  `vishvAsa.github.io/conversations_sidebar.yml` (skip),
  `agnirahas.bitbucket.org` and `image-pub` (no sidebars — skip).
- Commit exactly one file per repo (`git add <sidebar file>`); never sweep
  pre-existing dirty submodule pointers into the commit.
- A repo may be deliberately unlisted (e.g. `dyumatsyAH`): never add such
  links anywhere, including its own sidebar.

## URLs and moves

- Internal links use absolute paths (`/dyugangaa/...`) and full
  `https://vishvAsa.github.io/...` URLs; query placeholders
  `?githubUserId=XYZ&repo=REPO` are rewritten client-side by
  `contribution-page-customizer.js` — preserve them verbatim.
- `js_include` divs accept cross-site absolute paths (precedent:
  `url="/rAmAnujIyam/..."`).
- When moving content: enumerate every stale URL, verify each target exists
  at its new location (a move may split targets across repos), then rewrite
  specific prefixes before general ones. Fix inbound links in the same commit.
- Functional identifiers (localStorage keys, branding names, mailing-list
  and short links) stay untouched; only site URLs move.

## Verification

- `hugo` in the master checkout must build cleanly. Keep `[services.rss]\n  limit = 100` in site `config.toml` files so `index.xml` stays small and never exceeds GitHub's 100 MB file-size limit (avoiding the need to disable `"RSS"` in `[outputs]`).
- Theme verification & 4G performance regression suite (Playwright + Hugo):
  - Fixture suite + offline `file://` check + bundle/4G budgets:
    `~/gitland/python_venv/bin/python themes/sanskrit-documentation-theme-hugo/tests/verify_theme.py`
  - Benchmark any site or built directory:
    `~/gitland/python_venv/bin/python themes/sanskrit-documentation-theme-hugo/tests/verify_theme.py --site <site_dir> --base-path /<repo>/` (or `--built-dir <dir> --no-perf-assert`).
- `gh run list --repo <org>/<repo>` for CI; `curl` the live URL and check
  the `<title>` after Pages deploys (takes ~1 min).
- Check `git status` before every commit in repos the user edits; staged
  work of theirs must never be swept into your commit message.

## Sitemaps, Google Search Console & IndexNow

### Hugo site sitemaps

- Every active Hugo site under `vishvAsa/*` and `sanskrit-coders/*` (`sanskrit-coders.github.io`, `llm-eval`) emits `/sitemap.xml` automatically.
- URLs: `https://vishvasa.github.io/<repo>/sitemap.xml`, `https://sanskrit-coders.github.io/sitemap.xml`, `https://sanskrit-coders.github.io/llm-eval/sitemap.xml`.
- Exceptions: `dyumatsyAH` is intentionally unlisted; `rahaShTippanyaH` deploys to Bitbucket.
- Add `static/robots.txt` with `Sitemap: ...` directives on org root sites (the theme's `layouts/robots.txt` only emits `Disallow:` when `enableRobotsTXT = true`).

### `book-pub` sitemap

- `https://vishvasa.github.io/book-pub/` is generated by `vv_ebook_pub/rewrite_lfs_links.py` (in `~/gitland/sanskrit/raw_etexts/mixed/vv_ebook_pub`).
- It writes `sitemap.xml` (covering `/book-pub/` and all folder `index.html` pages) and `robots.txt` (`Sitemap: https://vishvasa.github.io/book-pub/sitemap.xml`) alongside the collapsible book tree.

### Google Search Console & IndexNow submission

Use the `hugo-site` Rust binary (`~/.cargo/bin/hugo-site`, built from `~/gitland/sanskrit-coders/doc_curation/src/bin/hugo_site.rs` / `src/hugo_site/search_console.rs`):

```bash
~/.cargo/bin/hugo-site search-console --org vishvAsa --list-only
~/.cargo/bin/hugo-site search-console --org sanskrit-coders --indexnow-key <hex_key>
~/.cargo/bin/hugo-site search-console --org all
```

- It discovers live `sitemap.xml` URLs for `vishvAsa`, `sanskrit-coders`, and standalone orgs (`--org all`).
- Account routing for `hindutva.github.io` and `become-hindu.github.io`: the `kashcidv` Google account (`~/gitland/vvasuki-git/sysconf/kunchikA/google/kashcit/searchconsole_tokens.json`, `googled0a39605afb74a41.html`).
- Account routing for all other sites: the main account (`~/gitland/vvasuki-git/sysconf/kunchikA/google/proofing/searchconsole_tokens.json`, `googleb38817aca4fdb6ab.html`).
- It submits missing feeds via Search Console (`--verify` runs the Google Site Verification API `FILE` check).
- With `--indexnow-key`, it posts all sitemap `<loc>` URLs to IndexNow (`https://api.indexnow.org/indexnow` for Bing/Yandex/Seznam/Naver, using `https://<host>/<key>.txt`).

### Submit/desubmit sitemaps on website creation/deletion

- On creation, the same day a new website (repo, Pages site, or new subdirectory section on an org site) goes live, submit its sitemap.
- Run the tool above for its org (e.g. `--org jyotisham --indexnow-key <hex> --verify`) so both Search Console and IndexNow learn it immediately.
- Ensure the `<key>.txt` IndexNow file and any `googleXXXX.html` verification file are committed under `static/`, and record the key location in the site repo.
- On deletion/retirement, desubmit the same day: remove its sitemap feed (and property, if the account route allows) in Search Console.
- Also delete the IndexNow key file, and re-post the remaining live URLs so the deleted ones age out of indexes.
- Never leave a deleted site submitted or a new site unsubmitted.

## Committing, pushing, and pulling websites

See the git skill for all commit/push/pull workflows (`status-websites`, `status-all`, `push-websites`, `push-all`, `push-one-by-one`, `pull-all`, `force-rebuild`, safety behavior). Website specifics: parent commits stage `static/` → `content/` submodule gitlinks first, and `themes/sanskrit-documentation-theme-hugo` is left untouched unless `--include-themes` is passed.

### Auditing & upgrading site GitHub Actions workflows (`github_helper`)

Use `audit-workflows` and `upgrade-workflows` in `~/.cargo/bin/github_helper` (`curation_utils` Rust binary) to inspect or bump action versions and `hugo-version` across all site repos (including `static/` and `content/`):

```bash
# Audit current action uses, Hugo versions, and outdated workflow files:
~/.cargo/bin/github_helper audit-workflows --scope websites

# Preview (dry-run) or apply + push action / Hugo version upgrades cleanly (commits --only -- .github/workflows):
~/.cargo/bin/github_helper upgrade-workflows --scope websites --hugo-version 0.170.1
~/.cargo/bin/github_helper upgrade-workflows --scope websites --hugo-version 0.170.1 --push
```

- `--scope all` includes StarDict and Python/code repos.
- `--repo <name>` / `--group <org>` filter the repos.
- `--replace OLD=NEW` does custom non-comment line replacements.
- `--no-default-actions` is for bumping only `hugo-version` or custom strings.

## Shell notes

- Never `&`-background; use `setsid -f` for servers, then kill precisely.
- `pkill -f` matches your own command line — use the `[.]` trick (e.g. `pkill -f "http[.]server 8321"`).
- `$?` after `cmd | head` is head's status, not cmd's — assert `grep` emptiness without a pipe.
