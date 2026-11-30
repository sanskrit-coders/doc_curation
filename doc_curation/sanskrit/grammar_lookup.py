"""Fast lookup and citation-verification helpers for Pāṇini grammar and Vedic svara dicts.

Reads local `aShTAdhyAyI-com-data` JSON files (`sutraani/data.txt`, `kashika.txt`,
`balamanorama.txt`, `padamanjari.txt`, `sutrartha_english.txt`, etc.) and StarDict
`.babylon` files (`*svara*/*.babylon`, `mw-cologne.babylon`).

CLI usage:
    python -m doc_curation.sanskrit.grammar_lookup sutra 6.1.223 6.2.49
    python -m doc_curation.sanskrit.grammar_lookup search "गतिरनन्तर"
    python -m doc_curation.sanskrit.grammar_lookup svara विष्णवे
    python -m doc_curation.sanskrit.grammar_lookup mw वार्त
    python -m doc_curation.sanskrit.grammar_lookup verify path/to/draft.txt
"""

from __future__ import annotations

import argparse
from functools import lru_cache
import glob
import json
import os
from pathlib import Path
import re
from typing import Iterable, Sequence

DEFAULT_ASHTADHYAYI_DATA_DIR = os.path.expanduser(
    "~/gitland/sanskrit/raw_etexts/vyAkaraNam/aShTAdhyAyI-com-data"
)
DEFAULT_DICTS_DIR = os.path.expanduser("~/gitland/indic-dict/dicts")
DEFAULT_COMMS = ("kashika", "balamanorama", "padamanjari", "sutrartha_english")

_DEV_TO_ASCII = str.maketrans("०१२३४५६७८९", "0123456789")
_NON_PANINI_PREFIX_RE = re.compile(
    r"(ऋग्|ऋ॰|अथर्व|अ॰|तै॰|तैत्ति|वाज|श॰|शत|मै॰|काठ|तन्त्रा|पञ्चविं|अमर|उणा|प०उ०|फिट्|फि॰|"
    r"महाभा|काशि|बालम|निघ|निरु|एकाग्नि|मीमां|जैमि|मार्कण्डेय|मालिनी|प्रयोग|ताण्ड्य|"
    r"RV|AV|TS|TB|TA|TĀ|VS|SB|ŚB|MS|KS|Phiṭ|Uṇādi|PB|Amara|Jaimini|MVT|TĀ)",
    re.IGNORECASE,
)


def default_ashtadhyayi_dir() -> Path:
    override = os.environ.get("ASHTADHYAYI_DATA_DIR", "").strip()
    return Path(os.path.expanduser(override or DEFAULT_ASHTADHYAYI_DATA_DIR))


def default_dicts_dir() -> Path:
    override = os.environ.get("INDIC_DICTS_DIR", "").strip()
    return Path(os.path.expanduser(override or DEFAULT_DICTS_DIR))


def to_sutra_id(dotted_or_id: str) -> str:
    """Convert a dotted sūtra reference (`6.1.223` or `६.१.२२३`) into 5-digit ID (`61223`)."""
    cleaned = (dotted_or_id or "").strip().translate(_DEV_TO_ASCII)
    if "." in cleaned:
        parts = cleaned.split(".")
        if len(parts) != 3 or not all(p.isdigit() for p in parts):
            raise ValueError(f"Invalid dotted sūtra reference: {dotted_or_id!r}")
        a, p, n = parts
        return f"{int(a)}{int(p)}{int(n):03d}"
    return cleaned


def to_dotted_sutra(sutra_row: dict) -> str:
    return f"{sutra_row['a']}.{sutra_row['p']}.{sutra_row['n']}"


@lru_cache(maxsize=8)
def load_sutras(data_dir: str | None = None) -> dict[str, dict]:
    """Load `sutraani/data.txt` indexed by 5-digit sūtra ID (`i`)."""
    base = Path(data_dir) if data_dir else default_ashtadhyayi_dir()
    path = base / "sutraani" / "data.txt"
    raw = json.loads(path.read_text(encoding="utf-8"))
    return {str(row["i"]): row for row in raw["data"]}


