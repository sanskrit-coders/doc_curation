"""Map modified Vedic Markdown paths to resultant svara ``.babylon`` dictionary and cache rebuilds.

Implements the dictionary-regeneration and local-cache refresh steps of the
``accenting`` skill in a single idempotent CLI:

1. Infers every affected attested Vedic corpus (``ts``, ``tb``, ``tk``, ``ms``,
   ``ks``, ``rv``, ``av``, ``vs-m``, ``vs-k``, ``sb-m``, ``sb-k``) from modified
   file paths (including cross-śākhā hosted ``पद-पाठः (यान्त्रिकः - ...)`` blocks
   inside ``vedAH_Rk`` / ``vedAH`` / ``vedAH_yajuH``), explicit ``--corpora``,
   or ``--from-git``.
2. Optionally refreshes prefilled transitive ``js_include`` containers first via
   :func:`md_curation.content_processor.include.transformer.surgical_prefill_transitive`.
3. Runs the affected ``padasvara`` builders followed by a single batched
   ``prakrti_svara`` invocation under ``~/gitland/indic-dict/dict-curation``
   (writing only ``.babylon`` + ``README.md`` to ``stardict-sanskrit-kAvya/``).
4. Rebuilds ``VedicCorpusCounter`` (``vedic_corpus_counts_v1.pkl``) and, when
   applicable, ``UnifiedVedicLexicon`` (``unified_vedic_lexicon{,_sbm}.pkl``).

Example CLI invocation::

  ~/gitland/python_venv/bin/python -m doc_curation.sanskrit.accent.rebuild_dicts \\
    --from-git --sync-prefill --dry-run
"""

from __future__ import annotations

import argparse
import dataclasses
import os
from pathlib import Path
import re
import subprocess
import sys
from typing import Iterable, Sequence

try:
  from doc_curation import _core as _rust_core
except Exception:  # pragma: no cover
  _rust_core = None

# Pure path-mapping/command-planning primitives are ported to Rust
# (src/sanskrit/accent/rebuild_dicts.rs, bindings_vyutpatti.rs). This shell
# delegates to Rust when available and keeps Python fallbacks.
# Subprocess/git/cache rebuild orchestration remains Python glue.

DEFAULT_DICT_CURATION_DIR = "/home/vvasuki/gitland/indic-dict/dict-curation"
DEFAULT_KAVYA_DICT_ROOT = "/home/vvasuki/gitland/indic-dict/dicts/stardict-sanskrit-kAvya"
DEFAULT_HUGO_BASE_DIR = "/home/vvasuki/gitland/vishvAsa"

DEFAULT_PREFILL_ROOTS: tuple[str, ...] = (
    "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content",
    "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/static",
    "/home/vvasuki/gitland/vishvAsa/vedAH/content",
    "/home/vvasuki/gitland/vishvAsa/vedAH/static",
    "/home/vvasuki/gitland/vishvAsa/vedAH_Rk/content",
    "/home/vvasuki/gitland/vishvAsa/vedAH_Rk/static",
    "/home/vvasuki/gitland/vishvAsa/vedAH_sAma/content",
    "/home/vvasuki/gitland/vishvAsa/devaH/content",
)

DEFAULT_GIT_SCAN_REPOS: tuple[str, ...] = (
    "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/static",
    "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content",
    "/home/vvasuki/gitland/vishvAsa/vedAH/static",
    "/home/vvasuki/gitland/vishvAsa/vedAH/content",
    "/home/vvasuki/gitland/vishvAsa/vedAH_Rk/static",
    "/home/vvasuki/gitland/vishvAsa/vedAH_Rk/content",
)


@dataclasses.dataclass(frozen=True)
class CorpusDictSpec:
  """Mapping from a canonical Vedic corpus key to its Babylon dict builders."""

  key: str
  padasvara_module: str
  padasvara_args: tuple[str, ...]
  prakrti_key: str
  dict_names: tuple[str, ...]
  updates_unified_lexicon: bool = True


