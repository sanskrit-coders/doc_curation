---
name: archival-cataloging
description: Archives to and looks up archive.org items (ia CLI), curates audio/YouTube collections and podcast feeds (audio_curation), records source-to-site-page catalog mappings (map.tsv) for the vishvAsa Hugo site, deduplicates Markdown etext dumps against vishvAsa content, and archives blogs/mail streams. Use for archiving scans, audio/YouTube channels, blogs or mail streams, looking up an archive.org item, deduplicating etexts, or updating the catalog after a PDF/book conversion.
---

Archive.org work and the source-to-site-page catalog (venv: `~/gitland/python_venv`).

## Source-to-site-page catalog

The canonical catalog is the local Git-tracked TSV at `~/gitland/vishvAsa/vishvAsa.github.io/content/interests/private/pdf-lib/map.tsv` (replacing the legacy Google Sheet / Apps Script Web App).

- Column format, `source_path` key forms and `map_source` provenance values are documented in `~/gitland/sanskrit-coders/doc_curation/src/hugo_site/README.md` and `.../pdf-lib/README.md`; do not restate them here.
- All mutating subcommands in `~/.cargo/bin/hugo-site catalog` acquire an exclusive OS lock (`flock`) on `map.tsv.lock` and atomically swap via temp-file rename, so concurrent sessions cannot clobber each other.

Use `~/.cargo/bin/hugo-site` (Rust binary built from `~/gitland/sanskrit-coders/doc_curation/src/hugo_site/` + `src/bin/hugo_site.rs`) for site URL mapping (`md-to-site-path`), catalog keys (`catalog source-path`), `map.tsv` reads/writes, and bulk PDF matching:

```bash
site_path=$(~/.cargo/bin/hugo-site md-to-site-path "vedAH/content/yajuH/taittirIyam/brAhmaNam/file.md")
src_key=$(~/.cargo/bin/hugo-site catalog source-path "/media/vvasuki/vData/text/granthasangrahaH/.../book.pdf")
~/.cargo/bin/hugo-site catalog append --rows-json "[{\"source_path\":\"$src_key\",\"archive_urls\":\"https://archive.org/details/...\",\"site_path\":\"$site_path\",\"map_source\":\"LLM-gemini-4-neon\"}]"
```

### Rules

- **Tooling:**
  - Canonical binary: `~/.cargo/bin/hugo-site` (rebuild/reinstall with `cargo install --path ~/gitland/sanskrit-coders/doc_curation --bin hugo-site`).
  - Library sources live in `~/gitland/sanskrit-coders/doc_curation/src/hugo_site/` (`mod.rs`, `audit.rs`, `catalog_tsv.rs`, `tsv_store.rs`, `indike_library.rs`, `vv_pdf_library.rs`, `repo_ops.rs`, `search_console.rs`, `appscript_client.rs`).
- **`md-to-site-path` input:** a path relative to `~/gitland/vishvAsa` (or any path containing `/content/`); `_index.md`/`index.md` map to the directory URL.
- **One row per source book:**
  - Record exactly ONE row per source book, with `site_path` pointing at the book's ROOT page (the directory URL, e.g. `.../goldman/` from that directory's `_index.md`).
  - Never one row per chapter or file, even when a conversion spans many Markdown files.
- **`source_path` keys:** always build with `hugo-site catalog source-path` (forms: `vv-pdfs:<rel-path>` for granthasangrahaH PDFs, `ut-dharma:<slug>`, `muktabodha:<code>`, `indike:<node-path>`).
- **`map_source`:**
  - Must name the actual LLM model (`LLM-<model>`), never the harness or pipeline (see the catalog `README.md`).
  - Pass `--map-source LLM-<your-model>` when invoking CLI sync tools.
