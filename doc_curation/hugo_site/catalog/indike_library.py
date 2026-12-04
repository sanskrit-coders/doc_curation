"""Discover indike.org/pramana sources cited in vishvAsa _index.md files and sync them to the pdf-lib catalog sheet."""
from __future__ import annotations

import argparse
import logging
import os
import re
import urllib.error
from pathlib import Path
from typing import Iterable, Sequence

from doc_curation.hugo_site import VISHVASA_DIR, md_to_site_path
from doc_curation.hugo_site.catalog import appscript_client, get_catalog_source_path, tsv_store

PRAMANA_URL_RE = re.compile(r"https?://indike\.org/pramana/([A-Za-z0-9._!*~@\-]+)")
DEFAULT_MAP_SOURCE = "LLM-gemini-4-neon"

# Mantra-level Kṛṣṇa-Yajurveda Saṃhitā citations roll up to ONE row per source work.
DEFAULT_VEDA_ROLLUPS: tuple[tuple[str, str], ...] = (
  (
    "in.veda.samhita.krsnayajur*kathaka",
    "vedAH_yajuH/content/kAThakam/kaTha-kapiShTalAH/saMhitA/sarva-prastutiH/_index.md",
  ),
  (
    "in.veda.samhita.krsnayajur*maitrayani",
    "vedAH_yajuH/content/maitrAyaNIyam/saMhitA/sarva-prastutiH/_index.md",
  ),
  (
    "in.veda.samhita.krsnayajur*maitrayani*unaccented",
    "vedAH_yajuH/content/maitrAyaNIyam/saMhitA/sarva-prastutiH/_index.md",
  ),
)


def discover_indike_mappings(
  vishvasa_dir: str | os.PathLike[str] = VISHVASA_DIR,
  *,
  rollups: Sequence[tuple[str, str]] = DEFAULT_VEDA_ROLLUPS,
) -> dict[str, tuple[str, str]]:
  """Return ``{indike:<node>: (archive_url, site_path)}`` for all Pramāṇa works cited in ``vishvAsa``.

  Scans every ``<repo>/content/**/_index.md`` under ``vishvasa_dir`` and applies
  work-level rollups for mantra-granular Veda Saṃhitās whose root ``_index.md`` exists.
  """
  root = Path(vishvasa_dir)
  mappings: dict[str, tuple[str, str]] = {}
  rollup_prefixes = tuple(node + "." for node, _ in rollups)

  for repo_content in sorted(root.glob("*/content")):
    if not repo_content.is_dir():
      continue
    for idx_path in sorted(repo_content.rglob("_index.md")):
      try:
        txt = idx_path.read_text(encoding="utf-8", errors="ignore")
      except OSError:
        continue
      if "indike.org/pramana/" not in txt:
        continue
      rel = str(idx_path.relative_to(root))
      site_url = md_to_site_path(rel)
      for m in PRAMANA_URL_RE.finditer(txt):
        node = m.group(1).rstrip(").,;:]")
        if not node or node.startswith("api/"):
          continue
        if node.startswith(rollup_prefixes):
          continue
        url = f"https://indike.org/pramana/{node}"
        key = get_catalog_source_path(url)
        if key not in mappings or len(site_url) < len(mappings[key][1]):
          mappings[key] = (url, site_url)

  for node, rel in rollups:
    if (root / rel).exists():
      url = f"https://indike.org/pramana/{node}"
      key = get_catalog_source_path(url)
      mappings[key] = (url, md_to_site_path(rel))

  return mappings


def build_new_indike_rows(
  mappings: dict[str, tuple[str, str]],
  existing_source_paths: Iterable[str],
  *,
  map_source: str = DEFAULT_MAP_SOURCE,
) -> list[dict[str, str]]:
  """Return catalog row dicts for mappings not yet present in ``existing_source_paths``."""
  existing = set(existing_source_paths)
  return [
    {
      "source_path": key,
      "archive_urls": mappings[key][0],
      "site_path": mappings[key][1],
      "map_source": map_source,
    }
    for key in sorted(mappings)
    if key not in existing
  ]


def build_moved_indike_updates(
  mappings: dict[str, tuple[str, str]],
  sheet_rows: Iterable[dict[str, object]],
) -> dict[str, tuple[str, str]]:
  """Return ``{source_path: (old_site_path, new_site_path)}`` for rows whose live path changed."""
  moved: dict[str, tuple[str, str]] = {}
  for r in sheet_rows:
    sp = str(r.get("source_path", ""))
    if sp not in mappings:
      continue
    old_url = str(r.get("site_path", ""))
    new_url = mappings[sp][1]
    if old_url != new_url:
      moved[sp] = (old_url, new_url)
  return moved