@lru_cache(maxsize=32)
def load_commentary(comm: str, data_dir: str | None = None) -> dict[str, str]:
    """Load one commentary map (e.g. `kashika`, `balamanorama`) indexed by 5-digit sūtra ID."""
    base = Path(data_dir) if data_dir else default_ashtadhyayi_dir()
    path = base / "sutraani" / f"{comm}.txt"
    if not path.exists():
        return {}
    return json.loads(path.read_text(encoding="utf-8"))


def lookup_sutra(
    sutra_ref: str,
    *,
    comms: Sequence[str] = DEFAULT_COMMS,
    data_dir: str | os.PathLike[str] | None = None,
) -> dict | None:
    """Look up a Pāṇini sūtra by dotted number (`6.1.223` / `६.१.२२३`) or 5-digit ID."""
    dir_key = str(Path(data_dir)) if data_dir else None
    smap = load_sutras(dir_key)
    sid = to_sutra_id(sutra_ref)
    row = smap.get(sid)
    if not row:
        return None
    commentaries: dict[str, str] = {}
    for comm in comms:
        cmap = load_commentary(comm, dir_key)
        txt = cmap.get(sid, "")
        if txt:
            commentaries[comm] = txt
    return {
        "id": sid,
        "dotted": to_dotted_sutra(row),
        "sutra": row.get("s", ""),
        "anuvrtti": row.get("ss", ""),
        "commentaries": commentaries,
    }


def search_sutras(
    term: str,
    *,
    data_dir: str | os.PathLike[str] | None = None,
    max_results: int = 30,
) -> list[dict]:
    """Substring search across Pāṇini sūtra text and anuvṛtti."""
    dir_key = str(Path(data_dir)) if data_dir else None
    smap = load_sutras(dir_key)
    hits: list[dict] = []
    for row in smap.values():
        if term in row.get("s", "") or term in row.get("ss", ""):
            hits.append(
                {
                    "id": str(row["i"]),
                    "dotted": to_dotted_sutra(row),
                    "sutra": row.get("s", ""),
                    "anuvrtti": row.get("ss", ""),
                }
            )
            if len(hits) >= max_results:
                break
    return hits


def _norm_devanagari(text: str) -> str:
    stripped = re.sub(r"[॒॑᳓᳙᳘᳜ःँं\u200c\u200d]", "", text or "")
    return re.sub(r"[^ऀ-ॿ]", "", stripped)


def verify_sutra_citations(
    text: str,
    *,
    data_dir: str | os.PathLike[str] | None = None,
) -> list[dict]:
    """Audit dotted Pāṇini sūtra citations (`X.Y.Z` / `१.२.३`) inside `text`.

    Returns a list of findings (empty when every detected Pāṇini citation matches).
    Each finding has `kind` (`'invalid_id'` or `'text_mismatch'`), `dotted`, `actual`,
    and `context`. Skips citations clearly preceded by Vedic/Phiṭ/Uṇādi/Purāṇa markers.
    """
    dir_key = str(Path(data_dir)) if data_dir else None
    smap = load_sutras(dir_key)
    by_dotted = {to_dotted_sutra(r): r.get("s", "") for r in smap.values()}

    findings: list[dict] = []
    text_s = text or ""
    pattern = re.compile(r"(?<![०-९0-9.])([१-८1-8]\.[१-४1-4]\.[०-९0-9]{1,3})(?![०-९0-9.])")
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
            findings.append(
                {"kind": "invalid_id", "dotted": dotted_norm, "actual": None, "context": ctx}
            )
            continue
        anorm = _norm_devanagari(actual)
        ctx_norm = _norm_devanagari(pre_line[-35:] + post_line[:45])
        if len(anorm) >= 4 and anorm[:4] not in ctx_norm:
            # Flag only when quoted Devanagari text sits immediately adjacent to the number
            if re.search(r'[`«"\'‘“][ऀ-ॿ]{3,}', post_line[:25]) or re.search(
                r'[ऀ-ॿ]{3,}[`»"\'’”]\s*[\(\[]?\s*$', pre_line[-25:]
            ):
                findings.append(
                    {
                        "kind": "text_mismatch",
                        "dotted": dotted_norm,
                        "actual": actual,
                        "context": ctx,
                    }
                )
    return findings


