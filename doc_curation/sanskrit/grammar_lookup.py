"""Fast lookup and citation-verification helpers for Pāṇini grammar and Vedic svara dicts.

Core logic is implemented in the Rust extension (`doc_curation._core`); this
module is a thin Python shell preserving the public API.
"""

from __future__ import annotations

import argparse
from functools import lru_cache
import os
from pathlib import Path
from typing import Iterable, Sequence

try:
    from doc_curation._core import (
        grammar_lookup_default_ashtadhyayi_dir as _default_ashtadhyayi_dir,
        grammar_lookup_default_dicts_dir as _default_dicts_dir,
        grammar_lookup_to_sutra_id as _to_sutra_id,
        grammar_lookup_to_dotted_sutra as _to_dotted_sutra,
        grammar_lookup_load_sutras as _load_sutras,
        grammar_lookup_load_commentary as _load_commentary,
        grammar_lookup_lookup_sutra as _lookup_sutra,
        grammar_lookup_search_sutras as _search_sutras,
        grammar_lookup_verify_sutra_citations as _verify_sutra_citations,
        grammar_lookup_lookup_babylon as _lookup_babylon,
        grammar_lookup_lookup_svara as _lookup_svara,
        grammar_lookup_lookup_mw as _lookup_mw,
        grammar_lookup_main as _main,
    )
    _RUST = True
except Exception:
    _RUST = False



# ---- Pure-Python fallback (used when Rust extension lacks these bindings) ----
import json as _json, glob as _glob, re as _re
from functools import lru_cache as _lru_cache

_DEV_TO_ASCII = str.maketrans("०१२३४५६७८९", "0123456789")
_NON_PANINI_PREFIX_RE = _re.compile(
    r"(ऋग्|ऋ॰|अथर्व|अ॰|तै॰|तैत्ति|वाज|श॰|शत|मै॰|काठ|तन्त्रा|पञ्चविं|अमर|उणा|प०उ०|फिट्|फि॰|"
    r"महाभा|काशि|बालम|निघ|निरु|एकाग्नि|मीमां|जैमि|मार्कण्डेय|मालिनी|प्रयोग|ताण्ड्य|"
    r"RV|AV|TS|TB|TA|TĀ|VS|SB|ŚB|MS|KS|Phiṭ|Uṇādi|PB|Amara|Jaimini|MVT|TĀ)",
    _re.IGNORECASE,
)

def _py_to_sutra_id(dotted_or_id: str) -> str:
    cleaned = (dotted_or_id or "").strip().translate(_DEV_TO_ASCII)
    if "." in cleaned:
        parts = cleaned.split(".")
        if len(parts) != 3 or not all(p.isdigit() for p in parts):
            raise ValueError(f"Invalid dotted sūtra reference: {dotted_or_id!r}")
        a, p, n = parts
        return f"{int(a)}{int(p)}{int(n):03d}"
    return cleaned

def _py_to_dotted_sutra(sutra_row: dict) -> str:
    return f"{sutra_row['a']}.{sutra_row['p']}.{sutra_row['n']}"

@_lru_cache(maxsize=8)
def _py_load_sutras(data_dir: str | None = None) -> dict[str, dict]:
    base = Path(data_dir) if data_dir else default_ashtadhyayi_dir()
    path = base / "sutraani" / "data.txt"
    raw = _json.loads(path.read_text(encoding="utf-8"))
    return {str(row["i"]): row for row in raw["data"]}

@_lru_cache(maxsize=32)
def _py_load_commentary(comm: str, data_dir: str | None = None) -> dict[str, str]:
    base = Path(data_dir) if data_dir else default_ashtadhyayi_dir()
    path = base / "sutraani" / f"{comm}.txt"
    if not path.exists():
        return {}
    return _json.loads(path.read_text(encoding="utf-8"))

