---
name: archival-cataloging
description: Archives to and looks up archive.org items (ia CLI), curates audio/YouTube collections and podcast feeds (audio_curation), records source-to-site-page catalog mappings (map.tsv) for the vishvAsa Hugo site, deduplicates Markdown etext dumps against vishvAsa content, and archives blogs/mail streams. Use for archiving scans, audio/YouTube channels, blogs or mail streams, looking up an archive.org item, deduplicating etexts, or updating the catalog after a PDF/book conversion.
---

Archive.org work and the source-to-site-page catalog (venv: `~/gitland/python_venv`).

## Source-to-site-page catalog

The canonical catalog is the local Git-tracked TSV at `~/gitland/vishvAsa/vishvAsa.github.io/content/interests/private/pdf-lib/map.tsv` (replacing the legacy Google Sheet / Apps Script Web App).

- Column format, `source_path` key forms and `map_source` provenance values are documented in `~/gitland/sanskrit-coders/doc_curation/doc_curation/hugo_site/catalog/README.md` and `.../pdf-lib/README.md`; do not restate them here.
- All mutating helpers in `doc_curation.hugo_site.catalog.tsv_store` acquire an exclusive OS lock on `map.tsv.lock` and atomically swap via `os.replace()`, so concurrent sessions cannot clobber each other.

Use `doc_curation.hugo_site` for site URL mapping (`md_to_site_path()`) and `doc_curation.hugo_site.catalog` for catalog keys, `map.tsv` reads/writes, and bulk PDF matching:

```python
from doc_curation.hugo_site import md_to_site_path
from doc_curation.hugo_site.catalog import get_catalog_source_path, tsv_store

site_path = md_to_site_path("vedAH/content/yajuH/taittirIyam/brAhmaNam/file.md")
rows = [{
    "source_path": get_catalog_source_path("/media/vvasuki/vData/text/granthasangrahaH/.../book.pdf"),
    "archive_urls": "https://archive.org/details/...",
    "site_path": site_path,
    "map_source": "LLM-gemini-4-neon",
}]
tsv_store.append_rows(rows)  # flock-protected, sorted, 1-line-per-row atomic write to map.tsv
```

### Rules

- **Imports:**
  - `hugo_site` lives at `doc_curation/hugo_site/` (site-level helpers like `md_to_site_path`, `VISHVASA_DIR`, `SITE_BASE`).
  - Catalog tooling lives at `doc_curation/hugo_site/catalog/` (`get_catalog_source_path`, `tsv_store`, `appscript_client`, `check_sheet`, `vv_pdf_library`, `indike_library`).
  - Always import via `doc_curation.hugo_site` / `doc_curation.hugo_site.catalog`, not top-level `hugo_site`.
- **`md_to_site_path` input:** a path relative to `~/gitland/vishvAsa` (or any path containing `/content/`); `_index.md`/`index.md` map to the directory URL.
- **One row per source book:**
  - Record exactly ONE row per source book, with `site_path` pointing at the book's ROOT page (the directory URL, e.g. `.../goldman/` from that directory's `_index.md`).
  - Never one row per chapter or file, even when a conversion spans many Markdown files.
- **`source_path` keys:** always build with `get_catalog_source_path()` (forms: `vv-pdfs:<rel-path>` for granthasangrahaH PDFs, `ut-dharma:<slug>`, `muktabodha:<code>`, `indike:<node-path>`).
- **`map_source`:**
  - Must name the actual LLM model (`LLM-<model>`), never the harness or pipeline (see the catalog `README.md`).
  - Pass `--map-source LLM-<your-model>` when invoking CLI sync tools.