CORPUS_SPECS: dict[str, CorpusDictSpec] = {
    "ts": CorpusDictSpec(
        key="ts",
        padasvara_module="dict_curation_projects.conversion.babylon.dict_specific.veda.taittiriya",
        padasvara_args=(),
        prakrti_key="ts",
        dict_names=("kyv-ts-padasvara", "kyv-ts-prakRti-svara"),
        updates_unified_lexicon=True,
    ),
    "tb": CorpusDictSpec(
        key="tb",
        padasvara_module="dict_curation_projects.conversion.babylon.dict_specific.veda.taittiriya_brahmana",
        padasvara_args=("--corpus", "tb"),
        prakrti_key="tb",
        dict_names=("kyv-tb-pada-svara", "kyv-tb-prakRti-svara"),
        updates_unified_lexicon=False,
    ),
    "tk": CorpusDictSpec(
        key="tk",
        padasvara_module="dict_curation_projects.conversion.babylon.dict_specific.veda.taittiriya_brahmana",
        padasvara_args=("--corpus", "tk"),
        prakrti_key="tk",
        dict_names=("kyv-tk-pada-svara", "kyv-tk-prakRti-svara"),
        updates_unified_lexicon=False,
    ),
    "ms": CorpusDictSpec(
        key="ms",
        padasvara_module="dict_curation_projects.conversion.babylon.dict_specific.veda.krishna_yajur_ks_ms",
        padasvara_args=("--corpus", "ms"),
        prakrti_key="ms",
        dict_names=("kyv-ms-pada-svara", "kyv-ms-prakRti-svara"),
        updates_unified_lexicon=False,
    ),
    "ks": CorpusDictSpec(
        key="ks",
        padasvara_module="dict_curation_projects.conversion.babylon.dict_specific.veda.krishna_yajur_ks_ms",
        padasvara_args=("--corpus", "ks"),
        prakrti_key="ks",
        dict_names=("kyv-ks-pada-svara", "kyv-ks-prakRti-svara"),
        updates_unified_lexicon=False,
    ),
    "rv": CorpusDictSpec(
        key="rv",
        padasvara_module="dict_curation_projects.conversion.babylon.dict_specific.veda.rgveda",
        padasvara_args=(),
        prakrti_key="rv",
        dict_names=("rv-padasvara-dev", "rv-prakRti-svara-dev"),
        updates_unified_lexicon=True,
    ),
    "av": CorpusDictSpec(
        key="av",
        padasvara_module="dict_curation_projects.conversion.babylon.dict_specific.veda.atharva",
        padasvara_args=(),
        prakrti_key="av",
        dict_names=("av-padasvara", "av-prakRti-svara"),
        updates_unified_lexicon=True,
    ),
    "vs-m": CorpusDictSpec(
        key="vs-m",
        padasvara_module="dict_curation_projects.conversion.babylon.dict_specific.veda.madhyandina",
        padasvara_args=("--recension", "madhyandina"),
        prakrti_key="vs-m",
        dict_names=("syv-vs-m-padasvara", "syv-vs-m-prakRti-svara"),
        updates_unified_lexicon=True,
    ),
    "vs-k": CorpusDictSpec(
        key="vs-k",
        padasvara_module="dict_curation_projects.conversion.babylon.dict_specific.veda.madhyandina",
        padasvara_args=("--recension", "kanva"),
        prakrti_key="vs-k",
        dict_names=("syv-vs-k-padasvara", "syv-vs-k-prakRti-svara"),
        updates_unified_lexicon=True,
    ),
    "sb-m": CorpusDictSpec(
        key="sb-m",
        padasvara_module="dict_curation_projects.conversion.babylon.dict_specific.veda.shatapatha",
        padasvara_args=("--recension", "madhyandina"),
        prakrti_key="sb",
        dict_names=("syv-sb-m-pada-svara", "syv-sb-m-prakRti-svara"),
        updates_unified_lexicon=True,
    ),
    "sb-k": CorpusDictSpec(
        key="sb-k",
        padasvara_module="dict_curation_projects.conversion.babylon.dict_specific.veda.shatapatha",
        padasvara_args=("--recension", "kanva"),
        prakrti_key="sb-k",
        dict_names=("syv-sb-k-pada-svara", "syv-sb-k-prakRti-svara"),
        updates_unified_lexicon=True,
    ),
}

CORPUS_KEY_ALIASES: dict[str, str] = {
    "sb": "sb-m",
    "sbm": "sb-m",
    "sbk": "sb-k",
    "vsm": "vs-m",
    "vsk": "vs-k",
}

