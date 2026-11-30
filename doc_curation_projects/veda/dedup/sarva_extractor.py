"""Extract orphaned inline `<details><summary>सर्वाष् टीकाः</summary>` blocks into missing static `sarvASh_TIkAH/` files."""
from __future__ import annotations

import argparse
import dataclasses
import glob
import pathlib
import re
from typing import Sequence

from doc_curation.md.content_processor.details.common import parse_top_level_details
from doc_curation.md.content_processor.include import seeker as include_seeker
from doc_curation.md.content_processor.include import transformer
from doc_curation.sanskrit.accent.us_converter import split_frontmatter_verbatim
from doc_curation_projects.veda.dedup.block_parser import (
  HostToken,
  group_mantra_units,
  tokenize_markdown_body,
)
from doc_curation_projects.veda.dedup.static_fixer import _parse_frontmatter_title
from doc_curation_projects.veda.yajuH.vaajasaneyi.dedup.section_parser import render_js_include_stub

_DEFAULT_HUGO_BASE = "/home/vvasuki/gitland/vishvAsa"
_NEWLEVEL_RE = re.compile(r"""\bnewlevelforh1=["'](\d+)["']""")


@dataclasses.dataclass
class _StagedSarva:
  fm: str
  blocks: list[tuple[str, str, str]]  # (inner_title, inner_body_stripped, raw_block)


def _heading_level_from_vp_tag(vp_raw: str, default: int = 4) -> int:
  m = _NEWLEVEL_RE.search(vp_raw)
  return int(m.group(1)) if m else default


def _format_toml_frontmatter(title: str) -> str:
  escaped = title.replace("\\", "\\\\").replace('"', '\\"')
  return f'+++\ntitle = "{escaped}"\n\n+++\n'


def _default_scan_roots(hugo_base_dir: str) -> list[pathlib.Path]:
  """Return existing `<hugo_base_dir>/vedAH*/{content,static}` directories in sorted order."""
  patterns = [f"{hugo_base_dir}/vedAH*/content", f"{hugo_base_dir}/vedAH*/static"]
  return [pathlib.Path(p) for pat in patterns for p in sorted(glob.glob(pat)) if pathlib.Path(p).is_dir()]


def discover_candidate_host_files(
  search_roots: Sequence[pathlib.Path] | None = None,
  *,
  hugo_base_dir: str = _DEFAULT_HUGO_BASE,
  exclude_path_substrings: Sequence[str] = (),
) -> list[pathlib.Path]:
  """Discover Markdown host files that mix `vishvAsa-prastutiH` includes with inline `सर्वाष् टीकाः`."""
  roots = list(search_roots) if search_roots is not None else _default_scan_roots(hugo_base_dir)
  candidates: list[pathlib.Path] = []
  seen: set[pathlib.Path] = set()
  for root in roots:
    if not root.is_dir():
      continue
    for fp in sorted(root.rglob("*.md")):
      if fp in seen or not fp.is_file() or fp.name == "file_list.md":
        continue
      fp_str = str(fp)
      if "/sarvASh_TIkAH/" in fp_str or any(ex in fp_str for ex in exclude_path_substrings):
        continue
      text = fp.read_text(encoding="utf-8")
      if "vishvAsa-prastutiH" in text and "सर्वाष् टीकाः" in text:
        seen.add(fp)
        candidates.append(fp)
  return candidates


def _extract_validated_inner_blocks(
  tokens: Sequence[HostToken],
  inline_indices: Sequence[int],
  host_fp: pathlib.Path,
  vp_url: str,
) -> list[tuple[str, str, str]]:
  """Parse and validate inner `<details>` blocks across one mantra unit's inline `सर्वाष् टीकाः` tokens."""
  extracted: list[tuple[str, str, str]] = []
  for idx in inline_indices:
    inl_body = tokens[idx].body.strip()
    if not inl_body:
      continue
    spans = parse_top_level_details(inl_body)
    cur = 0
    for a, b, inner_title, inner_body in spans:
      if inl_body[cur:a].strip():
        raise ValueError(f"Unexpected non-details content before '{inner_title}' in {host_fp} ({vp_url})")
      if "विनियोग" in inner_title or "अवतारिका" in inner_title:
        raise ValueError(f"Refusing to extract host-specific '{inner_title}' in {host_fp} ({vp_url})")
      extracted.append((inner_title.strip(), inner_body.strip(), inl_body[a:b].strip()))
      cur = b
    if inl_body[cur:].strip():
      raise ValueError(f"Unexpected trailing non-details content in {host_fp} ({vp_url})")
  return extracted


def _render_staged_sarva(staged: _StagedSarva, sarva_fp: pathlib.Path) -> str:
  body = "\n\n".join(raw_blk for _, _, raw_blk in staged.blocks)
  text = f"{staged.fm}\n{body}\n"
  if not include_seeker.has_balanced_tags(text):
    raise ValueError(f"Unbalanced HTML tags in generated {sarva_fp}")
  return text