- **Direct helpers** in `tsv_store` (also delegated from `appscript_client` when `url=None`): `read_tsv()`, `append_rows()`, `update_site_paths()`, `update_map_sources()`, `delete_rows_by_source_path()`, `clear_pending()`.
- **Publish:** commit and push `vishvAsa.github.io/content/interests/private/pdf-lib/map.tsv` so the static browser at `https://vishvasa.github.io/interests/private/pdf-lib/browse/` serves updates immediately.
- **After moving/consolidating pages or interleaving commentaries:** always update `map.tsv` to point at the new live `site_path`.

### Commands

- **Inspect `map.tsv`:** `~/gitland/python_venv/bin/python -m doc_curation.hugo_site.catalog.check_sheet --tail 5` (or `--q <regex>`).
- **Bulk scan/sync local `granthasangrahaH` PDFs missing from `map.tsv`:** `doc_curation.hugo_site.catalog.vv_pdf_library` (`get_sheet_entries()`, `find_new_pdf_mappings()`, `sync_new_pdfs_to_sheet(dry_run=True)`).
- **Bulk scan/sync `indike.org/pramana/` mappings cited in `vishvAsa` `_index.md` files:** `~/gitland/python_venv/bin/python -m doc_curation.hugo_site.catalog.indike_library --update-moved --map-source LLM-<your-model> [--apply]`.
- **Combined integrity & catalog audit:** `~/gitland/python_venv/bin/python -m doc_curation.hugo_site.audit [dirs...] --pramana-dups --check-catalog --check-catalog-urls`. It verifies:
  - zero Hugo URL collisions;
  - balanced `<details>` tags;
  - zero duplicate Pramāṇa citations across `vishvAsa`;
  - zero new/moved `indike:` drift;
  - zero multi-URL cells, dead on-disk `site_path` URLs, or cross-directory `vv-pdfs:` collision clusters in `map.tsv`.

## archive.org

Interact with archive.org through the `ia` command line (already configured at
`~/.config/internetarchive/ia.ini`) or `curation_utils.archive_utility`
programmatically.

### Lookup: "do we have X?" / find the archive PDF for a work

For queries like "do we have <work> in our sites or granthasaṅgraha?" and
"link the archive PDF for <work>", search in this order (generate spelling
variants first: HK/IAST/Devanagari, joined vs. spaced title words, author
epithets, editor/printer/year from the title page or a bibliography such as
the `varada-rAjaH_vyavahAra-nirNayaH/intro.md` works list):

1. **Local copies:** filename/content search over `~/gitland/vishvAsa` sites
   and the granthasaṅgrahaH PDF library
   (`/media/vvasuki/vData/text/granthasangrahaH/...`, sidecar `.pdf.txt` OCR
   usually sits beside the PDF). No hit under the exact title often means the
   work survives only embedded (e.g. a mūla inside its own commentary file) —
   search content, not just filenames.
2. **Canonical catalog:** `map.tsv` (above) via
   `python -m doc_curation.hugo_site.catalog.check_sheet --q '<regex>'`
   (rows are `vv-pdfs:<rel-path>` / `indike:<node>` → archive URL → site path).
3. **Books Sheet (personal log + legacy map):**
   <https://docs.google.com/spreadsheets/d/1YTU1e2CIeUXqsu06z_pfugpt3lkMeXeZLbLauOtksCQ/edit?gid=1755855185#gid=1755855185>
   ("चित्राणि पुस्तकानि कथाः"). Tabs: `जाल-ग्रन्थाः` (gid `1755855185`, online
   books — archive.org/details URLs in the `सङ्केतः` column),
   `map` (legacy ~15k-row source→archive→site mapping, predecessor of
   `map.tsv`), `अकाल्पनिकग्रन्थाः` / `काल्पनिकग्रन्थाः` (reading logs).
   Read via Sheets API v4 with
   `Credentials.from_authorized_user_file("~/gitland/vvasuki-git/sysconf/kunchikA/google/proofing/tokens.json")`;
   search **all** tabs with roman + Devanagari needles. Verify any hit before
   trusting it — `map.tsv`, not this Sheet, is canonical for site mappings.