_CANONICAL_ORDER: tuple[str, ...] = (
    "ts", "tb", "tk", "ms", "ks", "rv", "av", "vs-m", "vs-k", "sb-m", "sb-k",
)

# Order matters: more specific paths first; TA / EK / Paippalāda intentionally yield None.
_PATH_RULES: tuple[tuple[re.Pattern[str], str | None], ...] = (
    (re.compile(r"/taittirIyam/.*/AraNyakam/"), None),
    (re.compile(r"/taittirIyam/.*/ekAgnikANDam/"), None),
    (re.compile(r"/taittirIyam/sUtram/"), None),
    (re.compile(r"/atharva/paippalAdam/"), None),
    (re.compile(r"/taittirIyam/(?:sArasvata-vibhAgaH/)?saMhitA/"), "ts"),
    (re.compile(r"/taittirIyam/(?:sArasvata-vibhAgaH/)?brAhmaNam/"), "tb"),
    (re.compile(r"/taittirIyam/(?:sArasvata-vibhAgaH/)?kAThakam/"), "tk"),
    (re.compile(r"/kAThakam/"), "ks"),
    (re.compile(r"/maitrAyaNIyam/"), "ms"),
    (re.compile(r"/vAjasaneyam/mAdhyandinam/saMhitA/"), "vs-m"),
    (re.compile(r"/vAjasaneyam/kANvam/saMhitA/"), "vs-k"),
    (re.compile(r"/vAjasaneyam/mAdhyandinam/shatapatha-brAhmaNam/"), "sb-m"),
    (re.compile(r"/vAjasaneyam/kANvam/shatapatha-brAhmaNam/"), "sb-k"),
    (re.compile(r"/vedAH_Rk/(?:static|content)/shAkalam/"), "rv"),
    (re.compile(r"/vedAH/(?:static|content)/atharva/shaunakam/"), "av"),
)

_PADAPATHA_SUMMARY_RE = re.compile(r"<summary>\s*पद-पाठः\s*\(([^)]+)\)\s*</summary>")

_EMBEDDED_HEADER_RULES: tuple[tuple[str, str], ...] = (
    ("काठकम्", "ks"),
    ("मैत्रायणीयम्", "ms"),
    ("तैत्तिरीय-ब्राह्मणम्", "tb"),
    ("तैत्तिरीयब्राह्मणम्", "tb"),
    ("तैत्तिरीय-काठकम्", "tk"),
    ("तैत्तिरीय-संहिता", "ts"),
    ("माध्यन्दिन-ब्राह्मणम्", "sb-m"),
    ("शतपथ-ब्राह्मणम्", "sb-m"),
    ("काण्व-ब्राह्मणम्", "sb-k"),
    ("वाजसनेय-माध्यन्दिन", "vs-m"),
    ("वाजसनेय-काण्व", "vs-k"),
)

_COMBINED_PADASVARA_PAIRS: tuple[tuple[str, str, str, tuple[str, ...]], ...] = (
    (
        "tb",
        "tk",
        "dict_curation_projects.conversion.babylon.dict_specific.veda.taittiriya_brahmana",
        ("--corpus", "all"),
    ),
    (
        "ms",
        "ks",
        "dict_curation_projects.conversion.babylon.dict_specific.veda.krishna_yajur_ks_ms",
        ("--corpus", "all"),
    ),
    (
        "vs-m",
        "vs-k",
        "dict_curation_projects.conversion.babylon.dict_specific.veda.madhyandina",
        ("--recension", "all"),
    ),
    (
        "sb-m",
        "sb-k",
        "dict_curation_projects.conversion.babylon.dict_specific.veda.shatapatha",
        ("--recension", "all"),
    ),
)


@dataclasses.dataclass
class RebuildResult:
  """Summary of a svara-dictionary & cache rebuild invocation."""

  corpora: list[str] = dataclasses.field(default_factory=list)
  refreshed_containers: list[str] = dataclasses.field(default_factory=list)
  commands: list[list[str]] = dataclasses.field(default_factory=list)
  validated_dicts: dict[str, dict[str, int]] = dataclasses.field(default_factory=dict)
  rebuilt_caches: list[str] = dataclasses.field(default_factory=list)
  dry_run: bool = False


