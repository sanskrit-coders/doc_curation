"""Helper for safe, fast विश्वास-प्रस्तुतिः proofreading with guaranteed मूलम् invariance.

Workflow:
  1. Snapshot all ``मूलम्`` blocks across a book directory (optional — ``apply``
     also checks against pre-edit ``मूलम्`` blocks in the target file):

       python -m doc_curation.md.content_processor.vp_helper snapshot <dir_or_md> <snapshot.json>

  2. Dump all ``विश्वास-प्रस्तुतिः`` blocks of a chapter to a compact editable ``.txt`` file:

       python -m doc_curation.md.content_processor.vp_helper dump <chapter.md> <chapter.vp.txt>

  3. Apply edited ``.txt`` back into ``<chapter.md>``, record ``proofreader`` in
     TOML frontmatter, verify 100% byte-for-byte ``मूलम्`` invariance, and run
     ``ocr_helper.validate_proofread_markdown``:

       python -m doc_curation.md.content_processor.vp_helper apply <chapter.md> <chapter.vp.txt> \\
         --snapshot <snapshot.json> --proofreader "Gemini 4 Hydrogen"

  4. Verify ``मूलम्`` invariance against a snapshot at any time:

       python -m doc_curation.md.content_processor.vp_helper verify <dir_or_md> <snapshot.json>
"""

from __future__ import annotations

import argparse
import json
import re
from pathlib import Path
from typing import Iterable, Sequence

from doc_curation.md.content_processor import ocr_helper

VP_BLOCK_RE = re.compile(
  r"(<details(?:\s+open)?><summary>विश्वास-प्रस्तुतिः(?:\s*-\s*([^\n<]+))?</summary>\n\n)"
  r"(.*?)"
  r"(\n\n</details>)",
  re.S,
)

MULAM_BLOCK_RE = re.compile(
  r"<details(?:\s+open)?><summary>मूलम्(?:\s*-\s*[^\n<]+)?</summary>\n\n(.*?)\n\n</details>",
  re.S,
)

BLOCK_HEADER_RE = re.compile(r"^=== (\d{3,}) \| ([^\n]+) ===\s*$", re.M)


def extract_mulam_blocks(text: str) -> list[str]:
  """Return the exact raw body of every ``मूलम्`` details block in ``text``."""
  return [m.group(1) for m in MULAM_BLOCK_RE.finditer(text)]


def _iter_md_files(paths: Iterable[str | Path]) -> list[Path]:
  out: list[Path] = []
  for p in paths:
    path = Path(p)
    if path.is_dir():
      out.extend(sorted(path.rglob("*.md")))
    elif path.is_file():
      out.append(path)
    else:
      raise FileNotFoundError(f"Path not found: {path}")
  return out


def _snapshot_key(md_file: Path, root: Path | None = None) -> str:
  if root is not None:
    try:
      return str(md_file.resolve().relative_to(root.resolve()))
    except ValueError:
      pass
  return md_file.name


def snapshot_mulam(
  paths: str | Path | Sequence[str | Path],
  snapshot_path: str | Path | None = None,
) -> dict[str, list[str]]:
  """Snapshot all ``मूलम्`` block bodies for one or more Markdown files/directories.

  If a single directory is passed, keys are relative paths within that directory
  (matching filename for top-level files); otherwise keys are filenames.
  """
  root: Path | None = None
  if isinstance(paths, (str, Path)):
    p = Path(paths)
    if p.is_dir():
      root = p
    path_list: Sequence[str | Path] = [p]
  else:
    path_list = paths

  snap: dict[str, list[str]] = {}
  for md_file in _iter_md_files(path_list):
    text = md_file.read_text(encoding="utf-8")
    key = _snapshot_key(md_file, root=root)
    snap[key] = extract_mulam_blocks(text)

  if snapshot_path is not None:
    out = Path(snapshot_path)
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(json.dumps(snap, ensure_ascii=False, indent=2), encoding="utf-8")
  return snap