def sync_indike_to_sheet(
  vishvasa_dir: str | os.PathLike[str] = VISHVASA_DIR,
  *,
  url: str | None = None,
  tsv_path: str | os.PathLike[str] | None = None,
  map_source: str = DEFAULT_MAP_SOURCE,
  chunk_size: int = 50,
  update_moved: bool = False,
  use_direct_sheets: bool = False,
  dry_run: bool = True,
  timeout: int = 180,
) -> dict[str, object]:
  """Discover ``indike:`` mappings under ``vishvasa_dir``, append missing rows, and optionally update moved ``site_path``s.

  Defaults to the local concurrency-safe ``map.tsv`` store (no spreadsheet / network required).
  Pass ``tsv_path`` to target a custom TSV file.
  """
  mappings = discover_indike_mappings(vishvasa_dir)
  use_tsv = url is None and not use_direct_sheets
  if use_tsv:
    sheet = tsv_store.read_tsv(tsv_path)
    backend = "map.tsv"
  elif use_direct_sheets:
    sheet = appscript_client.read_sheet_direct(tsv_path=tsv_path)
    backend = "map.tsv"
  else:
    try:
      sheet = appscript_client.get_sheet(url, timeout=timeout)
      backend = "appscript"
    except (TimeoutError, urllib.error.URLError) as exc:
      logging.warning("Apps Script GET failed (%s); falling back to local map.tsv.", exc)
      use_tsv = True
      sheet = tsv_store.read_tsv(tsv_path)
      backend = "map.tsv"

  sheet_rows = sheet.get("rows", [])
  existing = {r.get("source_path", "") for r in sheet_rows}
  to_add = build_new_indike_rows(mappings, existing, map_source=map_source)
  moved = build_moved_indike_updates(mappings, sheet_rows) if update_moved else {}
  result: dict[str, object] = {
    "discovered": len(mappings),
    "already_in_sheet": len(mappings) - len(to_add),
    "new_rows": len(to_add),
    "moved_rows": len(moved),
    "dry_run": dry_run,
    "backend": backend,
    "rows": to_add,
    "moved": moved,
  }
  if dry_run:
    return result

  responses = []
  if to_add:
    if use_tsv or use_direct_sheets:
      responses.append(tsv_store.append_rows(to_add, tsv_path=tsv_path))
    else:
      for i in range(0, len(to_add), chunk_size):
        chunk = to_add[i : i + chunk_size]
        try:
          resp = appscript_client.post_append_rows(url, chunk, timeout=timeout)
        except (TimeoutError, urllib.error.URLError) as exc:
          logging.warning("Apps Script POST failed on chunk %d (%s); finishing via local map.tsv.", i // chunk_size + 1, exc)
          result["backend"] = "map.tsv"
          responses.append(tsv_store.append_rows(to_add[i:], tsv_path=tsv_path))
          break
        responses.append(resp)
        if not resp.get("ok"):
          raise RuntimeError(f"post_append_rows failed on chunk {i // chunk_size + 1}: {resp}")
  if responses:
    result["responses"] = responses

  if update_moved and moved:
    upd_resp = tsv_store.update_site_paths(
      {sp: new_url for sp, (_, new_url) in moved.items()},
      tsv_path=tsv_path,
      dry_run=False,
    )
    result["update_response"] = upd_resp
  return result


def main(argv: Sequence[str] | None = None) -> int:
  ap = argparse.ArgumentParser(
    description="Sync indike.org/pramana mappings from vishvAsa _index.md files to pdf-lib/map.tsv."
  )
  ap.add_argument("--vishvasa-dir", default=VISHVASA_DIR)
  ap.add_argument("--tsv", default=None, help="Path to map.tsv (default: vishvAsa.github.io/.../pdf-lib/map.tsv).")
  ap.add_argument("--map-source", default=DEFAULT_MAP_SOURCE)
  ap.add_argument("--chunk-size", type=int, default=50)
  ap.add_argument("--timeout", type=int, default=180)
  ap.add_argument("--update-moved", action="store_true", help="Also update site_path in-place for moved Pramāṇa nodes.")
  ap.add_argument("--direct", action="store_true", help="Legacy flag (no-op; map.tsv is always read/written directly).")
  ap.add_argument("--apply", action="store_true", help="Write missing/moved rows to map.tsv.")
  args = ap.parse_args(argv)

  res = sync_indike_to_sheet(
    args.vishvasa_dir,
    tsv_path=args.tsv,
    map_source=args.map_source,
    chunk_size=args.chunk_size,
    update_moved=args.update_moved,
    use_direct_sheets=args.direct,
    dry_run=not args.apply,
    timeout=args.timeout,
  )
  print(
    f"Discovered {res['discovered']} indike: mappings "
    f"(already in sheet: {res['already_in_sheet']}, new: {res['new_rows']}, moved: {res['moved_rows']})."
  )
  for r in res["rows"][:10]:
    print(" ", r)
  if res["new_rows"] > 10:
    print(f"  ... ({res['new_rows'] - 10} more)")
  if res["moved_rows"]:
    for sp, (old_u, new_u) in list(res["moved"].items())[:10]:
      print(f"  MOVED {sp}: {old_u} -> {new_u}")
    if res["moved_rows"] > 10:
      print(f"  ... ({res['moved_rows'] - 10} more moved)")
  if args.apply and res.get("responses"):
    for idx, resp in enumerate(res["responses"], 1):
      print(f"  Chunk {idx}: {resp}")
  if args.apply and res.get("update_response"):
    print(f"  Updates: {res['update_response']}")
  return 0


if __name__ == "__main__":
  raise SystemExit(main())