def normalize_corpus_key(key: str) -> str:
  """Normalize a corpus key or alias into a canonical :data:`CORPUS_SPECS` key."""
  if _rust_core is not None and hasattr(_rust_core, "rebuild_normalize_corpus_key"):
    return _rust_core.rebuild_normalize_corpus_key(key)
  norm = CORPUS_KEY_ALIASES.get(key.strip().lower(), key.strip().lower())
  if norm not in CORPUS_SPECS:
    valid = ", ".join(_CANONICAL_ORDER)
    raise ValueError(f"Unknown Vedic corpus key {key!r}; expected one of: {valid}")
  return norm


def detect_corpora_for_path(
    path: str | os.PathLike[str],
    *,
    inspect_embedded_padapatha: bool = True,
) -> set[str]:
  """Infer affected attested svara-dict corpus keys for a single file path."""
  norm_path = str(path).replace("\\", "/")
  if _rust_core is not None and hasattr(_rust_core, "rebuild_detect_corpora_for_path"):
    file_text = None
    if inspect_embedded_padapatha and norm_path.endswith(".md"):
      p = Path(path)
      if p.is_file():
        try:
          file_text = p.read_text(encoding="utf-8")
        except OSError:
          file_text = ""
    elif not inspect_embedded_padapatha:
      file_text = None
    return set(_rust_core.rebuild_detect_corpora_for_path(norm_path, file_text))

  found: set[str] = set()
  for pat, corpus_key in _PATH_RULES:
    if pat.search(norm_path):
      if corpus_key is not None:
        found.add(corpus_key)
      break

  if inspect_embedded_padapatha and norm_path.endswith(".md"):
    p = Path(path)
    if p.is_file():
      try:
        text = p.read_text(encoding="utf-8")
      except OSError:
        text = ""
      if "पद-पाठः" in text:
        from md_curation.content_processor.details import common as details_common

        for blk in details_common.parse_details(text, skip_js_includes=True, leaves_only=True):
          m = _PADAPATHA_SUMMARY_RE.match(f"<summary>{blk.title}</summary>")
          if not m:
            continue
          hdr = m.group(1)
          if any(skip in hdr for skip in ("तैत्तिरीयारण्यकम्", "एकाग्निकाण्डम्", "पैप्पलादम्")):
            continue
          for token, ckey in _EMBEDDED_HEADER_RULES:
            if token in hdr:
              found.add(ckey)
  return found


def detect_corpora_for_paths(
    paths: Iterable[str | os.PathLike[str]],
    *,
    inspect_embedded_padapatha: bool = True,
) -> list[str]:
  """Return canonically ordered corpus keys affected by ``paths``."""
  if _rust_core is not None and hasattr(_rust_core, "rebuild_detect_corpora_for_paths") and inspect_embedded_padapatha:
    # Rust path reads files itself; pass plain path strings.
    return _rust_core.rebuild_detect_corpora_for_paths([str(p) for p in paths])
  detected: set[str] = set()
  for p in paths:
    detected.update(
        detect_corpora_for_path(p, inspect_embedded_padapatha=inspect_embedded_padapatha)
    )
  return [k for k in _CANONICAL_ORDER if k in detected]


def collect_git_modified_paths(
    repo_dirs: Sequence[str] = DEFAULT_GIT_SCAN_REPOS,
) -> list[str]:
  """Collect modified or untracked Markdown files from git status across ``repo_dirs``."""
  changed: list[str] = []
  seen: set[str] = set()
  for repo in repo_dirs:
    if not os.path.isdir(repo):
      continue
    proc = subprocess.run(
        ["git", "-C", repo, "status", "--porcelain"],
        check=False,
        capture_output=True,
        text=True,
    )
    if proc.returncode != 0:
      continue
    for line in proc.stdout.splitlines():
      if len(line) < 4:
        continue
      rel = line[3:].strip()
      if " -> " in rel:
        rel = rel.split(" -> ", 1)[1].strip()
      rel = rel.strip('"')
      if not rel.endswith(".md"):
        continue
      full = os.path.normpath(os.path.join(repo, rel))
      if full not in seen:
        seen.add(full)
        changed.append(full)
  return changed