def _lookup_snapshot_entry(
  snap: dict[str, list[str]],
  md_file: Path,
  root: Path | None = None,
) -> list[str] | None:
  candidates = []
  if root is not None:
    candidates.append(_snapshot_key(md_file, root=root))
  candidates.append(md_file.name)
  candidates.append(str(md_file))
  for key in candidates:
    if key in snap:
      return snap[key]
  return None


def verify_mulam_invariance(
  md_path: str | Path,
  *,
  expected_mulams: Sequence[str] | None = None,
  snapshot_path: str | Path | None = None,
  snapshot_root: str | Path | None = None,
  text: str | None = None,
) -> int:
  """Verify byte-for-byte ``मूलम्`` equality and return the verified block count.

  Raises ``AssertionError`` pointing at the first differing block index on mismatch.
  """
  md_file = Path(md_path)
  actual = extract_mulam_blocks(text if text is not None else md_file.read_text(encoding="utf-8"))

  if expected_mulams is None and snapshot_path is not None:
    snap = json.loads(Path(snapshot_path).read_text(encoding="utf-8"))
    root = Path(snapshot_root) if snapshot_root is not None else None
    expected_mulams = _lookup_snapshot_entry(snap, md_file, root=root)
    if expected_mulams is None:
      raise KeyError(f"{md_file.name} not found in snapshot {snapshot_path}")

  if expected_mulams is None:
    raise ValueError("Provide either expected_mulams or snapshot_path")

  expected_list = list(expected_mulams)
  if len(actual) != len(expected_list):
    raise AssertionError(
      f"मूलम् block count mismatch in {md_file.name}: expected {len(expected_list)}, got {len(actual)}"
    )
  for idx, (exp, got) in enumerate(zip(expected_list, actual)):
    if exp != got:
      raise AssertionError(
        f"मूलम् mismatch in {md_file.name} at block {idx}:\n"
        f"  expected: {exp[:120]!r}\n"
        f"  actual:   {got[:120]!r}"
      )
  return len(actual)


def dump_vp_blocks(md_path: str | Path, out_path: str | Path | None = None) -> str:
  """Dump all ``विश्वास-प्रस्तुतिः`` blocks of ``md_path`` into compact editable text."""
  md_file = Path(md_path)
  txt = md_file.read_text(encoding="utf-8")
  blocks = list(VP_BLOCK_RE.finditer(txt))
  lines: list[str] = []
  for idx, m in enumerate(blocks):
    label = (m.group(2) or "").strip()
    vid = label.split()[0] if label else str(idx + 1)
    body = m.group(3)
    lines.append(f"=== {idx:03d} | {vid} ===")
    lines.append(body)
    lines.append("")
  dumped = "\n".join(lines)
  if out_path is not None:
    out_file = Path(out_path)
    out_file.parent.mkdir(parents=True, exist_ok=True)
    out_file.write_text(dumped, encoding="utf-8")
  return dumped


def parse_edited_vp_blocks(
  edited_text: str,
  *,
  preserve_verse_breaks: bool = True,
) -> dict[int, str]:
  """Parse a compact ``=== NNN | label ===`` dump back into ``{index: body}``.

  When ``preserve_verse_breaks`` is True, non-final non-empty lines receive two
  trailing spaces for Markdown hard line breaks (skipping blank paragraph dividers).
  """
  matches = list(BLOCK_HEADER_RE.finditer(edited_text))
  out: dict[int, str] = {}
  for i, m in enumerate(matches):
    idx = int(m.group(1))
    if idx in out:
      raise ValueError(f"Duplicate block index {idx:03d} in edited dump")
    start = m.end()
    end = matches[i + 1].start() if i + 1 < len(matches) else len(edited_text)
    body = edited_text[start:end].strip("\n")
    if preserve_verse_breaks and body:
      blines = body.split("\n")
      norm_lines = []
      for j, ln in enumerate(blines):
        stripped = ln.rstrip()
        if not stripped:
          norm_lines.append("")
        elif j < len(blines) - 1 and blines[j + 1].strip():
          norm_lines.append(stripped + "  ")
        else:
          norm_lines.append(stripped)
      body = "\n".join(norm_lines)
    out[idx] = body
  return out


