---
name: archival-cataloging
description: Archives to and looks up archive.org items (ia CLI, curation_utils.archive_utility), records source-to-site-page catalog mappings for the vishvAsa Hugo site (doc_curation.hugo_site + doc_curation.hugo_site.catalog), and archives blogs and mail streams. Use when archiving scans, blogs, or mail streams, looking up an archive.org item, or updating the spreadsheet catalog of a PDF/book conversion.
---

Archive.org work and the source-to-site-page catalog (venv: `~/gitland/python_venv`).

## Source-to-site-page catalog

The canonical catalog is the local Git-tracked TSV at `~/gitland/vishvAsa/vishvAsa.github.io/content/interests/private/pdf-lib/map.tsv` (replacing the legacy Google Sheet / Apps Script Web App). All mutating helpers in `doc_curation.hugo_site.catalog.tsv_store` acquire an exclusive OS lock (`fcntl.flock(LOCK_EX)`) on `map.tsv.lock` and atomically swap via `os.replace()`, so concurrent sessions cannot clobber each other.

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

- `hugo_site` lives at `doc_curation/hugo_site/` (site-level helpers like `md_to_site_path`, `VISHVASA_DIR`, `SITE_BASE`) and catalog tooling lives at `doc_curation/hugo_site/catalog/` (`get_catalog_source_path`, `tsv_store`, `appscript_client`, `check_sheet`, `vv_pdf_library`, `indike_library`) — always import via `doc_curation.hugo_site` / `doc_curation.hugo_site.catalog`, not top-level `hugo_site`.
- `md_to_site_path` takes a path relative to `~/gitland/vishvAsa` (or any path containing `/content/`);
  `_index.md`/`index.md` map to the directory URL.
- Record exactly ONE row per source book, with `site_path` pointing at the book's ROOT page
  (the directory URL, e.g. `.../goldman/` from that directory's `_index.md`) — never one
  row per chapter or file, even when a conversion spans many Markdown files.
- Always build `source_path` with `get_catalog_source_path()`: granthasangrahaH PDFs → `vv-pdfs:<rel-path>`;
  UT dharmashAstra etexts → `ut-dharma:<slug>`; Muktabodha etexts → `muktabodha:<code>`;
  Indike Pramāṇa sources → `indike:<node-path>`.
- Row columns in `map.tsv`: `source_path`, `archive_urls`, `site_path`, `map_source`, `Pending` (multi-URL cells are space-joined so every record is strictly 1 physical line).
- **`map_source` must name the actual LLM model, never the harness or pipeline:** Use `LLM-<model>` (e.g. `LLM-gemini-4-neon`, `LLM-gemini-4-hydrogen`, `LLM-claude-opus-4-6`, `LLM-crouton`), **not** harness names (`LLM-antigravity`, `LLM-agy`, `LLM-opencode`, `LLM-copilot`) or workflow labels (`LLM-zero-ocr`). Pass `--map-source LLM-<your-model>` when invoking CLI sync tools.
- Direct `map.tsv` helpers in `doc_curation.hugo_site.catalog.tsv_store` (also delegated from `appscript_client` when `url=None`): `read_tsv()`, `append_rows()`, `update_site_paths()`, `update_map_sources()`, `delete_rows_by_source_path()`, and `clear_pending()`. Commit and push `vishvAsa.github.io/content/interests/private/pdf-lib/map.tsv` so the static web browser at `https://vishvasa.github.io/interests/private/pdf-lib/browse/` serves updates immediately.
- Inspect `map.tsv` via CLI: `~/gitland/python_venv/bin/python -m doc_curation.hugo_site.catalog.check_sheet --tail 5` (or `--q <regex>`).
- Bulk scan/sync local `granthasangrahaH` PDFs missing from `map.tsv` via `doc_curation.hugo_site.catalog.vv_pdf_library` (`get_sheet_entries()`, `find_new_pdf_mappings()`, `sync_new_pdfs_to_sheet(dry_run=True)`).
- Bulk scan/sync `indike.org/pramana/` mappings cited in `vishvAsa` `_index.md` files via `doc_curation.hugo_site.catalog.indike_library` (`~/gitland/python_venv/bin/python -m doc_curation.hugo_site.catalog.indike_library --update-moved --map-source LLM-<your-model> [--apply]`). Whenever pages are moved, consolidated, or commentaries interleaved, always update `map.tsv` to point at the new live `site_path`.

## archive.org

Interact with archive.org through the `ia` command line (already configured) or
`curation_utils.archive_utility` programmatically.

## Blog and mail-stream archives

- Archiving blogs (wordpress, medium, substack, mags etc.) — see `doc_curation_projects/blog/from_html.py`.
- Archiving mail streams (googlegroups, mailman) — see `doc_curation_projects/mail_stream_dumper.py`.

## Etext collection updates
Check UT dharmashAstra library etexts https://sites.utexas.edu/sanskrit/resources/dharmasastra/ for new items, which are then generally dumped to  /home/vvasuki/gitland/vishvAsa/kalpAntaram/content/dharmaH/nibandhaH.  
Call doc_curation_projects/misc/sanskrit_docs.py  
Call /home/vvasuki/gitland/sanskrit-coders/doc_curation/doc_curation_projects/misc/muktabodha.py  
