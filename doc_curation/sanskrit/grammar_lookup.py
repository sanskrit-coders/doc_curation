"""Fast lookup and citation-verification helpers for Pāṇini grammar and Vedic svara dicts.

Core logic is implemented in the Rust extension (`doc_curation._core`); this
module is a thin Python shell preserving the public API.
"""

from __future__ import annotations

import argparse
import os
from functools import lru_cache
from pathlib import Path
from typing import Iterable, Sequence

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
)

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
    return _to_sutra_id(dotted_or_id)


def to_dotted_sutra(sutra_row: dict) -> str:
    return _to_dotted_sutra(sutra_row)


@lru_cache(maxsize=8)
def load_sutras(data_dir: str | None = None) -> dict[str, dict]:
    return _load_sutras(str(data_dir) if data_dir is not None else None)


@lru_cache(maxsize=32)
def load_commentary(comm: str, data_dir: str | None = None) -> dict[str, str]:
    return _load_commentary(comm, str(data_dir) if data_dir is not None else None)


def lookup_sutra(
    sutra_ref: str,
    *,
    comms: Sequence[str] = DEFAULT_COMMS,
    data_dir: str | os.PathLike[str] | None = None,
) -> dict | None:
    return _lookup_sutra(sutra_ref, comms=list(comms), data_dir=str(data_dir) if data_dir is not None else None)


def search_sutras(
    term: str,
    *,
    data_dir: str | os.PathLike[str] | None = None,
    max_results: int = 30,
) -> list[dict]:
    return _search_sutras(term, data_dir=str(data_dir) if data_dir is not None else None, max_results=max_results)


def verify_sutra_citations(
    text: str,
    *,
    data_dir: str | os.PathLike[str] | None = None,
) -> list[dict]:
    return _verify_sutra_citations(text, data_dir=str(data_dir) if data_dir is not None else None)


def lookup_babylon(
    word: str,
    babylon_paths: Iterable[str | os.PathLike[str]],
    *,
    max_per_dict: int = 4,
    max_chars: int = 260,
) -> dict[str, list[str]]:
    return _lookup_babylon(word, [str(p) for p in babylon_paths], max_per_dict=max_per_dict, max_chars=max_chars)


def lookup_svara(
    word: str,
    *,
    dicts_dir: str | os.PathLike[str] | None = None,
    max_per_dict: int = 4,
) -> dict[str, list[str]]:
    return _lookup_svara(word, dicts_dir=str(dicts_dir) if dicts_dir is not None else None, max_per_dict=max_per_dict)


def lookup_mw(
    word: str,
    *,
    dicts_dir: str | os.PathLike[str] | None = None,
    max_entries: int = 6,
) -> list[str]:
    return _lookup_mw(word, dicts_dir=str(dicts_dir) if dicts_dir is not None else None, max_entries=max_entries)


def main(argv: Sequence[str] | None = None) -> int:
    if argv is None:
        import sys
        argv = sys.argv[1:]
    # Printing stays in Python (Rust println! bypasses sys.stdout capture);
    # lookups delegate to the Rust core via the shell functions above.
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