def _ensure_proofreader_frontmatter(text: str, proofreader: str) -> str:
  """Ensure ``proofreader`` is listed in TOML ``+++`` frontmatter if present."""
  fm_match = re.match(r"^(\+\+\+\n)(.*?)(\n\+\+\+)", text, re.S)
  if not fm_match:
    return text
  fm_body = fm_match.group(2)
  if re.search(r"^\s*proofreader\s*=", fm_body, re.M):
    if proofreader in fm_body:
      return text
    # Append proofreader to existing TOML array if single-line array
    updated_fm = re.sub(
      r"^(\s*proofreader\s*=\s*\[[^\]]*?)(\s*\])",
      lambda m: (
        f'{m.group(1)}, "{proofreader}"{m.group(2)}'
        if m.group(1).rstrip().endswith('"') or m.group(1).rstrip().endswith("'")
        else f'{m.group(1)}"{proofreader}"{m.group(2)}'
      ),
      fm_body,
      count=1,
      flags=re.M,
    )
    return fm_match.group(1) + updated_fm + fm_match.group(3) + text[fm_match.end():]

  inserted = f'{fm_body}\nproofreader = ["{proofreader}"]'
  return fm_match.group(1) + inserted + fm_match.group(3) + text[fm_match.end():]


def apply_vp_blocks(
  md_path: str | Path,
  edited_path: str | Path,
  *,
  proofreader: str | None = "Gemini 4 Hydrogen",
  snapshot_path: str | Path | None = None,
  snapshot_root: str | Path | None = None,
  preserve_verse_breaks: bool = True,
  validate: bool = True,
  ignore_html_tags: Sequence[str] = ("details", "summary", "img", "br"),
  strict_markers: bool = True,
  check_headings: bool = True,
) -> dict:
  """Splice edited ``विश्वास-प्रस्तुतिः`` blocks back into ``md_path`` safely.

  Verifies exact block counts, 100% byte-for-byte ``मूलम्`` invariance (both
  against pre-edit file contents and against ``snapshot_path`` when given), and
  ``ocr_helper.validate_proofread_markdown`` BEFORE overwriting ``md_path``.
  """
  md_file = Path(md_path)
  orig_txt = md_file.read_text(encoding="utf-8")
  orig_mulams = extract_mulam_blocks(orig_txt)

  edited_raw = Path(edited_path).read_text(encoding="utf-8")
  edited = parse_edited_vp_blocks(
    edited_raw, preserve_verse_breaks=preserve_verse_breaks
  )
  blocks = list(VP_BLOCK_RE.finditer(orig_txt))
  if len(edited) != len(blocks):
    raise ValueError(
      f"Block count mismatch in {md_file.name}: edited has {len(edited)}, file has {len(blocks)}"
    )

  pieces: list[str] = []
  last = 0
  for idx, m in enumerate(blocks):
    if idx not in edited:
      raise ValueError(f"Missing block index {idx:03d} in {edited_path}")
    pieces.append(orig_txt[last:m.start(3)])
    pieces.append(edited[idx])
    last = m.end(3)
  pieces.append(orig_txt[last:])
  new_txt = "".join(pieces)

  if proofreader:
    new_txt = _ensure_proofreader_frontmatter(new_txt, proofreader)

  # Always verify pre-edit मूलम् invariance before writing
  mulams_verified = verify_mulam_invariance(
    md_file, expected_mulams=orig_mulams, text=new_txt
  )
  # Also verify against external snapshot if provided
  if snapshot_path is not None:
    verify_mulam_invariance(
      md_file,
      snapshot_path=snapshot_path,
      snapshot_root=snapshot_root,
      text=new_txt,
    )

  flags: list = []
  ok = True
  if validate:
    res = ocr_helper.validate_proofread_markdown(
      new_txt,
      ignore_html_tags=tuple(ignore_html_tags),
      strict_markers=strict_markers,
      check_headings=check_headings,
    )
    ok = bool(res["ok"])
    flags = list(res.get("flags", []))
    if not ok:
      bad = {
        k: v
        for k, v in res.items()
        if v and k not in ("chars", "found_pages", "ok", "flags")
      }
      raise AssertionError(f"Validation failed for {md_file.name}: {bad}")

  md_file.write_text(new_txt, encoding="utf-8")
  return {
    "file": str(md_file),
    "blocks": len(blocks),
    "mulams_verified": mulams_verified,
    "flags": flags,
    "ok": ok,
  }