def _py_lookup_sutra(sutra_ref: str, *, comms=None, data_dir=None):
    if comms is None:
        comms = DEFAULT_COMMS
    dir_key = str(Path(data_dir)) if data_dir else None
    smap = _py_load_sutras(dir_key)
    sid = _py_to_sutra_id(sutra_ref)
    row = smap.get(sid)
    if not row:
        return None
    commentaries = {}
    for comm in comms:
        cmap = _py_load_commentary(comm, dir_key)
        txt = cmap.get(sid, "")
        if txt:
            commentaries[comm] = txt
    return {"id": sid, "dotted": _py_to_dotted_sutra(row), "sutra": row.get("s", ""), "anuvrtti": row.get("ss", ""), "commentaries": commentaries}

def _py_search_sutras(term: str, *, data_dir=None, max_results: int = 30):
    dir_key = str(Path(data_dir)) if data_dir else None
    smap = _py_load_sutras(dir_key)
    hits = []
    for row in smap.values():
        if term in row.get("s", "") or term in row.get("ss", ""):
            hits.append({"id": str(row["i"]), "dotted": _py_to_dotted_sutra(row), "sutra": row.get("s", ""), "anuvrtti": row.get("ss", "")})
            if len(hits) >= max_results:
                break
    return hits

def _py_norm_devanagari(text: str) -> str:
    stripped = _re.sub(r"[॒॑᳓᳙᳘᳜ःँं\u200c\u200d]", "", text or "")
    return _re.sub(r"[^ऀ-ॿ]", "", stripped)

def _py_verify_sutra_citations(text: str, *, data_dir=None):
    dir_key = str(Path(data_dir)) if data_dir else None
    smap = _py_load_sutras(dir_key)
    by_dotted = {_py_to_dotted_sutra(r): r.get("s", "") for r in smap.values()}
    findings = []
    text_s = text or ""
    pattern = _re.compile(r"(?<![०-९0-9.])([१-८1-8]\.[१-४1-4]\.[०-९0-9]{1,3})(?![०-९0-9.])")
    for match in pattern.finditer(text_s):
        num_raw = match.group(1)
        start, end = match.span(1)
        pre_line = text_s[max(0, start - 45) : start].rsplit("\n", 1)[-1]
        post_line = text_s[end : end + 55].split("\n", 1)[0]
        if _NON_PANINI_PREFIX_RE.search(pre_line[-30:]):
            continue
        dotted = num_raw.translate(_DEV_TO_ASCII)
        a, p, n = (int(x) for x in dotted.split("."))
        dotted_norm = f"{a}.{p}.{n}"
        actual = by_dotted.get(dotted_norm)
        ctx = (pre_line[-25:] + num_raw + post_line[:35]).strip()
        if actual is None:
            findings.append({"kind": "invalid_id", "dotted": dotted_norm, "actual": None, "context": ctx})
            continue
        anorm = _py_norm_devanagari(actual)
        ctx_norm = _py_norm_devanagari(pre_line[-35:] + post_line[:45])
        if len(anorm) >= 4 and anorm[:4] not in ctx_norm:
            if _re.search(r'[`«"\'‘“][ऀ-ॿ]{3,}', post_line[:25]) or _re.search(r'[ऀ-ॿ]{3,}[`»"\'’”]\s*[\(\[]?\s*$', pre_line[-25:]):
                findings.append({"kind": "text_mismatch", "dotted": dotted_norm, "actual": actual, "context": ctx})
    return findings

def _py_lookup_babylon(word, babylon_paths, *, max_per_dict=4, max_chars=260):
    results = {}
    for bpath in babylon_paths:
        path = Path(bpath)
        if not path.exists():
            continue
        name = path.stem
        text = path.read_text(encoding="utf-8", errors="ignore")
        hits = []
        for entry in text.split("\n\n"):
            head, _, body = entry.partition("\n")
            if word in head.split("|"):
                hits.append(body.strip()[:max_chars].replace("\n", " "))
                if len(hits) >= max_per_dict:
                    break
        if hits:
            results[name] = hits
    return results

def _py_lookup_svara(word, *, dicts_dir=None, max_per_dict=4):
    base = Path(dicts_dir) if dicts_dir else default_dicts_dir()
    paths = sorted(_glob.glob(str(base / "stardict-sanskrit-kAvya" / "*svara*" / "*.babylon")))
    return _py_lookup_babylon(word, paths, max_per_dict=max_per_dict, max_chars=260)