def _stage_or_merge_sarva(
  sarva_fp: pathlib.Path,
  vp_fp: pathlib.Path,
  blocks: list[tuple[str, str, str]],
  pending_sarva: dict[pathlib.Path, _StagedSarva],
  created_order: list[pathlib.Path],
) -> tuple[bool, str | None]:
  """Create or append to staged missing `sarvASh_TIkAH` content; return `(ok, skip_reason)`."""
  if sarva_fp not in pending_sarva:
    if sarva_fp.exists():
      return False, f"sarva already exists at {sarva_fp}"
    vp_fm, _ = split_frontmatter_verbatim(vp_fp.read_text(encoding="utf-8"))
    vp_title = _parse_frontmatter_title(vp_fm)
    if not vp_title:
      raise ValueError(f"Missing title in {vp_fp}")
    staged = _StagedSarva(fm=_format_toml_frontmatter(vp_title), blocks=list(blocks))
    _render_staged_sarva(staged, sarva_fp)
    pending_sarva[sarva_fp] = staged
    created_order.append(sarva_fp)
    return True, None

  staged = pending_sarva[sarva_fp]
  existing_by_title = {title: body_norm for title, body_norm, _ in staged.blocks}
  additions: list[tuple[str, str, str]] = []
  for title, body_norm, raw_blk in blocks:
    prev_body = existing_by_title.get(title)
    if prev_body is None:
      existing_by_title[title] = body_norm
      additions.append((title, body_norm, raw_blk))
    elif prev_body != body_norm:
      return False, f"conflicting duplicate title '{title}' for staged {sarva_fp}"

  if additions:
    candidate = _StagedSarva(fm=staged.fm, blocks=[*staged.blocks, *additions])
    _render_staged_sarva(candidate, sarva_fp)
    pending_sarva[sarva_fp] = candidate
  return True, None


def _replace_inline_sarva_tokens(
  tokens: list[HostToken],
  inline_indices: Sequence[int],
  sarva_stub: str,
  sarva_url: str,
) -> None:
  """Replace inline `सर्वाष् टीकाः` token(s) cleanly with a collapsed `sarva_stub`."""
  first_idx = inline_indices[0]
  tokens[first_idx] = HostToken(kind="include", raw=sarva_stub, url=sarva_url)
  for extra_idx in inline_indices[1:]:
    tokens[extra_idx] = HostToken(kind="text", raw="")
    if extra_idx + 1 < len(tokens) and tokens[extra_idx + 1].kind == "text" and not tokens[extra_idx + 1].raw.strip():
      tokens[extra_idx + 1] = HostToken(kind="text", raw="")