- **Catalog subcommands:** `read`, `append`, `update-site-paths`, `update-map-sources`, `delete-rows`, `clear-pending`, `migrate-pairs`.
- **Publish:** commit and push `vishvAsa.github.io/content/interests/private/pdf-lib/map.tsv` so the static browser at `https://vishvasa.github.io/interests/private/pdf-lib/browse/` serves updates immediately.
- **After moving/consolidating pages or interleaving commentaries:** always update `map.tsv` to point at the new live `site_path`.

### Commands

- **Inspect `map.tsv`:** `~/.cargo/bin/hugo-site catalog check --tail 5` (or `--q <regex>`).
- **Bulk scan/sync local `granthasangrahaH` PDFs missing from `map.tsv`:** `~/.cargo/bin/hugo-site catalog vv-pdfs [--apply]`.
- **Bulk scan/sync `indike.org/pramana/` mappings cited in `vishvAsa` `_index.md` files:** `~/.cargo/bin/hugo-site catalog indike-sync --update-moved --map-source LLM-<your-model> [--apply]`.
- **Combined integrity & catalog audit:** `~/.cargo/bin/hugo-site audit [dirs...] --pramana-dups --check-catalog --check-catalog-urls`. It verifies:
  - zero Hugo URL collisions;
  - balanced `<details>` tags;
  - zero duplicate Pramāṇa citations across `vishvAsa`;
  - zero new/moved `indike:` drift;
  - zero multi-URL cells, dead on-disk `site_path` URLs, or cross-directory `vv-pdfs:` collision clusters in `map.tsv`.

## archive.org

Interact with archive.org through the `ia` command line or `curation_utils.archive_utility` programmatically.

### Accounts and `ia` configs