def _py_lookup_mw(word, *, dicts_dir=None, max_entries=6):
    base = Path(dicts_dir) if dicts_dir else default_dicts_dir()
    mw_path = base / "stardict-sanskrit" / "sa-head" / "en-entries" / "mw-cologne" / "mw-cologne.babylon"
    res = _py_lookup_babylon(word, [mw_path], max_per_dict=max_entries, max_chars=400)
    return res.get("mw-cologne", [])

DEFAULT_ASHTADHYAYI_DATA_DIR = os.path.expanduser(
    "~/gitland/sanskrit/raw_etexts/vyAkaraNam/aShTAdhyAyI-com-data"
)
DEFAULT_DICTS_DIR = os.path.expanduser("~/gitland/indic-dict/dicts")
DEFAULT_COMMS = ("kashika", "balamanorama", "padamanjari", "sutrartha_english")


def default_ashtadhyayi_dir() -> Path:
    override = os.environ.get("ASHTADHYAYI_DATA_DIR", "").strip()
    return Path(os.path.expanduser(override or DEFAULT_ASHTADHYAYI_DATA_DIR))


def default_dicts_dir() -> Path:
    override = os.environ.get("INDIC_DICTS_DIR", "").strip()
    return Path(os.path.expanduser(override or DEFAULT_DICTS_DIR))


def to_sutra_id(dotted_or_id: str) -> str:
    if _RUST:
        return _to_sutra_id(dotted_or_id)
    return _py_to_sutra_id(dotted_or_id)


def to_dotted_sutra(sutra_row: dict) -> str:
    if _RUST:
        return _to_dotted_sutra(sutra_row)
    return _py_to_dotted_sutra(sutra_row)


@lru_cache(maxsize=8)
def load_sutras(data_dir: str | None = None) -> dict[str, dict]:
    if _RUST:
        return _load_sutras(str(data_dir) if data_dir is not None else None)
    return _py_load_sutras(str(data_dir) if data_dir is not None else None)


@lru_cache(maxsize=32)
def load_commentary(comm: str, data_dir: str | None = None) -> dict[str, str]:
    if _RUST:
        return _load_commentary(comm, str(data_dir) if data_dir is not None else None)
    return _py_load_commentary(comm, str(data_dir) if data_dir is not None else None)


def lookup_sutra(
    sutra_ref: str,
    *,
    comms: Sequence[str] = DEFAULT_COMMS,
    data_dir: str | os.PathLike[str] | None = None,
) -> dict | None:
    if _RUST:
        return _lookup_sutra(sutra_ref, comms=list(comms), data_dir=str(data_dir) if data_dir is not None else None)
    return _py_lookup_sutra(sutra_ref, comms=comms, data_dir=str(data_dir) if data_dir is not None else None)


def search_sutras(
    term: str,
    *,
    data_dir: str | os.PathLike[str] | None = None,
    max_results: int = 30,
) -> list[dict]:
    if _RUST:
        return _search_sutras(term, data_dir=str(data_dir) if data_dir is not None else None, max_results=max_results)
    return _py_search_sutras(term, data_dir=str(data_dir) if data_dir is not None else None, max_results=max_results)


def verify_sutra_citations(
    text: str,
    *,
    data_dir: str | os.PathLike[str] | None = None,
) -> list[dict]:
    if _RUST:
        return _verify_sutra_citations(text, data_dir=str(data_dir) if data_dir is not None else None)
    return _py_verify_sutra_citations(text, data_dir=str(data_dir) if data_dir is not None else None)


def lookup_babylon(
    word: str,
    babylon_paths: Iterable[str | os.PathLike[str]],
    *,
    max_per_dict: int = 4,
    max_chars: int = 260,
) -> dict[str, list[str]]:
    if _RUST:
        return _lookup_babylon(word, [str(p) for p in babylon_paths], max_per_dict=max_per_dict, max_chars=max_chars)
    return _py_lookup_babylon(word, [str(p) for p in babylon_paths], max_per_dict=max_per_dict, max_chars=max_chars)


