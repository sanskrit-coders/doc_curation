---
name: archival-cataloging
description: Archives to and looks up archive.org items (ia CLI, curation_utils.archive_utility), records source-to-site-page catalog mappings for the vishvAsa Hugo site (doc_curation.hugo_site + doc_curation.hugo_site.catalog), and archives blogs and mail streams. Use when archiving scans, blogs, or mail streams, looking up an archive.org item, or updating the spreadsheet catalog of a PDF/book conversion.
---

Archive.org work and the source-to-site-page catalog (venv: `~/gitland/python_venv`).

## Source-to-site-page catalog

Use `doc_curation.hugo_site` for site URL mapping (`md_to_site_path()`) and `doc_curation.hugo_site.catalog` for catalog keys, sheet reads/writes, and bulk PDF matching:

```python
from doc_curation.hugo_site import md_to_site_path
from doc_curation.hugo_site.catalog import get_catalog_source_path
from doc_curation.hugo_site.catalog.appscript_client import post_append_rows

site_path = md_to_site_path("vedAH/content/yajuH/taittirIyam/brAhmaNam/file.md")
rows = [{
    "source_path": get_catalog_source_path("/media/vvasuki/vData/text/granthasangrahaH/.../book.pdf"),
    "archive_urls": "https://archive.org/details/...",
    "site_path": site_path,
    "map_source": "LLM-crouton",
}]
post_append_rows(None, rows)  # None uses default_script_url() (PDF_LIB_SCRIPT_URL > browse.html)
```

- `hugo_site` lives at `doc_curation/hugo_site/` (site-level helpers like `md_to_site_path`, `VISHVASA_DIR`, `SITE_BASE`) and catalog tooling lives at `doc_curation/hugo_site/catalog/` (`get_catalog_source_path`, `appscript_client`, `check_sheet`, `vv_pdf_library`) — always import via `doc_curation.hugo_site` / `doc_curation.hugo_site.catalog`, not top-level `hugo_site`.
- `md_to_site_path` takes a path relative to `~/gitland/vishvAsa` (or any path containing `/content/`);
  `_index.md`/`index.md` map to the directory URL.
- Post exactly ONE row per source book, with `site_path` pointing at the book's ROOT page
  (the directory URL, e.g. `.../goldman/` from that directory's `_index.md`) — never one
  row per chapter or file, even when a conversion spans many Markdown files.
- Always build `source_path` with `get_catalog_source_path()`: granthasangrahaH PDFs → `vv-pdfs:<rel-path>`;
  UT dharmashAstra etexts → `ut-dharma:<slug>`; Muktabodha etexts → `muktabodha:<code>`;
  Indike Pramāṇa sources → `indike:<node-path>`.
  (The appscript client re-normalizes on POST, so older bare paths still land in the new form.)
- Row keys: `source_path`, `archive_urls`, `site_path`, `map_source` (posted as the sheet's `userId`).
  The server sets `Pending="add"` for a new `source_path` and `"replace"` for an existing one.
- **`map_source` must name the actual LLM model, never the harness or pipeline:** Use `LLM-<model>` (e.g. `LLM-gemini-4-neon`, `LLM-gemini-4-hydrogen`, `LLM-claude-opus-4-6`, `LLM-crouton`), **not** harness names (`LLM-antigravity`, `LLM-agy`, `LLM-opencode`, `LLM-copilot`) or workflow labels (`LLM-zero-ocr`). Pass `--map-source LLM-<your-model>` when invoking CLI sync tools.
- Direct Sheets API helpers (bypass the Apps Script endpoint, which has no delete/in-place-update and can time out on large sheets): use `read_sheet_direct()`, `update_site_paths()`, `update_map_sources()`, `delete_rows_by_source_path()`, `delete_sheet_rows()`, and `clear_pending()` from `doc_curation.hugo_site.catalog.appscript_client` — they use the Sheets API v4 directly with the proofing OAuth tokens.
- Inspect the sheet via CLI: `~/gitland/python_venv/bin/python -m doc_curation.hugo_site.catalog.check_sheet --tail 5` (or `--q <regex>`).
- Bulk scan/sync local `granthasangrahaH` PDFs missing from the sheet via `doc_curation.hugo_site.catalog.vv_pdf_library` (`get_sheet_entries()`, `find_new_pdf_mappings()`, `sync_new_pdfs_to_sheet(dry_run=True)`).
- Bulk scan/sync `indike.org/pramana/` mappings cited in `vishvAsa` `_index.md` files via `doc_curation.hugo_site.catalog.indike_library` (`~/gitland/python_venv/bin/python -m doc_curation.hugo_site.catalog.indike_library --direct --update-moved --map-source LLM-<your-model> [--apply]`). Whenever pages are moved, consolidated, or commentaries interleaved, always update the catalog rows to point at the new live `site_path`.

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