- Default `ia` identity is `@kashcid_vipashcit`; alternate identity is `@vishvas_vasuki` (<https://archive.org/details/@vishvas_vasuki/>).
- Config file paths and password notes live in the `keys` skill; pass `ia -c <file>` (or `config_file_path=...` in `ArchiveItem`) for the alternate identity rather than overwriting the default config.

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
   `~/.cargo/bin/hugo-site catalog check --q '<regex>'`
   (rows are `vv-pdfs:<rel-path>` / `indike:<node>` → archive URL → site path).
3. **Books Sheet (personal log + legacy map):**
   <https://docs.google.com/spreadsheets/d/1YTU1e2CIeUXqsu06z_pfugpt3lkMeXeZLbLauOtksCQ/edit?gid=1755855185#gid=1755855185>
   ("चित्राणि पुस्तकानि कथाः"). Tabs: `जाल-ग्रन्थाः` (gid `1755855185`, online
   books — archive.org/details URLs in the `सङ्केतः` column),
   `map` (legacy ~15k-row source→archive→site mapping, predecessor of
   `map.tsv`), `अकाल्पनिकग्रन्थाः` / `काल्पनिकग्रन्थाः` (reading logs).
   Read via Google Sheets API v4 using the proofing token in the `keys` skill;
   search **all** tabs with roman + Devanagari needles. Verify any hit before
   trusting  it — `map.tsv`, not this Sheet, is canonical for site mappings.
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

## Audio/video transcription (YouTube etc.)

- **Use YouTube captions when good enough:** Check and download YouTube-provided or auto-generated transcripts first without downloading audio or re-running speech-to-text wherever quality is sufficient (e.g., English videos or native-language talks not mis-detected by YouTube ASR).
  - Bulk channel/playlist fetcher: `~/gitland/python_venv/bin/python -m audio_curation.scraping.youtube_transcripts --channel-url <url> --raw-dir <dir> --out-dir <md_dir> [--rules <rules.json>] [--accepted-langs ta,sa] [--kaggle-accounts default,shruthi]`.
  - Pass `--kaggle-accounts` to rotate phone-verified Kaggle CPU batch kernels across separate VMs (zero GPU quota) whenever local IPs hit `/api/timedtext` rate limits.
  - Rust renderer (`audio_curation._core.render_transcript_tree_py` in `audio_curation/src/youtube_transcripts.rs`; VTT fallback `doc-curation youtube-transcripts vtt-to-md`): filters mis-detected languages and garbled/stub ASR, adds `[[M:SS]]` timestamps, and records pending episodes in `MISSING.md`.
  - Transcript Devanāgarification: transliterates Tamil (incl. Maṇipravāḷam via `sanscript::tamil::{transliterate_tamil,manipravaalify}`), Kannada, Telugu, and Malayalam (incl. titles, `MISSING.md`, and embedded quotes) to Devanāgarī.
- **Podcast transcript archive repos (`hindu-comm/podcasts`):**
  - Local checkouts: `~/gitland/hindu-comm/podcasts/<podcast-repo>` (GitHub: `https://github.com/hindu-comm/<podcast-repo>`; discovered by `~/.cargo/bin/github_helper` `status-all`/`push-all`).
  - Raw caption JSON cache: `/media/vvasuki/vData/audio/curation/archive/transcripts_raw/<podcast-repo>/`.
  - Śrīvaiṣṇava batch runner: `~/gitland/python_venv/bin/python -m audio_curation_projects.shaastra_audio.srivaishnava_transcripts` (`--build-catalogs`, `--fetch`, `--render`, `--push`).
- **Selective audio fallback:** Download audio (`yt-dlp -x --audio-format mp3 -o <out>.mp3 <url>`) and run ASR/LLM transcription (`video_curation` / Gemini / Kaggle) only when YouTube captions are missing, mis-detected, or too garbled (tracked per podcast in `MISSING.md`).
- **Clean & timestamp VTTs:** Deduplicate rolling VTT cue overlaps, strip timing/noise tags (`<c>`, `[Music]`), and insert `[[M:SS]]` (or `[[H:MM:SS]]`) at sentence or speaker-turn starts (e.g., `[[2:06]] ...`).
- **Store & structure:** Save in the relevant content or podcast transcript repo (not `/tmp`) with frontmatter (`unicode_script = "devanagari"` when Devanāgarī is present), a `Source: [YouTube (...)](<url>)` line, and logical `##/###/####` headings (bilingual with English in parentheses for non-English talks, e.g., `## अऱिमुगम् (Introduction)`).
- **Layout:**
  - For non-English or mixed-language talks needing translation, follow `commentary-translation` per section: `<details open><summary>मूलम्</summary>` followed immediately by `<details><summary>English</summary>` (blank lines around bodies; no `#` headings inside `<details>`).
  - For purely English transcripts, place timestamped paragraphs directly under section headings without a redundant `English` wrapper.
- **Script/transliteration:** Always Devanāgarify Tamil transcripts (as well as Kannada, Telugu, and Malayalam — including titles, `MISSING.md`, and embedded quotes in English talks) per the `website` and `transliteration` skills (`sanscript`), never leaving native Tamil/Dravidian script unless explicitly required; preserve Sanskrit terms faithfully.
- **Long audio / pending passes:** For long non-English audio, chunk (`<= 45 s` per `video-making` skill or VTT-grounded LLM chunks); if an LLM pass or cleanup is pending, record a `<details><summary>TODO: Pending</summary>` block (do not claim done).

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
  - Then run `~/.cargo/bin/hugo-site audit [dirs...] --pramana-dups --check-catalog` for duplicate Pramāṇa citations and drifted site paths.
- **Commit hygiene:** see the `git` skill and `AGENTS.md` (work sequentially per target repo with `git commit --only` on exact paths in the shared checked-out `content/` directory — never push from a temp `git worktree`).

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

- `audio_curation.scraping.youtube.get_all()` wraps `yt-dlp` and tracks IDs in `<dest_dir>/ytdl-archive.txt`; settings and classic cookie failure modes live in `~/gitland/sanskrit-coders/audio_curation/README.md` ("YouTube scraping & cookies").
- Project runners like `shaastra_audio/archive_yt` group channels/playlists into functions supporting `actions=["download", "upload"]` and regex filtering (`channel_pattern` / `playlist_pattern`).
  - Add new channels/playlists there so periodic syncs stay centralized.
- **Archive.org new-item spam filter gotcha:**
  - Creating a brand-new item via S3 with URLs/non-ASCII in `description` can trigger `503 ... appears to be spam`.
  - Seed the new item first with a single file and clean ASCII metadata (`mediatype:audio`, `collection:opensource_audio`, `title`, `description`) via `ia upload`.
  - After that, `archive_utility.update_item()` uploads smoothly.
- **Safe filenames:** archive.org filenames must be ASCII-safe (no spaces or special chars like `! | : ' – ｜`). Replace spaces/separators with `_` (collapse repeats), keep only `[A-Za-z0-9._-]`. With `yt-dlp` use `--restrict-filenames` and/or post-sanitize before upload (e.g. `20261219-rgWhwHSd4ZY-Vadakalai_VS_Thenkalai_Debate_Settled_Varun_Talks.mp3`).

### Own-channel video archive (`vishvasa-videos` item + `yt-map.tsv`)

- **Item:** `vishvasa-videos` (`https://archive.org/details/vishvasa-videos`, `mediatype:movies`) holds compact 720p-class survival copies of our own public `@vishvasv` videos (e.g. for India-geo-blocked titles like `cQFMsOI0q8I`, whose local master was uploaded directly).
- **Format:** download a **720p-class compact MP4** (so regular editor/screencast text and slides remain legible) with `yt-dlp --remote-components ejs:github -f "bv+ba[language_preference>=10]/bv+ba/b" -S "res:720,+tbr" --merge-output-format mp4`.
  - `-S "res:720,+tbr"` targets 720p (landscape and portrait), picking the smallest codec/bitrate at ≤720p or falling back when lower; `language_preference>=10` avoids auto-dubbed tracks.
  - Verify duration/streams with `ffprobe`, then upload via `ia upload vishvasa-videos <file> --remote-name="<dir>/<YYYY-MM-DD>_<yt-id>.mp4"`.
  - To upgrade legacy 144p rows in `yt-map.tsv`, run `video_curation archive-upgrade` (`--dir-filter` / `--limit` / `--sync-map`).
- **Order & grouping:** process in **reverse chronological** order (`publishedAt` desc; Data API `videos.list` batches of 50).
  - Group under `<main-playlist-slug>/` remote-name directories (main = smallest containing playlist, ASCII slug of its title; `no-playlist` fallback when in none).
- Prefix every filename in dated archive.org items (`vishvasa-videos` and any public-statements / clip-and-screenshot archive items) with `<YYYY-MM-DD>_` (the `publishedAt` / tweet creation / capture date) so alphabetical listing within each directory preserves chronological order; rename earlier uploads with `ia move` + map update.
- Never upload unredacted PII (DOB, street addresses, personal phone numbers) or private chat screenshots to public archive.org items; upload redacted screenshots only and keep raw originals solely in the private `rahaH/vishvAsaH/artha/track/YT/` bundle.
  - Slashed remote names are preserved by IA (`ia list` confirms); move earlier flat uploads with `ia move vishvasa-videos/<old> vishvasa-videos/<dir>/<old>`.
- **Scope:** public videos only — never upload `unlisted`/`private` titles to this public item.
  - India-blocked public titles that `yt-dlp` cannot fetch are logged as failures and need a local-master upload instead.
  - Bulk runs (~hundreds of videos) trigger YouTube's bot wall without cookies; pass refreshed `--cookies` (cookie path and refresh steps in the `keys` skill) and keep workers low.
  - Even with cookies, YouTube rate-limits the session after ~200 downloads ("rate-limited for up to an hour"); rerun after a cooldown (with `--sleep-requests 1`) — the map makes each pass resumable, archiving ~170–190 more per pass.
- **Map & index:** one row per archived video in `~/gitland/vishvAsa/vishvAsa.github.io/content/conversations/YT/private/yt-map.tsv`.
  - Columns: `yt_id`, `yt_url`, `archive_urls` (item page), `archive_file` (remote path incl. playlist dir), `site_path` (vishvAsa MD mentioning the ID, if any), `title`, `map_source`, `Pending`.
  - Append the row only after `ia upload` succeeds; resumable runs skip IDs already in the map.
- **Sync & dynamic MD index:** upload updated `yt-map.tsv` to the item (`ia upload vishvasa-videos .../yt-map.tsv --remote-name="yt-map.tsv"`).
  - `~/gitland/vishvAsa/vishvAsa.github.io/content/conversations/YT/private/archive_index.md` (`https://vishvasa.github.io/conversations/YT/private/archive_index/`) renders a playlist-sectioned index (each video with date, title, and archive/YouTube/site links) directly from `yt-map.tsv`.

### Evidentiary source bundles for published critiques (`BSA § 63`)

- Store private pre-suspension/ephemeral evidence bundles (unredacted tweet screenshots/JSONs, WhatsApp clips, court captures, `yt-dlp` copies, `wayback_saves.tsv`) under `~/gitland/vishvAsa/rahaH/vishvAsaH/artha/track/YT/<YYYY>-<topic>/`.
  - Moved from legacy `~/Dropbox/rahaH/documents/track/YT/`; never keep them in `/tmp` or public `vishvAsa.github.io`.
- Use the retained Rust CLI (`doc-curation legal`, built from `~/gitland/sanskrit-coders/doc_curation`):
  - `doc-curation legal archive-urls --urls-file <file> --out <dir>/wayback_saves.tsv` — politely submits live public URLs to `https://web.archive.org/save/<url>` (`x.com` blocks Wayback HTTP `523`, making local JSON/PNG preservation essential).
  - `doc-curation legal sha256-manifest <dir>` — generates a `sha256sum -c`-compatible `SHA256SUMS.txt` over the entire bundle.
- Keep a summary note under `~/gitland/vishvAsa/rahaShTippanyaH/content/comm/legal/YT/<YYYY>-<topic>/`.
- **Android phone capture (`adb` / `scrcpy`):** if `adb devices` is empty, prompt the user with the USB debugging steps:
  1. **Settings** → **About phone** (or **Software information** / **OS version**) → tap **Build number** 7 times.
  2. **Settings** → **System** (or **Additional settings**) → **Developer options** → enable **USB debugging**.
  3. Connect via a data-capable USB cable, switch USB mode to **File Transfer** if needed, unlock screen, and tap **Allow** on the *"Allow USB debugging?"* RSA dialog.
  4. Pull files from `/sdcard/Download`, `/sdcard/Pictures/Screenshots`, `/sdcard/Android/media/com.whatsapp/` (`adb pull`) and record screen with `scrcpy --record=<out>.mp4` (hard-redacting any personal phone numbers before public/unlisted upload; keep raw originals in `rahaH/vishvAsaH/artha/track/YT/`).

### YouTube auth & refreshing cookies

- Cookie file path, Chrome cookie extraction, and verification steps live in the `keys` skill (classic `secretstorage` vs. logged-out Chrome failure modes live in `audio_curation/README.md`).
- Update `yt-dlp` frequently if YouTube blocks extraction; stale cookies fail like no cookies — never trust file age/expiry dates without a `--skip-download` test.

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

- Whenever adding a new podcast feed or archive.org audio collection, update tab `Podcast-आवली` of `https://docs.google.com/spreadsheets/d/1KMhtMaHCQpucqxH3aVcmYmPvQyV9vmunvckV2ARvD4M/edit?gid=0#gid=0`.
- Column schema (`A:Q`) lives in `~/gitland/sanskrit-coders/rss-feeds/README.md` ("Podcasts catalog spreadsheet"); access via Google Sheets API v4 using the `keys` skill.

## Blog and mail-stream archives

- Archiving blogs (wordpress, medium, substack, mags etc.) — targets live in `doc_curation_projects/blog/targets.toml` (no Python runner; `from_html.py` was deleted).
- Add new publications to `targets.toml` as data entries (`[[substack]]`, `[[wordpress]]`, `[[wordpress_monthly]]`, `[[blogspot]]`, `[[rss]]`, `[[mags]]`; dead targets keep `enabled = false` + `note`), never as code.
- Run via Rust CLI (`doc_curation::blog::targets`):
  - List/counts: `doc-curation blog dump-targets --config doc_curation_projects/blog/targets.toml --list`.
  - Section run: `--section substack|wordpress|wordpress-monthly|blogspot|rss|substack-fix|mags [--dry-run]`.
  - Ad-hoc single Substack: `doc-curation blog substack-dump|substack-fix --url … --dir-path …`.
- Word-cloud entries in `targets.toml` still use `md_curation` Python `library.dump_word_cloud` with `word_cloud_stop_words`/`word_cloud_dest_path`.
- Archiving mail streams (googlegroups, mailman, ramanuja.org) — run `doc-curation mail-stream mailman|google-groups|ramanuja-org` (`doc_curation::mail_stream::{projects,ramanuja_org}`).
- Mailman lists need no browser: `doc_curation::mail_stream::mailman` scrapes Pipermail month/message pages over plain HTTP.

### Google Groups: API vs. Selenium archiving

- **API first, scrape only where no API reaches.**
- No official API reads group message history: Directory/Groups Settings cover membership/settings for Workspace domains only (personal `@googlegroups.com` groups are ineligible; Settings excludes delivery) — evidence in the `comm` skill, Google Groups section.
- **Gmail API incremental archiver** (`doc_curation::mail_stream::gmail_groups` + `curation_utils::google::gmail`):
  - Archives Each-email subscribed groups (managed or not), deduplicates by RFC `message_id` / `gmail_id` + legacy Selenium banners, and emits reconciler-compatible files.
  - Digest/Abridged bundles are skipped by default (`include_digests` overrides); No-email subscriptions and non-member groups have no Gmail mail to fetch.
- **Browser/Selenium scrape** (`doc_curation::mail_stream::google_groups::scrape_threads_backwards`) remains required for full-history backfill (incl. pre-membership), No-email subscriptions, and public non-member groups.
  - Uses fresh unauthenticated browser profiles on public pages — never inject personal session cookies/profiles into archiving.

## WhatsApp & Chat Archives

- Store dated WhatsApp database & text dumps under `/media/vvasuki/vData/text/whatsapp/<YYYY-MM-DD>/` (`0700` dir, `0600` DB files — never leave decrypted databases in `/tmp` or git; sibling Discord dumps live under `/media/vvasuki/vData/text/discord/dump/`).
- Pull `/sdcard/Android/media/com.whatsapp/WhatsApp/Databases/msgstore.db.crypt15` and `Backups/wa.db.crypt15` via `adb pull`, and decrypt with `wa-crypt-tools` (`wadecrypt`) in a disposable venv using `[whatsapp].backup_key_64` (`keys` skill).
- Optionally export resolved per-chat `.txt` transcripts (`jid_map` + `wa.db` + Google Contacts) alongside `msgstore.db` and `wa.db` for fast `rg`/text analysis.

## Etext collection updates
1. Check the UT dharmashAstra library etexts https://sites.utexas.edu/sanskrit/resources/dharmasastra/ for new items.
   - New items are generally dumped to `/home/vvasuki/gitland/vishvAsa/kalpAntaram/content/dharmaH/nibandhaH`.
2. Run `doc-curation sanskrit-docs` (`doc_curation::scraping::misc_sites::sanskrit_documents::markdownify_all`).
3. Run `doc-curation muktabodha-update --zip-path ~/Downloads/muktalib_IAST_download_*.zip` (`doc_curation::scraping::misc_sites::muktabodha::update_from_download`).
