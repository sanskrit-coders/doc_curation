"""Manifest scanner and batch ingestion runner for Pramāṇa (``indike.org/pramana``) trees.

Provides concurrent manifest discovery via ``indike.list_node_children`` and
quality-gated, deduplicated, audited batch builders wrapping ``indike_builder``.
"""
from __future__ import annotations

import argparse
import json
import logging
import re
from collections import Counter, defaultdict
from concurrent.futures import ThreadPoolExecutor, as_completed
from pathlib import Path
from typing import Any, Iterable, Mapping, Sequence

from indic_transliteration import sanscript

from doc_curation.scraping.misc_sites import indike
from doc_curation.scraping.misc_sites import indike_builder as ib


def _discover_indike_nodes() -> set[str]:
    import shutil, subprocess
    repo_root = Path(__file__).resolve().parents[3]
    exe = shutil.which("hugo-site") or str(Path.home() / ".cargo/bin/hugo-site")
    cmd_prefix = (
        [exe]
        if Path(exe).is_file()
        else ["cargo", "run", "--quiet", "--release", "--manifest-path", str(repo_root / "Cargo.toml"), "--bin", "hugo-site", "--"]
    )
    out = subprocess.check_output(
        [*cmd_prefix, "catalog", "indike-sync", "--discover-only", "--json"],
        text=True,
    )
    return {k.removeprefix("indike:") for k in json.loads(out)}

PRAKRIT_LANGS = frozenset({"pra", "pka", "pmh", "psu", "apa"})
DEFAULT_INDIC_LANGS = frozenset({"sa", "en", "pi", "pra", "pka", "pmh", "psu", "apa", ""})
DEFAULT_SKIP_SUBSTRINGS = ("*", "~en-mt")


def title_to_deva(title: str, lang: str = "sa") -> str:
    """Convert an IAST Sanskrit/Prākṛt title to Devanagari; keep English titles verbatim."""
    t = (title or "").strip()
    if lang == "en":
        return t
    t = re.sub(r"\s*\([^)]*\)\s*$", "", t).strip()
    if not t:
        return "ग्रन्थः"
    if re.search(r"[\u0900-\u097F]", t):
        return t
    return sanscript.transliterate(t.lower(), sanscript.IAST, sanscript.DEVANAGARI)


def safe_slug(name: str, *, max_len: int = 90) -> str:
    """Sanitize a Pramāṇa node slug into a filesystem-safe directory name."""
    s = re.sub(r"[^a-zA-Z0-9_-]+", "_", name).strip("_")
    return s[:max_len] or "work"


def ensure_index(target_dir: Path, title: str, *, unicode_script: str = "devanagari") -> Path:
    """Create ``target_dir/_index.md`` if missing."""
    target_dir.mkdir(parents=True, exist_ok=True)
    idx = target_dir / "_index.md"
    if not idx.exists():
        idx.write_text(
            f'+++\ntitle = "{title}"\nunicode_script = "{unicode_script}"\n+++\n',
            encoding="utf-8",
        )
    return idx


def fix_tree_minor_audit(tree_dir: Path) -> ib.AuditReport:
    """Auto-repair safe avagraha-quote or superscript leftovers if an audit fails, then re-audit."""
    rep = ib.audit_markdown_tree(tree_dir)
    if rep.ok:
        return rep
    for f in sorted(tree_dir.rglob("*.md")):
        t = f.read_text(encoding="utf-8")
        t2 = t
        if rep.qrem > 0:
            t2 = re.sub(r"([अ-ह्ा-ौ])ऽ(?=[\s.,।॥)\]]|$)", r"\1’", t2)
            t2 = re.sub(r"्ऽ([अआइईउऊऋएऐओऔ])", r"् \1", t2)
            t2 = re.sub(r"ऽ([अआइईउऊऋएऐओऔ])", r"’ \1", t2)
        if rep.sup > 0:
            t2 = ib.strip_sup(t2)
        if t2 != t:
            f.write_text(t2, encoding="utf-8")
    return ib.audit_markdown_tree(tree_dir)