4. **archive.org itself:** `ia search` with plain words works best
   (`ia search "sudhivilocana"`, `ia search "pitrmedha"`; field syntax like
   `title:...` often returns empty — fall back to the advancedsearch API:
   `https://archive.org/advancedsearch.php?q=...&fl[]=identifier&fl[]=title&output=json`).
   Probe guessed identifiers with `ia metadata <id>` (`{}` = does not exist).
   Also grep sibling `_index.md` files for existing
   `Source: [..](https://archive.org/details/..)` lines before inventing a URL.
5. **If a local granthasaṅgrahaH PDF exists but no archive.org item:** upload
   it (seed the new item first with a single file + clean ASCII metadata to
   avoid the spam filter, then `archive_utility.update_item()`), link it as
   `Source: [..](https://archive.org/details/<id>)` at the top of the md /
   `_index.md`, and append the `map.tsv` row (one row per source book, site
   root page, `map_source = LLM-<actual-model>`).

## Markdown deduplication

When a raw etext dump (e.g. `sanskrit/raw_etexts`, `sanskrit/telugu-texts`, ebhAratI sampat) overlaps `vishvAsa/*/{content,static}` repos: fingerprint, triage, and either delete, keep as a named variant, or migrate — never leave two clean copies of one text.

- **Scope to real files only:** exclude submodule paths — filter with `git ls-files -s` (drop mode `160000` entries) so submodule checkouts underneath (e.g. `kAvyam/gadyam/adhyeta-data`, `mixed/vishvAsa/*`, `vyAkaraNam/*`) are never touched.
- **Triage pipeline:** Winnowing fingerprint against vishvAsa content for a match table; word-level Jaccard/containment is authoritative for sandhi/orthographic variants (char-shingle under-reports); manually verify every cluster below ~85% before deleting.
- **Disposition:** duplicate of existing clean text → delete the dump original; slight variant → keep as a named variant (below); text missing from vishvAsa → add to the appropriate repo (mark `[[TODO: Proofread]]` if it needs proofreading), then delete the original.
- **Variant mūla location/naming** (the variant lives in the same folder as the canonical text):
  - Canonical edition: `<work>/sarva-prastutiH/NN.md` (+ `_index.md`), e.g. `shAktam/kAlikA-purANam/sarva-prastutiH/`.
  - **Preferred: integrate into `sarva-prastutiH` as an alternate mūla block** inside `<details><summary>सर्वाष् टीकाः</summary>` — see the `commentary-translation` skill for the variant-edition interleaving procedure, variant-only-text clusters, and the `_index.md` interleaving report block.
  - Single-file variant recension: `<name>_alt.md` beside the canonical files, e.g. `shAktam/kAlikA-purANam/alt.md` (Muktabodha e-text) — when per-verse integration is infeasible.
  - Multi-file variant recension: `<name>_alt/` directory, e.g. `upapurANam/vaisnava_brhannaradapurana_alt/`.
  - Related excerpt kept next to its parent: `<parent>-mAhAtmyam_alt/`, e.g. `shAktam/devI-bhAgavata-mAhAtmyam_alt/`.
- **Placement:**
  - Vaiṣṇava upapurāṇas → `purANam_vaiShNavam/content/upapurANam/`.
  - An excerpt ≥99% contained in a larger work (and missing files vs it) → delete, not `_alt`.
  - Same-work variant recensions (word-J ~0.7 with cross-found verses) → canonical plus one `_alt`.
  - Near-identical same work (≥96%) → delete (git history preserves it).
  - Distinct mūla/aṅga/rahasya texts sharing a cluster → keep all.
  - Kosha OCR dumps → `indic-dict`, not vishvAsa.
- **Catalog follow-through:**
  - After moves/consolidations, repoint `map.tsv`: `indike_library --update-moved --map-source LLM-<model> --apply`.
  - Then run `doc_curation.hugo_site.audit [dirs...] --pramana-dups --check-catalog` for duplicate Pramāṇa citations and drifted site paths.