def extract_missing_sarva_tikas(
  host_files: Sequence[pathlib.Path] | None = None,
  *,
  hugo_base_dir: str = _DEFAULT_HUGO_BASE,
  dry_run: bool = True,
  prefill: bool = True,
  transitive_roots: Sequence[pathlib.Path] | None = None,
  exclude_path_substrings: Sequence[str] = (),
) -> dict:
  """Extract orphaned inline commentary into missing `sarvASh_TIkAH/` files and wire `js_include`."""
  target_hosts = list(
    dict.fromkeys(
      host_files
      if host_files is not None
      else discover_candidate_host_files(hugo_base_dir=hugo_base_dir, exclude_path_substrings=exclude_path_substrings)
    )
  )

  pending_sarva: dict[pathlib.Path, _StagedSarva] = {}
  created_order: list[pathlib.Path] = []
  staged_hosts: list[tuple[pathlib.Path, str, set[str], int]] = []
  skipped: list[str] = []

  for host_fp in target_hosts:
    if any(ex in str(host_fp) for ex in exclude_path_substrings):
      continue
    raw = host_fp.read_text(encoding="utf-8")
    fm, body = split_frontmatter_verbatim(raw)
    tokens = tokenize_markdown_body(body)
    if "".join(t.raw for t in tokens) != body:
      raise ValueError(f"Non-lossless token roundtrip in {host_fp}")

    groups = group_mantra_units(tokens)
    new_sarva_urls: set[str] = set()
    stubs_inserted = 0

    for grp in groups:
      if not grp.is_vp_include or not grp.inline_tika_indices or grp.sarva_include_idx is not None:
        continue

      vp_url = grp.vp_include_url
      if any(ex in vp_url for ex in exclude_path_substrings):
        continue
      vp_fp_str = include_seeker.resolve_include_file_path(
        url=vp_url,
        hugo_base_dir=hugo_base_dir,
        current_file_path=str(host_fp),
      )
      if not vp_fp_str or not pathlib.Path(vp_fp_str).is_file():
        skipped.append(f"{host_fp}: unresolved VP {vp_url}")
        continue
      if "/vishvAsa-prastutiH/" not in vp_fp_str:
        skipped.append(f"{host_fp}: non-VP path {vp_fp_str}")
        continue

      blocks = _extract_validated_inner_blocks(tokens, grp.inline_tika_indices, host_fp, vp_url)
      if not blocks:
        skipped.append(f"{host_fp}: empty inline sarva body for {vp_url}")
        continue

      vp_fp = pathlib.Path(vp_fp_str)
      sarva_fp = pathlib.Path(vp_fp_str.replace("/vishvAsa-prastutiH/", "/sarvASh_TIkAH/", 1))
      ok, reason = _stage_or_merge_sarva(sarva_fp, vp_fp, blocks, pending_sarva, created_order)
      if not ok:
        skipped.append(f"{host_fp}: {reason}")
        continue

      sarva_url = vp_url.replace("/vishvAsa-prastutiH/", "/sarvASh_TIkAH/", 1)
      h_lvl = _heading_level_from_vp_tag(tokens[grp.vp_token_idx].raw)
      sarva_stub = render_js_include_stub(sarva_url, title="सर्वाष् टीकाः", collapsed=True, heading_level=h_lvl)
      _replace_inline_sarva_tokens(tokens, grp.inline_tika_indices, sarva_stub, sarva_url)
      new_sarva_urls.add(sarva_url)
      stubs_inserted += 1

    if stubs_inserted:
      new_host_text = f"{fm}{''.join(t.raw for t in tokens)}"
      if not include_seeker.has_balanced_tags(new_host_text):
        raise ValueError(f"Unbalanced HTML tags after editing {host_fp}")
      staged_hosts.append((host_fp, new_host_text, new_sarva_urls, stubs_inserted))

  updated_hosts: list[pathlib.Path] = [hfp for hfp, _, _, _ in staged_hosts]
  transitive_prefills: list[pathlib.Path] = []

  if not dry_run:
    for sarva_fp in created_order:
      sarva_text = _render_staged_sarva(pending_sarva[sarva_fp], sarva_fp)
      sarva_fp.parent.mkdir(parents=True, exist_ok=True)
      sarva_fp.write_text(sarva_text, encoding="utf-8")

    for host_fp, new_host_text, new_sarva_urls, stubs_inserted in staged_hosts:
      if prefill:
        new_host_text, prefill_cnt = transformer.surgical_prefill_content(
          new_host_text,
          str(host_fp),
          url_filter=lambda u, urls=new_sarva_urls: u in urls,
          hugo_base_dir=hugo_base_dir,
          only_if_empty=False,
          only_if_prefilled=False,
        )
        if prefill_cnt < stubs_inserted:
          raise ValueError(f"Expected at least {stubs_inserted} prefill updates in {host_fp}, got {prefill_cnt}")
        if not include_seeker.has_balanced_tags(new_host_text):
          raise ValueError(f"Unbalanced HTML tags after prefill in {host_fp}")
      host_fp.write_text(new_host_text, encoding="utf-8")

    if transitive_roots and updated_hosts:
      touched = transformer.surgical_prefill_transitive(
        list(transitive_roots),
        [str(p) for p in updated_hosts],
        hugo_base_dir=hugo_base_dir,
        skip_sources_with_empty_includes=False,
        only_if_prefilled=True,
        exclude_path_substrings=tuple(exclude_path_substrings),
        dry_run=False,
      )
      transitive_prefills = [pathlib.Path(p) for p in sorted(touched)]

  return {
    "created_sarva": created_order,
    "updated_hosts": updated_hosts,
    "transitive_prefills": transitive_prefills,
    "skipped": skipped,
  }


def main() -> None:
  """CLI entrypoint to detect and extract orphaned inline `सर्वाष् टीकाः` files."""
  parser = argparse.ArgumentParser(description=__doc__)
  parser.add_argument("--apply", action="store_true", help="Write new sarvASh_TIkAH files, update hosts, and refresh prefills.")
  parser.add_argument("--hugo-base", default=_DEFAULT_HUGO_BASE, help="Root directory containing vedAH* repositories.")
  parser.add_argument("--host", action="append", default=[], help="Specific host Markdown file(s) to process; defaults to auto-discovery.")
  parser.add_argument("--exclude", action="append", default=[], help="Path substring(s) to skip during discovery, extraction, and transitive prefill.")
  parser.add_argument("--no-prefill", action="store_true", help="Skip prefilling newly inserted sarvASh_TIkAH stubs and transitive containers.")
  args = parser.parse_args()

  hosts = [pathlib.Path(h) for h in args.host] if args.host else None
  trans_roots = None if args.no_prefill else _default_scan_roots(args.hugo_base)
  res = extract_missing_sarva_tikas(
    hosts,
    hugo_base_dir=args.hugo_base,
    dry_run=not args.apply,
    prefill=not args.no_prefill,
    transitive_roots=trans_roots,
    exclude_path_substrings=args.exclude,
  )
  print(f"created_sarva ({len(res['created_sarva'])}):")
  for p in res["created_sarva"]:
    print(" ", p)
  print(f"updated_hosts ({len(res['updated_hosts'])}):")
  for p in res["updated_hosts"]:
    print(" ", p)
  if res["transitive_prefills"]:
    print(f"transitive_prefills ({len(res['transitive_prefills'])}):")
    for p in res["transitive_prefills"]:
      print(" ", p)
  if res["skipped"]:
    print(f"skipped ({len(res['skipped'])}):")
    for s in res["skipped"]:
      print(" ", s)


if __name__ == "__main__":
  main()