def lookup_svara(
    word: str,
    *,
    dicts_dir: str | os.PathLike[str] | None = None,
    max_per_dict: int = 4,
) -> dict[str, list[str]]:
    if _RUST:
        return _lookup_svara(word, dicts_dir=str(dicts_dir) if dicts_dir is not None else None, max_per_dict=max_per_dict)
    return _py_lookup_svara(word, dicts_dir=str(dicts_dir) if dicts_dir is not None else None, max_per_dict=max_per_dict)


def lookup_mw(
    word: str,
    *,
    dicts_dir: str | os.PathLike[str] | None = None,
    max_entries: int = 6,
) -> list[str]:
    if _RUST:
        return _lookup_mw(word, dicts_dir=str(dicts_dir) if dicts_dir is not None else None, max_entries=max_entries)
    return _py_lookup_mw(word, dicts_dir=str(dicts_dir) if dicts_dir is not None else None, max_entries=max_entries)


def main(argv: Sequence[str] | None = None) -> int:
    if argv is None:
        import sys
        argv = sys.argv[1:]
    # Printing stays in Python (Rust println! bypasses sys.stdout capture);
    # lookups below delegate to the Rust core via the shell functions.
    parser = _build_parser()
    args = parser.parse_args(list(argv))
    if args.cmd == "sutra":
        comms = [c.strip() for c in args.comms.split(",") if c.strip()]
        for q in args.ids:
            info = lookup_sutra(q, comms=comms, data_dir=args.data_dir)
            if not info:
                print(f"NOT FOUND: {q}")
                continue
            print(f"=== {info['dotted']} ({info['id']}): {info['sutra']} ===")
            if info["anuvrtti"]:
                print(f"ANUVRTTI: {info['anuvrtti']}")
            for comm, txt in info["commentaries"].items():
                print(f"[{comm}]: {txt[:args.limit]}")
            print()
        return 0
    if args.cmd == "search":
        for hit in search_sutras(args.term, data_dir=args.data_dir, max_results=args.max):
            print(f"{hit['dotted']} ({hit['id']}): {hit['sutra']}")
        return 0
    if args.cmd == "svara":
        res = lookup_svara(args.word, dicts_dir=args.dicts_dir)
        for name, entries in res.items():
            print(f"[{name}]")
            for entry in entries:
                print("  ", entry)
        return 0
    if args.cmd == "mw":
        hits = lookup_mw(args.word, dicts_dir=args.dicts_dir)
        for entry in hits:
            print("MW:", entry)
        return 0
    if args.cmd == "verify":
        rc = 0
        for fpath in args.files:
            text = Path(fpath).read_text(encoding="utf-8")
            findings = verify_sutra_citations(text, data_dir=args.data_dir)
            for item in findings:
                rc = 1
                print(f"[{item['kind']}] {fpath} | {item['dotted']} (actual={item['actual']}) | {item['context']}")
        if rc == 0:
            print("All Pāṇini sūtra citations verified.")
        return rc
    return 1

def _build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description="Lookup Pāṇini sūtras, Vedic svara dicts, and Monier-Williams, or verify citations.")
    parser.add_argument("--data-dir", default=None)
    parser.add_argument("--dicts-dir", default=None)
    sub = parser.add_subparsers(dest="cmd", required=True)
    p_sutra = sub.add_parser("sutra")
    p_sutra.add_argument("ids", nargs="+")
    p_sutra.add_argument("--comms", default=",".join(DEFAULT_COMMS))
    p_sutra.add_argument("--limit", type=int, default=800)
    p_search = sub.add_parser("search")
    p_search.add_argument("term")
    p_search.add_argument("--max", type=int, default=30)
    p_svara = sub.add_parser("svara")
    p_svara.add_argument("word")
    p_mw = sub.add_parser("mw")
    p_mw.add_argument("word")
    p_verify = sub.add_parser("verify")
    p_verify.add_argument("files", nargs="+")
    return parser


if __name__ == "__main__":
    raise SystemExit(main())