- **Commit hygiene:** see the `git` skill and AGENTS.md; additionally:
  - Work sequentially per target repo with `git commit --only` on exact paths.
  - When `content/` is behind `origin/content` or has unrelated dirty state, push via a temp `git worktree` off `origin/content`.

## Audio curation

Audio archiving and curation live in `~/gitland/sanskrit-coders/audio_curation` (editable in `~/gitland/python_venv`), built on `curation_utils.archive_utility` and `audio_utils.mp3_utility`.

- **Local storage layout:**
  - Archive staging base: `/media/vvasuki/vData/audio/curation/archive`
  - YouTube curation staging: `/media/vvasuki/vData/audio/curation/archive/yt-curation/<slug>`

### YouTube channel / playlist → archive.org

See `audio_curation_projects/shaastra_audio/archive_yt`, `audio_curation_projects/kannada_audio/archive_yt`, `audio_curation_projects/archive_yt_misc`.

```python
import os
from audio_curation.scraping import youtube
from curation_utils import archive_utility

YT_BASE = "/media/vvasuki/vData/audio/curation/archive/yt-curation"
DESCRIPTION_BASE = (
    "श्रवणसौकर्याय-रक्ष्यमाणम् अत्र।\n"
    "भवद्योगदानं‌ काङ्क्ष्यते - https://sanskrit.github.io/groups/dyuganga/projects/audio/"
)

dest_dir = os.path.join(YT_BASE, "PISV")
youtube.get_all(
    url="https://www.youtube.com/@parankushacharinstituteofvedic/videos",
    dest_dir=dest_dir,
    postprocessor_args={"metadata": {"albumartist": "pisvTalks"}},
)
archive_utility.update_item(
    item_id="pisvTalks",
    dir_path=dest_dir,
    metadata={"title": "PISV Talks", "description": "पराङ्कुशाचार्य-वैदिक-शोध-संस्था-धारा-भाषणानि\n\n" + DESCRIPTION_BASE},
)
```

- `audio_curation.scraping.youtube.get_all()` wraps `yt-dlp`:
  - `FFmpegExtractAudio` → 32 kbps MP3, `ST_%(upload_date)s_%(title).50s` filenames, `playlistreverse`, `restrictfilenames`, 60–90 s randomized sleep intervals.
  - It tracks downloaded IDs incrementally in `<dest_dir>/ytdl-archive.txt`.
- Project runners like `shaastra_audio/archive_yt` group channels/playlists into functions supporting `actions=["download", "upload"]` and regex filtering (`channel_pattern` / `playlist_pattern`).
  - Add new channels/playlists there so periodic syncs stay centralized.
- **Archive.org new-item spam filter gotcha:**
  - Creating a brand-new item via S3 with URLs/non-ASCII in `description` can trigger `503 ... appears to be spam`.
  - Seed the new item first with a single file and clean ASCII metadata (`mediatype:audio`, `collection:opensource_audio`, `title`, `description`) via `ia upload`.
  - After that, `archive_utility.update_item()` uploads smoothly.

### YouTube auth / anti-bot settings

- Settings live in `audio_curation/scraping/youtube`.
- `COOKIE_FILE` is `audio_curation/scraping/.yt_cookies.local`, auto-used by `get_all()` when the file exists.
- `extractor-args` use `youtube:player-client=tv_embedded`.
- Update `yt-dlp` frequently if YouTube blocks extraction.

### Refreshing YouTube cookies

Needed when `Sign in to confirm you're not a bot` errors return. Stale cookies fail exactly like no cookies; do NOT trust file age/expiry dates — verify with a `skip_download` test on a failing video ID.

#### Step 1: log into YouTube in system Chrome