def _build_arg_parser() -> argparse.ArgumentParser:
  parser = argparse.ArgumentParser(
    description="Dump, apply, snapshot, and verify विश्वास-प्रस्तुतिः blocks safely."
  )
  sub = parser.add_subparsers(dest="cmd", required=True)

  p_snap = sub.add_parser("snapshot", help="Snapshot मूलम् blocks to JSON")
  p_snap.add_argument("target", help="Markdown file or directory")
  p_snap.add_argument("snapshot_json", help="Output JSON snapshot path")

  p_dump = sub.add_parser("dump", help="Dump विश्वास-प्रस्तुतिः blocks to editable text")
  p_dump.add_argument("md_path", help="Source Markdown file")
  p_dump.add_argument("out_path", help="Destination .txt file")

  p_apply = sub.add_parser("apply", help="Apply edited dump back into Markdown")
  p_apply.add_argument("md_path", help="Target Markdown file")
  p_apply.add_argument("edited_path", help="Edited .txt dump file")
  p_apply.add_argument("--snapshot", default=None, help="Optional मूलम् snapshot JSON")
  p_apply.add_argument(
    "--proofreader",
    default="Gemini 4 Hydrogen",
    help="Proofreader name for frontmatter (pass empty string to skip)",
  )
  p_apply.add_argument(
    "--no-verse-breaks",
    action="store_true",
    help="Do not normalize two trailing spaces on non-final lines",
  )
  p_apply.add_argument(
    "--no-validate",
    action="store_true",
    help="Skip ocr_helper.validate_proofread_markdown check",
  )

  p_verify = sub.add_parser("verify", help="Verify मूलम् blocks against snapshot JSON")
  p_verify.add_argument("target", help="Markdown file or directory")
  p_verify.add_argument("snapshot_json", help="Snapshot JSON path")

  return parser


def main(argv: Sequence[str] | None = None) -> int:
  args = _build_arg_parser().parse_args(argv)
  if args.cmd == "snapshot":
    snap = snapshot_mulam(args.target, args.snapshot_json)
    total = sum(len(v) for v in snap.values())
    print(f"Snapshotted {total} मूलम् blocks across {len(snap)} files -> {args.snapshot_json}")
    return 0
  if args.cmd == "dump":
    dumped = dump_vp_blocks(args.md_path, args.out_path)
    count = len(BLOCK_HEADER_RE.findall(dumped))
    print(f"Dumped {count} विश्वास-प्रस्तुतिः blocks from {Path(args.md_path).name} -> {args.out_path}")
    return 0
  if args.cmd == "apply":
    res = apply_vp_blocks(
      args.md_path,
      args.edited_path,
      proofreader=args.proofreader or None,
      snapshot_path=args.snapshot,
      preserve_verse_breaks=not args.no_verse_breaks,
      validate=not args.no_validate,
    )
    print(
      f"APPLIED & VERIFIED {Path(args.md_path).name}: {res['blocks']} VP blocks, "
      f"{len(res['flags'])} [[OLD|NEW]] flags, {res['mulams_verified']} मूलम् intact, ok={res['ok']}"
    )
    return 0
  if args.cmd == "verify":
    target = Path(args.target)
    root = target if target.is_dir() else None
    files = _iter_md_files([target])
    total = 0
    for f in files:
      total += verify_mulam_invariance(
        f, snapshot_path=args.snapshot_json, snapshot_root=root
      )
    print(f"VERIFIED {total} मूलम् blocks across {len(files)} files: 100% intact")
    return 0
  return 1


if __name__ == "__main__":
  raise SystemExit(main())