def scan_pramana_roots(
    roots: Sequence[str],
    *,
    existing_nodes: set[str] | None = None,
    skip_substrings: Sequence[str] = DEFAULT_SKIP_SUBSTRINGS,
    skip_langs: Iterable[str] = (),
    max_workers: int = 6,
) -> list[dict[str, Any]]:
    """Concurrently BFS-scan Pramāṇa subtrees via ``list_node_children`` and return ``own_text`` manifest records."""
    done = (
        existing_nodes
        if existing_nodes is not None
        else _discover_indike_nodes()
    )
    skip_lang_set = set(skip_langs)
    records: list[dict[str, Any]] = []
    visited: set[str] = set()
    frontier: list[str] = list(roots)

    with ThreadPoolExecutor(max_workers=max_workers) as pool:
        while frontier:
            batch = [p for p in frontier if p not in visited]
            frontier = []
            for p in batch:
                visited.add(p)
            if not batch:
                break
            futs = {pool.submit(indike.list_node_children, p): p for p in batch}
            for fut in as_completed(futs):
                try:
                    kids = fut.result()
                except Exception:
                    continue
                for c in kids:
                    cp = c.get("path") or ""
                    if not cp or any(sub in cp for sub in skip_substrings):
                        continue
                    lang = c.get("lang") or ""
                    if lang in skip_lang_set:
                        continue
                    t = c.get("tree") or {}
                    td = t.get("text_docs", 0) or 0
                    if c.get("own_text"):
                        records.append({
                            "path": cp,
                            "lang": lang,
                            "passages": c.get("passages") or 0,
                            "words": c.get("words") or 0,
                            "kind": c.get("kind") or "",
                            "title": c.get("title") or "",
                            "done": cp in done,
                        })
                    if (c.get("children_count") or 0) > 0 and td > 0:
                        frontier.append(cp)

    records.sort(key=lambda r: r["path"])
    return records


def ingest_comm(
    out_dir: Path,
    node: str,
    title: str,
    label: str,
    *,
    is_en: bool = False,
    chunk_size: int = 350,
    stats: Counter[str] | None = None,
) -> bool:
    """Fetch, quality-check, write, and audit a single Pramāṇa commentary or translation."""
    if (out_dir / "_index.md").exists():
        if stats is not None:
            stats["skipped_exists"] += 1
        return False
    try:
        payload = indike.fetch_doc_json(node)
    except Exception as exc:
        if stats is not None:
            stats["fetch_err"] += 1
        logging.warning("Fetch failed for %s: %s", node, exc)
        return False
    if not ib.is_clean_payload(payload):
        if stats is not None:
            stats["skipped_junk"] += 1
        return False
    ib.write_chunked_comm_dir(out_dir, node, title, label, payload, chunk_size=chunk_size, is_en=is_en)
    rep = fix_tree_minor_audit(out_dir)
    if not rep.ok:
        if stats is not None:
            stats["audit_fail"] += 1
        logging.warning("Audit failed for %s: %s", node, rep.summary_line(out_dir.name))
    elif stats is not None:
        stats["ok_nodes"] += 1
    return True


def ingest_work_group(
    work_dir: Path,
    root_r: Mapping[str, Any] | None,
    comms_r: Sequence[Mapping[str, Any]],
    *,
    chunk_size: int = 350,
    stats: Counter[str] | None = None,
) -> int:
    """Ingest a root Pramāṇa node (if any) plus its ``!`` commentaries and ``~`` translations."""
    added = 0
    seen_payloads: list[dict[str, Any]] = []

    if root_r is not None:
        if (work_dir / "sarva-prastutiH/_index.md").exists():
            if stats is not None:
                stats["skipped_exists"] += 1
        else:
            try:
                root_p = indike.fetch_doc_json(root_r["path"])
            except Exception as exc:
                if stats is not None:
                    stats["fetch_err"] += 1
                logging.warning("Fetch failed for root %s: %s", root_r["path"], exc)
                root_p = None
            if root_p and ib.is_clean_payload(root_p):
                seen_payloads.append(root_p)
                is_prk = (root_r.get("lang") or "") in PRAKRIT_LANGS
                wtitle = "+" + title_to_deva(root_r.get("title") or work_dir.name, root_r.get("lang") or "sa")
                wlabel = title_to_deva(root_r.get("title") or work_dir.name, root_r.get("lang") or "sa")
                ib.build_chunked_work_tree(
                    work_dir, wtitle, root_r["path"], wlabel, root_p,
                    is_prakrit=is_prk, chunk_size=chunk_size, extra_comms=[],
                )
                rep = fix_tree_minor_audit(work_dir / "sarva-prastutiH")
                if not rep.ok:
                    if stats is not None:
                        stats["audit_fail"] += 1
                else:
                    added += 1
                    if stats is not None:
                        stats["ok_nodes"] += 1
            elif root_p is not None and stats is not None:
                stats["skipped_junk"] += 1
    else:
        ensure_index(work_dir, "+" + title_to_deva(work_dir.name.replace("_", " "), "sa"))

    for cr in comms_r:
        cp = cr["path"]
        is_en = (cr.get("lang") or "") == "en"
        suf = cp.split("!", 1)[1].replace("!", "_") if "!" in cp else "en_" + cp.split("~", 1)[1].replace("en-", "")
        dname = safe_slug(suf)
        cdir = work_dir / dname
        if (cdir / "_index.md").exists():
            if stats is not None:
                stats["skipped_exists"] += 1
            continue
        try:
            cpayload = indike.fetch_doc_json(cp)
        except Exception as exc:
            if stats is not None:
                stats["fetch_err"] += 1
            logging.warning("Fetch failed for comm %s: %s", cp, exc)
            continue
        if not ib.is_clean_payload(cpayload):
            if stats is not None:
                stats["skipped_junk"] += 1
            continue
        if any(ib.is_duplicate_payload(cpayload, sp) for sp in seen_payloads):
            if stats is not None:
                stats["skipped_dup"] += 1
            continue
        seen_payloads.append(cpayload)
        ctitle = "+" + title_to_deva(cr.get("title") or suf, cr.get("lang") or "sa")
        clabel = title_to_deva(cr.get("title") or suf, cr.get("lang") or "sa")
        ib.write_chunked_comm_dir(cdir, cp, ctitle, clabel, cpayload, chunk_size=chunk_size, is_en=is_en)
        rep = fix_tree_minor_audit(cdir)
        if not rep.ok:
            if stats is not None:
                stats["audit_fail"] += 1
        else:
            added += 1
            if stats is not None:
                stats["ok_nodes"] += 1
    return added