1. Log into YouTube in **system `google-chrome`** on this machine (`DISPLAY :1`).
2. Logins in the OpenCode in-app browser use a separate profile and do NOT land in `~/.config/google-chrome`.
3. After logging in, **open `youtube.com` in that same profile and confirm the avatar shows logged in**.
4. Session cookies like `LOGIN_INFO` are only set on a youtube.com visit; a bare Google/Gmail login is not enough.

#### Step 2: pick the right Chrome profile

1. Chrome has multiple profiles (`Default`, `Profile 1`, ... — see `Local State`).
2. Work in the profile that actually holds the YouTube login.

#### Step 3: extract the cookies

1. Most reliable is the **cookie-export extension** (avoids profile-guessing): in system chrome, install the **"Get cookies.txt LOCALLY"** extension, open `youtube.com` (avatar logged in), export, and save the file (e.g. `/tmp/opencode/yt_cookies_youtube.txt`).
2. Fallback CLI extraction from a specific profile (modern yt-dlp copies the locked SQLite DB, so quitting chrome first is usually unnecessary — quit only on `could not copy` errors):

```bash
~/gitland/python_venv/bin/python -c '
import http.cookiejar
from yt_dlp.cookies import extract_cookies_from_browser
jar = http.cookiejar.MozillaCookieJar("audio_curation/scraping/.yt_cookies.local")
for c in extract_cookies_from_browser("chrome", "Default"):
    jar.set_cookie(c)
jar.save(ignore_discard=True, ignore_expires=True)'
```

#### Step 4: confirm authenticated cookies

1. Confirm the new file contains authenticated cookies (`SAPISID`, `LOGIN_INFO`, `SID` for `.youtube.com`).
2. A logged-out profile exports ~17 youtube cookies with none of these.

#### Step 5: verify before restarting syncs

1. Verify with `yt-dlp --cookies <file> --skip-download <failing-video-URL>` before restarting any sync job.

#### Two classic cookie failure modes

1. `secretstorage` missing from the venv → yt-dlp cannot unlock the GNOME keyring, Chrome `v11` cookies silently export as garbage, and every video 403s; fix with `pip install secretstorage` (declared in `audio_curation/requirements.txt`).
2. Logged-out/stale profile → export has names but no real `SAPISID`/`LOGIN_INFO`/`SID` values.

Always verify values, not just names.

### Direct archive.org audio item management

- Use `audio_curation.archive_utility.ArchiveAudioItem(archive_id=..., repo_base=...)` (subclass of `curation_utils.archive_utility.ArchiveItem`).
- Methods: `update_from_dir(dry_run=...)`, `update_metadata(...)`, `update_mp3_metadata(...)`, `download_original_files(...)`, `delete_unaccounted_for_files(...)`, `delete_matching(pattern=..., dry_run=...)`.
- Example usage: `naaTTeri()` in `audio_curation_projects/shaastra_audio/archive_yt.py`.

### Git-backed & normalized audio repos

- For curated collections needing ID3 tag normalization, loudness normalization, or speed variants (`audio_utils.mp3_utility`), subclass `audio_curation.audio_repo.BaseAudioRepo` / `NonGitArchiveRepo`.
- Pair with `NormalizedRepo` / `SpeedFileRepo` and `ArchiveAudioItem`.
- Examples: `audio_curation_projects/shaastra_audio/sthaaneshvara/sthaaneshvara-bhaaShaNaani.py` and `audio_curation_projects/kaavya_audio/tiruppaavai_pravachanam.py`.

### Podcast RSS feeds

Repo: `~/gitland/sanskrit-coders/rss-feeds`.

- Request JSONs live at `feeds/<lang>/requestJsons/<name>.json` (`archiveIds`, `useArchiveOrder`, `filePattern`, `podcastTemplate`).
- Active/ongoing feeds are wired in `build_feeds.sh`.
- GitHub Actions `.github/workflows/build.yml` runs on push to `master` and daily at `05:30 UTC`.
- It publishes to the `auto-built-feeds` branch at `auto-built-feeds/<lang>/<name>.rss`.
- Static/manual feeds are wired in `manually_build_feeds.sh` (`feeds/<lang>/<name>.rss` on `master`).