def build_rebuild_commands(
    corpora: Sequence[str],
    *,
    python_exe: str | None = None,
) -> list[list[str]]:
  """Build ordered subprocess commands (padasvara builders first, then batched prakrti_svara)."""
  py = python_exe or sys.executable
  if _rust_core is not None and hasattr(_rust_core, "rebuild_build_rebuild_commands"):
    # normalize first for consistent error behavior
    normed = [normalize_corpus_key(c) for c in corpora]
    return _rust_core.rebuild_build_rebuild_commands(normed, py)
  ordered = [k for k in _CANONICAL_ORDER if k in {normalize_corpus_key(c) for c in corpora}]
  if not ordered:
    return []

  cmds: list[list[str]] = []
  covered: set[str] = set()
  selected_set = set(ordered)

  for k1, k2, mod, args in _COMBINED_PADASVARA_PAIRS:
    if k1 in selected_set and k2 in selected_set:
      cmds.append([py, "-m", mod, *args])
      covered.add(k1)
      covered.add(k2)

  for key in ordered:
    if key in covered:
      continue
    spec = CORPUS_SPECS[key]
    cmds.append([py, "-m", spec.padasvara_module, *spec.padasvara_args])

  prakrti_keys: list[str] = []
  for key in ordered:
    pk = CORPUS_SPECS[key].prakrti_key
    if pk not in prakrti_keys:
      prakrti_keys.append(pk)
  cmds.append([
      py,
      "-m",
      "dict_curation_projects.conversion.babylon.dict_specific.veda.prakrti_svara",
      *prakrti_keys,
  ])
  return cmds


def rebuild_local_caches(
    corpora: Sequence[str],
    *,
    force_unified_lexicon: bool = False,
) -> list[str]:
  """Force-rebuild ``VedicCorpusCounter`` and (when relevant) ``UnifiedVedicLexicon`` caches."""
  from doc_curation.sanskrit.accent.provenance import VedicCorpusCounter
  from doc_curation.sanskrit.accent.shatapatha_solver import UnifiedVedicLexicon

  rebuilt: list[str] = []
  VedicCorpusCounter.load_or_build(force_rebuild=True)
  rebuilt.append("vedic_corpus_counts_v1.pkl")

  need_lex = force_unified_lexicon or any(
      CORPUS_SPECS[normalize_corpus_key(k)].updates_unified_lexicon for k in corpora
  )
  if need_lex:
    UnifiedVedicLexicon.load_or_build(force_rebuild=True)
    rebuilt.append("unified_vedic_lexicon.pkl")
    UnifiedVedicLexicon.load_or_build(include_sb_m=True, force_rebuild=True)
    rebuilt.append("unified_vedic_lexicon_sbm.pkl")
  return rebuilt