def lookup_babylon(
    word: str,
    babylon_paths: Iterable[str | os.PathLike[str]],
    *,
    max_per_dict: int = 4,
    max_chars: int = 260,
) -> dict[str, list[str]]:
    """Look up exact headword `word` across one or more StarDict `.babylon` files."""
    results: dict[str, list[str]] = {}
    for bpath in babylon_paths:
        path = Path(bpath)
        if not path.exists():
            continue
        name = path.stem
        text = path.read_text(encoding="utf-8", errors="ignore")
        hits: list[str] = []
        for entry in text.split("\n\n"):
            head, _, body = entry.partition("\n")
            if word in head.split("|"):
                hits.append(body.strip()[:max_chars].replace("\n", " "))
                if len(hits) >= max_per_dict:
                    break
        if hits:
            results[name] = hits
    return results


def lookup_svara(
    word: str,
    *,
    dicts_dir: str | os.PathLike[str] | None = None,
    max_per_dict: int = 4,
) -> dict[str, list[str]]:
    """Look up Vedic pada-svara / prakṛti-svara entries for `word` across local `*svara*` dicts."""
    base = Path(dicts_dir) if dicts_dir else default_dicts_dir()
    paths = sorted(glob.glob(str(base / "stardict-sanskrit-kAvya" / "*svara*" / "*.babylon")))
    return lookup_babylon(word, paths, max_per_dict=max_per_dict, max_chars=260)


def lookup_mw(
    word: str,
    *,
    dicts_dir: str | os.PathLike[str] | None = None,
    max_entries: int = 6,
) -> list[str]:
    """Look up `word` in the local Monier-Williams (`mw-cologne.babylon`) dictionary."""
    base = Path(dicts_dir) if dicts_dir else default_dicts_dir()
    mw_path = base / "stardict-sanskrit" / "sa-head" / "en-entries" / "mw-cologne" / "mw-cologne.babylon"
    res = lookup_babylon(word, [mw_path], max_per_dict=max_entries, max_chars=400)
    return res.get("mw-cologne", [])


def _build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        description="Lookup Pāṇini sūtras, Vedic svara dicts, and Monier-Williams, or verify citations."
    )
    parser.add_argument("--data-dir", default=None, help="Path to aShTAdhyAyI-com-data directory")
    parser.add_argument("--dicts-dir", default=None, help="Path to indic-dict/dicts directory")
    sub = parser.add_subparsers(dest="cmd", required=True)

    p_sutra = sub.add_parser("sutra", help="Look up one or more Pāṇini sūtras with commentaries")
    p_sutra.add_argument("ids", nargs="+", help="Sūtra IDs like 6.1.223, ६.२.४९, or 61223")
    p_sutra.add_argument("--comms", default=",".join(DEFAULT_COMMS))
    p_sutra.add_argument("--limit", type=int, default=800)

    p_search = sub.add_parser("search", help="Search sūtra text and anuvṛtti by substring")
    p_search.add_argument("term")
    p_search.add_argument("--max", type=int, default=30)

    p_svara = sub.add_parser("svara", help="Look up a word across Vedic *svara* Babylon dictionaries")
    p_svara.add_argument("word")

    p_mw = sub.add_parser("mw", help="Look up a word in Monier-Williams (mw-cologne.babylon)")
    p_mw.add_argument("word")

    p_verify = sub.add_parser("verify", help="Verify Pāṇini sūtra citations in one or more text files")
    p_verify.add_argument("files", nargs="+")
    return parser


def main(argv: Sequence[str] | None = None) -> int:
    parser = _build_parser()
    args = parser.parse_args(argv)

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
                print(
                    f"[{item['kind']}] {fpath} | {item['dotted']} "
                    f"(actual={item['actual']}) | {item['context']}"
                )
        if rc == 0:
            print("All Pāṇini sūtra citations verified.")
        return rc

    return 1


if __name__ == "__main__":
    raise SystemExit(main())