#### Podcast feed generator (`audio_curation.podcast_rss`)

Pure-stdlib Python CLI in `~/gitland/sanskrit-coders/audio_curation/audio_curation/podcast_rss.py` (ported from the removed Scala `podcastFromRequest` in `db-interface`):

```bash
~/gitland/python_venv/bin/python -m audio_curation.podcast_rss \
  --request-json-path feeds/kn/requestJsons/melkote-scholars.json \
  --output-path auto-built-feeds/kn/melkote-scholars.rss
```

- Also accepts legacy `--requestJsonPath` / `--outputPath` flags and an optional `podcastFromRequest` subcommand.
- `rss-feeds` CI installs `audio_curation` with `pip install --no-deps git+https://github.com/sanskrit-coders/audio_curation.git`.

#### Podcasts catalog spreadsheet

Whenever adding a new podcast feed or archive.org audio collection, update the Google Sheet `https://docs.google.com/spreadsheets/d/1KMhtMaHCQpucqxH3aVcmYmPvQyV9vmunvckV2ARvD4M/edit?gid=0#gid=0`.

- Tab `Podcast-आवली`, columns `A:Q`: name, Base feed, Apple, Play, Stitcher, Tunein, File store, Archive publisher, Play Maintainer, Apple maintainer, Feed-generation site, Topic, Language, Videos, Last updated, YT conversion command, update command.
- Read/write via Google Sheets API v4 using the OAuth token `/home/vvasuki/gitland/vvasuki-git/sysconf/kunchikA/google/proofing/tokens.json`.
- Use `google.oauth2.credentials.Credentials.from_authorized_user_file(...)` + `googleapiclient.discovery.build("sheets", "v4", credentials=creds)`.

## Blog and mail-stream archives

- Archiving blogs (wordpress, medium, substack, mags etc.) — see `doc_curation_projects/blog/from_html.py`.
- Archiving mail streams (googlegroups, mailman) — see `doc_curation_projects/mail_stream_dumper.py`.
- Googlegroups archiving method — API first, scrape only where no API reaches:
  - No official API reads group message history: Directory/Groups Settings cover membership/settings for Workspace domains only (personal `@googlegroups.com` groups are ineligible; Settings excludes delivery) — evidence in the `comm` skill, Google Groups section.
  - Gmail API (`curation_utils.google.gmail` `list_threads`/`get_thread_messages`, query `list:<group>.googlegroups.com`) can incrementally archive only mail delivered to your inbox: member + Each/Digest/Abridged subscription, post-join, still in mailbox.
  - Gmail limits: Digest/Abridged bodies are bundles/summaries, not clean per-message threads; Each-email delivery is the clean case. No Gmail path exists for No-email subscriptions or non-member groups.
  - Selenium scrape (`doc_curation.mail_stream.google_groups.scrape_threads_backwards`) remains required for full-history backfill (incl. pre-membership), No-email subscriptions, and public non-member groups.
  - The scraper uses fresh unauthenticated browser profiles on public pages — keep it that way; never inject personal session cookies/profiles into archiving.
- Mailman lists need no browser: `doc_curation.mail_stream.mailman` scrapes Pipermail month/message pages over plain HTTP.

## Etext collection updates
1. Check the UT dharmashAstra library etexts https://sites.utexas.edu/sanskrit/resources/dharmasastra/ for new items.
   - New items are generally dumped to `/home/vvasuki/gitland/vishvAsa/kalpAntaram/content/dharmaH/nibandhaH`.
2. Call `doc_curation_projects/misc/sanskrit_docs.py`.
3. Call `/home/vvasuki/gitland/sanskrit-coders/doc_curation/doc_curation_projects/misc/muktabodha.py`.  