def ingest_prefix_from_manifest(
    manifest: Sequence[Mapping[str, Any]],
    prefix: str,
    target_dir: Path,
    section_title: str,
    *,
    skip_paths: set[str] | None = None,
    skip_substrings: Sequence[str] = DEFAULT_SKIP_SUBSTRINGS,
    allowed_langs: Iterable[str] = DEFAULT_INDIC_LANGS,
    chunk_size: int = 350,
    stats: Counter[str] | None = None,
) -> int:
    """Group uningested manifest nodes under ``prefix`` by base work and build them under ``target_dir``."""
    ensure_index(target_dir, section_title)
    skip_set = skip_paths or set()
    lang_set = set(allowed_langs)
    nodes = [
        r for r in manifest
        if r["path"].startswith(prefix)
        and not r.get("done")
        and (r.get("passages") or 0) > 0
        and (r.get("lang") or "") in lang_set
        and r["path"] not in skip_set
        and not any(sub in r["path"] for sub in skip_substrings)
    ]
    by_work: dict[str, dict[str, Any]] = defaultdict(lambda: {"root": None, "comms": []})
    for r in nodes:
        p = r["path"]
        m = re.match(r"^([^!~]+)([!~].*)$", p)
        if m:
            by_work[m.group(1)]["comms"].append(r)
        else:
            by_work[p]["root"] = r

    total_added = 0
    for wpath in sorted(by_work):
        rel_parts = wpath[len(prefix):].split(".")
        slug = safe_slug("_".join(rel_parts[-2:]) if len(rel_parts) >= 2 else rel_parts[-1])
        info = by_work[wpath]
        total_added += ingest_work_group(target_dir / slug, info["root"], info["comms"], chunk_size=chunk_size, stats=stats)
    return total_added


def ingest_native_nodes(
    nodes: Sequence[Mapping[str, Any]],
    target_dir: Path,
    section_title: str,
    *,
    unicode_script: str = "devanagari",
    chunk_size: int = 350,
    stats: Counter[str] | None = None,
) -> int:
    """Ingest native-script vernacular or English Pramāṇa nodes directly via ``indike_builder.write_native_dir``."""
    ensure_index(target_dir, section_title, unicode_script=unicode_script)
    added = 0
    for r in nodes:
        p = r["path"]
        parts = p.replace("!", "_").replace("~", "_").split(".")
        slug = safe_slug("_".join(parts[-2:]) if len(parts) >= 2 else parts[-1])
        out_dir = target_dir / slug
        if (out_dir / "_index.md").exists():
            if stats is not None:
                stats["skipped_exists"] += 1
            continue
        try:
            payload = indike.fetch_doc_json(p)
        except Exception as exc:
            if stats is not None:
                stats["fetch_err"] += 1
            logging.warning("Fetch failed for native %s: %s", p, exc)
            continue
        if not ib.is_clean_payload(payload):
            if stats is not None:
                stats["skipped_junk"] += 1
            continue
        raw_title = (r.get("title") or slug).replace('"', "'").strip()
        ib.write_native_dir(
            out_dir, p, "+" + raw_title, raw_title, payload,
            unicode_script=unicode_script, chunk_size=chunk_size,
        )
        rep = fix_tree_minor_audit(out_dir)
        if not rep.ok:
            if stats is not None:
                stats["audit_fail"] += 1
        else:
            added += 1
            if stats is not None:
                stats["ok_nodes"] += 1
    return added


def main(argv: Sequence[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description="Scan Pramāṇa subtrees into a JSON manifest.")
    ap.add_argument("--out", required=True, help="Output JSON manifest path.")
    ap.add_argument("--workers", type=int, default=6)
    ap.add_argument("roots", nargs="+", help="Pramāṇa root paths (e.g. in.veda ins inf).")
    args = ap.parse_args(argv)
    recs = scan_pramana_roots(args.roots, max_workers=args.workers)
    out_path = Path(args.out)
    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_text(json.dumps(recs, ensure_ascii=False, indent=1), encoding="utf-8")
    todo = sum(1 for r in recs if not r["done"] and (r["passages"] or 0) > 0)
    print(f"Scanned {len(args.roots)} roots -> {len(recs)} own_text nodes ({todo} uningested with passages>0)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