def rebuild_svara_dicts_and_caches(
    *,
    paths: Sequence[str] = (),
    corpora: Sequence[str] = (),
    from_git: bool = False,
    sync_prefill: bool = False,
    prefill_roots: Sequence[str] = DEFAULT_PREFILL_ROOTS,
    hugo_base_dir: str = DEFAULT_HUGO_BASE_DIR,
    dict_curation_dir: str = DEFAULT_DICT_CURATION_DIR,
    kavya_dict_root: str = DEFAULT_KAVYA_DICT_ROOT,
    python_exe: str | None = None,
    skip_caches: bool = False,
    skip_validate: bool = False,
    dry_run: bool = False,
    inspect_embedded_padapatha: bool = True,
) -> RebuildResult:
  """Run optional prefill sync, regenerate affected svara dicts, validate, and refresh caches."""
  all_paths = list(paths)
  if from_git:
    for p in collect_git_modified_paths():
      if p not in all_paths:
        all_paths.append(p)

  corpus_set = {normalize_corpus_key(c) for c in corpora}
  if all_paths:
    corpus_set.update(
        detect_corpora_for_paths(
            all_paths,
            inspect_embedded_padapatha=inspect_embedded_padapatha,
        )
    )
  ordered_corpora = [k for k in _CANONICAL_ORDER if k in corpus_set]
  commands = build_rebuild_commands(ordered_corpora, python_exe=python_exe)
  result = RebuildResult(
      corpora=ordered_corpora,
      commands=commands,
      dry_run=dry_run,
  )

  if dry_run or not ordered_corpora:
    return result

  if sync_prefill and all_paths:
    static_paths = [p for p in all_paths if "/static/" in p.replace("\\", "/")]
    if static_paths:
      from md_curation.content_processor.include import transformer

      existing_roots = [r for r in prefill_roots if os.path.isdir(r)]
      refreshed = transformer.surgical_prefill_transitive(
          existing_roots,
          static_paths,
          hugo_base_dir=hugo_base_dir,
          only_if_prefilled=True,
          require_balanced_tags=True,
      )
      result.refreshed_containers = sorted(str(p) for p in (refreshed or ()))

  env = os.environ.copy()
  prev_pp = env.get("PYTHONPATH", "")
  env["PYTHONPATH"] = f"{dict_curation_dir}{os.pathsep}{prev_pp}" if prev_pp else dict_curation_dir

  for cmd in commands:
    subprocess.run(cmd, cwd=dict_curation_dir, env=env, check=True)

  if not skip_validate:
    if dict_curation_dir not in sys.path:
      sys.path.insert(0, dict_curation_dir)
    from dict_curation_projects.conversion.babylon.dict_specific.veda import padasvara_common

    for key in ordered_corpora:
      for dname in CORPUS_SPECS[key].dict_names:
        stats = padasvara_common.validate_veda_babylon_dir(Path(kavya_dict_root) / dname)
        result.validated_dicts[dname] = stats
        if stats["bad_format"] or stats["uncited"] or stats["final_files"]:
          raise RuntimeError(f"Babylon validation failed for {dname}: {stats}")

  if not skip_caches:
    result.rebuilt_caches = rebuild_local_caches(ordered_corpora)

  return result


def main(argv: Sequence[str] | None = None) -> int:
  parser = argparse.ArgumentParser(
      description="Regenerate affected Vedic svara .babylon dictionaries and local accent caches.",
  )
  parser.add_argument(
      "--paths",
      nargs="*",
      default=[],
      help="Modified Markdown file paths used to infer affected Vedic corpora.",
  )
  parser.add_argument(
      "--corpora",
      nargs="*",
      default=[],
      help=f"Explicit corpus keys ({', '.join(_CANONICAL_ORDER)}, or alias 'sb').",
  )
  parser.add_argument(
      "--from-git",
      action="store_true",
      help="Auto-detect modified/untracked .md files from git status across Vedic repos.",
  )
  parser.add_argument(
      "--sync-prefill",
      action="store_true",
      help="Refresh prefilled transitive js_include containers before rebuilding dicts.",
  )
  parser.add_argument(
      "--skip-caches",
      action="store_true",
      help="Skip rebuilding VedicCorpusCounter / UnifiedVedicLexicon pickle caches.",
  )
  parser.add_argument(
      "--skip-validate",
      action="store_true",
      help="Skip validate_veda_babylon_dir checks on rebuilt .babylon dicts.",
  )
  parser.add_argument(
      "--dry-run",
      action="store_true",
      help="Print inferred corpora and planned commands without executing them.",
  )
  args = parser.parse_args(argv)

  if not args.paths and not args.corpora and not args.from_git:
    parser.error("Provide at least one of --paths, --corpora, or --from-git.")

  res = rebuild_svara_dicts_and_caches(
      paths=args.paths,
      corpora=args.corpora,
      from_git=args.from_git,
      sync_prefill=args.sync_prefill,
      skip_caches=args.skip_caches,
      skip_validate=args.skip_validate,
      dry_run=args.dry_run,
  )
  print(f"Corpora ({len(res.corpora)}): {', '.join(res.corpora) or '(none)'}")
  if res.refreshed_containers:
    print(f"Refreshed containers: {len(res.refreshed_containers)}")
  for cmd in res.commands:
    prefix = "[DRY-RUN] " if res.dry_run else "[RAN] "
    print(prefix + " ".join(cmd))
  if res.validated_dicts:
    for dname, stats in res.validated_dicts.items():
      print(f"Validated {dname}: {stats}")
  if res.rebuilt_caches:
    print(f"Rebuilt caches: {', '.join(res.rebuilt_caches)}")
  return 0


if __name__ == "__main__":
  raise SystemExit(main())
