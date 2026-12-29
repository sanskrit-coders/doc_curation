---
name: news
description: Gathers and compiles periodic news reports into Hugo sites, starting with curated X (x.com) lists under @dyugangaa, @agnimaan, and @vahnimaan published to hindutva.github.io/xnews/. Use when compiling weekly/daily X list digests, refreshing existing reports, or updating overall/ prefilled reports.
---

# Skill: news

Compile periodic news digests into local Hugo repositories and publish them via GitHub Pages.

## x.com

Gather posts from curated X lists and compile weekly (default) or daily per-list and overall Hugo Markdown reports under `~/gitland/hindutva/xnews/` (`https://hindutva.github.io/xnews/`).

### Sources and destination

- **Source list pages:**
  - `https://x.com/dyugangaa/lists`
  - `https://x.com/agnimaan/lists`
  - `https://x.com/vahnimaan/lists`
- **Target Hugo site:** `hindutva/xnews` (`~/gitland/hindutva/xnews/`, published at `https://hindutva.github.io/xnews/`).
- **Canonical layout specification:** recorded in `~/gitland/hindutva/xnews/content/_index.md` for future LLM use (do not duplicate it here).
  - Weekly by default: `YYYY-MM-DD.md` is keyed to the week-start Monday, and refreshing merges new posts by `status_id` into all affected weekly per-list and `overall/` pages.
  - Per-list reports (`content/<LIST_NAME>/YYYY-MM-DD.md`): top `<details open><summary>Compilation metadata</summary>` (date/timestamp, `7d`/weekly period, source list URL, post count), followed by `<details open><summary>Summary - <MODEL_NAME></summary>` (concise zero-cost-model digest, e.g. `Summary - Muse Ember 1.1`, without headings, `<details>`, `<div>`, or curating accounts).
  - Tweets in per-list reports are grouped by user (`######` `h6` headings), with individual tweets also using `######`.
  - Overall digests: `content/overall/YYYY-MM-DD.md` combining all per-list reports for that week via prefilled `<div class="js_include" ...>` blocks (re-prefill after adding or updating list summaries).

### Gathering and compiling reports

- **Tooling:** pure-Rust `doc-curation x-news` (`doc_curation::scraping::x_lists`), which drives headless `chrome-agent` over CDP (`http://127.0.0.1:9222`, per the `browser` skill).
- **Default run (weekly `7d` lookback, updates current and overlapping prior week pages + prefilled `overall/`):**
  ```bash
  doc-curation x-news
  ```
- **Common flags:**
  - `--period 7d` (also `1d`, `12h`, `2w`, `30m`; default `7d`).
  - `--cadence weekly|daily` (default `weekly`, anchoring filenames to week-start Monday and merging into existing weekly files; `daily` writes `--date` directly).
  - `--date YYYY-MM-DD` (reference local date; defaults to today).
  - `--lists slug1,slug2` (filter by slug, title substring, or numeric list ID).
  - `--owned-only` (skip lists followed from other accounts, e.g. `@OnlyQualityPpl`).
  - `--include-empty` (also emit `YYYY-MM-DD.md` for lists with 0 posts).
  - `--reformat-only` (re-group/re-render existing on-disk reports and re-prefill `overall/` without scraping X).
  - `--dry-run` and `--json` (preview counts without writing files).
- **Authentication check:** if `doc-curation x-news` reports that `chrome-agent` landed on `/login`, follow the `browser` skill's `--headed` login pattern to sign into `x.com`, then switch back to `--headless`.

### Verification and publishing

1. Verify the generated Markdown tree (`missing_index`, `bad_frontmatter`, `unbalanced_details`, `collisions` — already run automatically by `doc-curation x-news`) and spot-check the Hugo build:
   ```bash
   hugo --minify --source ~/gitland/hindutva/xnews
   ```
2. Commit and push `~/gitland/hindutva/xnews` (`content` first, then `master` if scaffold files changed) per the `git` skill (or `github_helper push-websites --repo hindutva/xnews`).
3. Verify CI and live pages per the `website` skill (`gh run list -R hindutva/xnews`, plus Search Console / IndexNow if a new top-level section or site was added).
