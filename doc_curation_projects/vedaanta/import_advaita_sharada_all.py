"""Import remaining Advaita Sharada works, interleave multi-ṭīkā side-by-side pages,
and sync ALL 52 Advaita Sharada works to the vishvAsa source-to-site-page catalog (map.tsv).

Imports / upgrades:
1. Bṛhadāraṇyaka Upaniṣad Śaṅkarabhāṣya + Ānandagiri (AB) + Sureśvara Vārttika (BRV + Sambandhavārttika)
   across ALL 6 adhyāyas into vedAH_yajuH/.../17_bRhadAraNyakopaniShat/shankaraH/sarva-prastutiH/.
2. Taittirīya Upaniṣad Śaṅkarabhāṣya + Ānandagiri (AT) + Sureśvara Vārttika (TV) + Vanamālā (TVN)
   across ALL 3 vallīs into vedAH_yajuH/.../05_taittirIyopaniShat/shankaraH/sarva-prastutiH/.
3. Pañcaratna-stotrāṇi (12 stotras) into AgamaH_brAhmaH/.../shAnkara-darshanam/kAvaym/padyam/pancharatna-stotrANi/.
4. Catalogs ALL 52 Advaita Sharada works in map.tsv with prefix `advaitasharada:<slug>`.
"""

from __future__ import annotations

import json
import os
import re
from collections import defaultdict
from typing import Dict, List, Sequence, Tuple

import requests
from bs4 import BeautifulSoup
from indic_transliteration import sanscript

from curation_utils import file_helper
import shutil
import subprocess
from md_curation.content_processor.details import common as details_common
from md_curation.library import arrangement
from doc_curation.scraping.misc_sites.advaita_shaaradaa import (
    build_multitika_units,
    clean_split_html as clean_html,
    format_vyakhya_items,
    render_multitika_cluster as render_cluster,
)

BASE_URL = "https://advaitasharada.sringeri.net"
CACHE_DIR = "/tmp/opencode/advaita_sharada_all_cache"
VISHVASA = "/home/vvasuki/gitland/vishvAsa"
MAP_SOURCE = "LLM-gemini-4-neon"

SESS = requests.Session()


def fetch_cached(url: str, rel: str) -> str:
  fp = os.path.join(CACHE_DIR, rel)
  if os.path.exists(fp):
    return open(fp, encoding="utf-8").read()
  os.makedirs(os.path.dirname(fp), exist_ok=True)
  r = SESS.get(url, timeout=30)
  r.raise_for_status()
  with open(fp, "w", encoding="utf-8") as f:
    f.write(r.text)
  return r.text


def clean_html(html: str, *, line_sep: str = "  \n") -> str:
  soup = BeautifulSoup(html, "html.parser")
  for sp in soup.select("span.pratika-head, span.pratika"):
    txt = sp.get_text(" ", strip=True).replace("\u00ad", "").replace("\u00a0", " ")
    if txt:
      sp.replace_with(f"**{txt}**")
  raw = re.sub(r"<br\s*/?>", "\n", str(soup))
  text = BeautifulSoup(raw, "html.parser").get_text()
  text = text.replace("\u00ad", "").replace("\u00a0", " ")
  lines = [re.sub(r"[ \t]+", " ", ln).strip() for ln in text.splitlines()]
  lines = [ln for ln in lines if ln]
  return line_sep.join(lines).strip()


def format_vyakhya_items(items: Sequence[dict]) -> str:
  parts = []
  for it in items:
    lemma = (it.get("lemma") or "").replace("\u00ad", "").strip()
    body = clean_html(it.get("html", ""), line_sep="  \n")
    if not body:
      continue
    if lemma and len(lemma) <= 120 and "\n" not in lemma and not body.startswith(f"**{lemma}"):
      parts.append(f"**{lemma}**  \n{body}")
    else:
      parts.append(body)
  return "\n\n".join(parts)


def render_cluster(
    mula_text: str,
    tika_blocks: Sequence[Tuple[str, str]],
) -> str:
  vp = f"<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\n{mula_text}\n</details>"
  inner = [f"<details><summary>मूलम्</summary>\n\n{mula_text}\n</details>"]
  for title, body in tika_blocks:
    if body.strip():
      inner.append(f"<details><summary>{title}</summary>\n\n{body.strip()}\n</details>")
  st = "<details><summary>सर्वाष् टीकाः</summary>\n\n" + "\n\n".join(inner) + "\n</details>"
  return f"{vp}\n\n{st}"


def build_multitika_units(
    read_html: str,
    vyakhyas: Sequence[Tuple[str, str, dict]],
) -> List[dict]:
  """Parse a /read/{work}/{ch}/ page and pair EVERY unit with all provided vyākhyā JSON dicts.

  Returns list of dicts: {"kind": "heading"|"cluster", "section_id": ..., "title": ..., "mula": ..., "tikas": [(title, body)]}
  """
  soup = BeautifulSoup(read_html, "html.parser")
  all_vyakhya_keys = set()
  for _, _, vj in vyakhyas:
    all_vyakhya_keys.update(vj.keys())

  out: List[dict] = []
  pending_verse: List[str] = []
  current: dict | None = None
  cur_section = None

  def flush():
    nonlocal current
    if current is None:
      return
    mula = "\n\n".join(p for p in current["mula_parts"] if p)
    tika_blocks = []
    for _, t_label, vj in vyakhyas:
      # Collect vyākhya items attached to ANY unit_id folded into this cluster
      items = []
      for uid in current["unit_ids"]:
        if uid in vj:
          items.extend(vj[uid])
      if items:
        body = format_vyakhya_items(items)
        if body:
          tika_blocks.append((t_label, body))
    if mula or tika_blocks:
      out.append({
          "kind": "cluster",
          "section_id": current["section_id"],
          "unit_ids": current["unit_ids"],
          "mula": mula,
          "tikas": tika_blocks,
      })
    current = None

  for tag in soup.select("p.chapter-head, p.unit, div.unit"):
    classes = tag.get("class", [])
    uid = tag.get("id") or ""
    if "chapter-head" in classes:
      flush()
      if pending_verse:
        current = {"section_id": cur_section, "unit_ids": [], "mula_parts": list(pending_verse)}
        pending_verse.clear()
        flush()
      head = tag.get_text(" ", strip=True).replace("\u00ad", "")
      out.append({"kind": "chapter-head", "title": head, "uid": uid})
      continue

    if "kind-heading" in classes:
      flush()
      if pending_verse:
        current = {"section_id": cur_section, "unit_ids": [], "mula_parts": list(pending_verse)}
        pending_verse.clear()
        flush()
      head = clean_html(tag.decode_contents(), line_sep=" ")
      cur_section = uid or cur_section
      out.append({"kind": "heading", "title": head, "uid": uid})
      # If any vyākhyā attaches directly to this heading uid (e.g. BR_C01_S01 in BRV!), emit it!
      if uid and uid in all_vyakhya_keys:
        tika_blocks = []
        for _, t_label, vj in vyakhyas:
          if uid in vj:
            body = format_vyakhya_items(vj[uid])
            if body:
              tika_blocks.append((t_label, body))
        if tika_blocks:
          out.append({"kind": "section-tika", "section_id": uid, "tikas": tika_blocks})
      continue

    if "verse" in classes:
      flush()
      vel = tag.select_one(".verse-text")
      vtxt = clean_html((vel or tag).decode_contents(), line_sep="  \n")
      if uid in all_vyakhya_keys:
        current = {"section_id": cur_section, "unit_ids": [uid], "mula_parts": [vtxt]}
      else:
        pending_verse.append(vtxt)
      continue

    txt = clean_html(tag.decode_contents(), line_sep="  \n")
    if not txt:
      continue

    if uid in all_vyakhya_keys or re.match(r"^.+_(B|I)\d+$", uid):
      flush()
      mula_parts = list(pending_verse) + [txt]
      pending_verse.clear()
      current = {"section_id": cur_section, "unit_ids": [uid] if uid else [], "mula_parts": mula_parts}
    elif current is not None:
      if uid:
        current["unit_ids"].append(uid)
      current["mula_parts"].append(txt)
    else:
      mula_parts = list(pending_verse) + [txt]
      pending_verse.clear()
      current = {"section_id": cur_section, "unit_ids": [uid] if uid else [], "mula_parts": mula_parts}

  flush()
  if pending_verse:
    out.append({
        "kind": "cluster",
        "section_id": cur_section,
        "unit_ids": [],
        "mula": "\n\n".join(pending_verse),
        "tikas": [],
    })
  return out


# ---------------------------------------------------------------------------
# 1. Bṛhadāraṇyaka Upaniṣad (all 6 adhyāyas, AB + BRV + Sambandhavārttika)
# ---------------------------------------------------------------------------

def import_brihadaranyaka() -> None:
  dest_root = os.path.join(
      VISHVASA,
      "vedAH_yajuH/content/vAjasaneyam/kANvam/shatapatha-brAhmaNam/17_bRhadAraNyakopaniShat/shankaraH/sarva-prastutiH",
  )
  os.makedirs(dest_root, exist_ok=True)
  print("=== Importing Bṛhadāraṇyaka Upaniṣad (6 adhyāyas, AB + BRV + Sambandhavārttika) ===")

  # 1a. Sambandhavārttika (1-0-1, 1-0-2, 1-0-3)
  sv_parts = []
  for part in ["1-0-1", "1-0-2", "1-0-3"]:
    html = fetch_cached(
        f"{BASE_URL}/read/brihadaranyakabhashya-vartika/{part}/",
        f"read/brihadaranyakabhashya-vartika/{part}.html",
    )
    soup = BeautifulSoup(html, "html.parser")
    for u in soup.select("p.unit, div.unit"):
      t = clean_html(u.decode_contents(), line_sep="  \n")
      if t:
        sv_parts.append(t)
  sv_dir = os.path.join(dest_root, "1")
  os.makedirs(sv_dir, exist_ok=True)
  sv_md = (
      '+++\ntitle = "० सम्बन्ध-वार्तिकम्"\n+++\n\n'
      "<details open><summary>सुरेश्वरः - बृहदारण्यकोपनिषद्भाष्यवार्तिकम् (सम्बन्ध-वार्तिकम्)</summary>\n\n"
      + "\n\n".join(sv_parts)
      + "\n</details>\n"
  )
  assert details_common.has_balanced_details(sv_md)
  with open(os.path.join(sv_dir, "0_sambandha-vArttikam.md"), "w", encoding="utf-8") as f:
    f.write(sv_md)
  print(f"  Sambandhavārttika: {len(sv_parts)} units, {len(sv_md):,} chars")

  # 1b. All 6 Adhyāyas split by Brāhmaṇa (BR_C0x_S0y -> {x}/{y}.md)
  total_files = 0
  total_ab_used = 0
  total_brv_used = 0
  for ch in range(1, 7):
    read_html = fetch_cached(
        f"{BASE_URL}/read/brihadaranyaka-bhashya/{ch}/",
        f"read/brihadaranyaka-bhashya/{ch}.html",
    )
    ab_json = json.loads(fetch_cached(
        f"{BASE_URL}/vyakhya/brihadaranyaka-bhashya/{ch}.AB.json",
        f"vyakhya/brihadaranyaka-bhashya/{ch}.AB.json",
    ))
    brv_json = json.loads(fetch_cached(
        f"{BASE_URL}/vyakhya/brihadaranyaka-bhashya/{ch}.BRV.json",
        f"vyakhya/brihadaranyaka-bhashya/{ch}.BRV.json",
    ))

    # Build units with AB paired per base unit; BRV attached per Brāhmaṇa section (BR_C0x_S0y)
    items = build_multitika_units(
        read_html,
        [("AB", "आनन्दगिरिः - टीका", ab_json)],
    )

    # Group items by Brāhmaṇa number S01..S15
    by_brahmana: Dict[int, List[dict]] = defaultdict(list)
    brahmana_titles: Dict[int, str] = {}
    cur_s = 1
    for it in items:
      if it["kind"] == "heading":
        m = re.search(r"BR_C\d+_S(\d+)", it.get("uid") or "")
        if m:
          cur_s = int(m.group(1))
        brahmana_titles[cur_s] = it["title"]
      elif it["kind"] == "cluster":
        # Check unit_ids for S## in case heading didn't carry it
        for uid in it.get("unit_ids", []):
          m = re.search(r"BR_C\d+_S(\d+)", uid)
          if m:
            cur_s = int(m.group(1))
            break
        by_brahmana[cur_s].append(it)

    ch_dir = os.path.join(dest_root, str(ch))
    os.makedirs(ch_dir, exist_ok=True)
    # Remove any old numeric files in ch_dir before rewriting cleanly? No, overwrite exact {s}.md
    for s_num in sorted(by_brahmana.keys()):
      dev_num = sanscript.transliterate(str(s_num), sanscript.IAST, sanscript.DEVANAGARI)
      b_title = brahmana_titles.get(s_num, dev_num)
      md_parts = [f'+++\ntitle = "{dev_num} {b_title}"\n+++']
      brv_key = f"BR_C{ch:02d}_S{s_num:02d}"
      if brv_key in brv_json:
        brv_body = format_vyakhya_items(brv_json[brv_key])
        if brv_body:
          total_brv_used += len(brv_json[brv_key])
          md_parts.append(
              "<details><summary>सर्वाष् टीकाः</summary>\n\n"
              f"<details><summary>सुरेश्वरः - बृहदारण्यकोपनिषद्भाष्यवार्तिकम्</summary>\n\n{brv_body}\n</details>\n"
              "</details>"
          )
      for cl in by_brahmana[s_num]:
        if cl["tikas"]:
          total_ab_used += 1
        md_parts.append(render_cluster(cl["mula"], cl["tikas"]))
      content = "\n\n".join(md_parts) + "\n"
      assert details_common.has_balanced_details(content), f"Unbalanced {ch}/{s_num}.md"
      out_fp = os.path.join(ch_dir, f"{s_num:02d}.md" if s_num >= 10 else f"{s_num}.md")
      with open(out_fp, "w", encoding="utf-8") as f:
        f.write(content)
      total_files += 1

  # Write/update root _index.md with Sources attribution
  idx_fp = os.path.join(dest_root, "_index.md")
  idx_md = (
      '+++\ntitle = "+सर्व-प्रस्तुतिः"\n+++\n\n'
      "<details><summary>Sources</summary>\n\n"
      "- **Advaita Sharada (Sringeri):** "
      "[बृहदारण्यकोपनिषद्भाष्यम्](https://advaitasharada.sringeri.net/read/brihadaranyaka-bhashya/1/), "
      "[आनन्दगिरिः - टीका](https://advaitasharada.sringeri.net/split/brihadaranyaka-bhashya/1/AB/), "
      "[सुरेश्वरः - बृहदारण्यकोपनिषद्भाष्यवार्तिकम्](https://advaitasharada.sringeri.net/split/brihadaranyaka-bhashya/1/BRV/) "
      "([सम्बन्ध-वार्तिकम्](https://advaitasharada.sringeri.net/read/brihadaranyakabhashya-vartika/1-0-1/))\n"
      "</details>\n"
  )
  with open(idx_fp, "w", encoding="utf-8") as f:
    f.write(idx_md)
  arrangement.fix_index_files(dir_path=dest_root, transliteration_target=sanscript.DEVANAGARI, dry_run=False)
  print(f"  Bṛhadāraṇyaka complete: {total_files} brāhmaṇa files + Sambandhavārttika | AB clusters={total_ab_used} | BRV items={total_brv_used}")


# ---------------------------------------------------------------------------
# 2. Taittirīya Upaniṣad (3 vallīs, AT + TV + TVN)
# ---------------------------------------------------------------------------

def import_taittiriya() -> None:
  dest_root = os.path.join(
      VISHVASA,
      "vedAH_yajuH/content/taittirIyam/sArasvata-vibhAgaH/AraNyakam/TIkA/05_taittirIyopaniShat/shankaraH/sarva-prastutiH",
  )
  os.makedirs(dest_root, exist_ok=True)
  print("\n=== Importing Taittirīya Upaniṣad (3 vallīs, AT + TV + TVN) ===")

  valli_specs = [
      ("1", "01_shIxA-vallI.md", "०१ शीक्षा-वल्ली"),
      ("2", "02_brahmAnanda-vallI.md", "०२ ब्रह्मानन्द-वल्ली"),
      ("3", "03_bhRgu-vallI.md", "०३ भृगु-वल्ली"),
  ]
  for ch, fname, title in valli_specs:
    read_html = fetch_cached(
        f"{BASE_URL}/read/taittiriya-bhashya/{ch}/",
        f"read/taittiriya-bhashya/{ch}.html",
    )
    at_json = json.loads(fetch_cached(
        f"{BASE_URL}/vyakhya/taittiriya-bhashya/{ch}.AT.json",
        f"vyakhya/taittiriya-bhashya/{ch}.AT.json",
    ))
    tv_json = json.loads(fetch_cached(
        f"{BASE_URL}/vyakhya/taittiriya-bhashya/{ch}.TV.json",
        f"vyakhya/taittiriya-bhashya/{ch}.TV.json",
    ))
    tvn_json = json.loads(fetch_cached(
        f"{BASE_URL}/vyakhya/taittiriya-bhashya/{ch}.TVN.json",
        f"vyakhya/taittiriya-bhashya/{ch}.TVN.json",
    ))

    items = build_multitika_units(
        read_html,
        [
            ("AT", "आनन्दगिरिः - टीका", at_json),
            ("TV", "सुरेश्वरः - तैत्तिरीयोपनिषद्भाष्यवार्तिकम्", tv_json),
            ("TVN", "अच्युतकृष्णानन्द-तीर्थः - वनमाला", tvn_json),
        ],
    )
    # Check 100% vyākhya key coverage
    used_uids = set()
    for it in items:
      used_uids.update(it.get("unit_ids", []))
      if it.get("section_id"):
        used_uids.add(it["section_id"])
    orphan_blocks = []
    for label, vj in [
        ("आनन्दगिरिः - टीका", at_json),
        ("सुरेश्वरः - तैत्तिरीयोपनिषद्भाष्यवार्तिकम्", tv_json),
        ("अच्युतकृष्णानन्द-तीर्थः - वनमाला", tvn_json),
    ]:
      for k, v in vj.items():
        if k not in used_uids:
          body = format_vyakhya_items(v)
          if body:
            orphan_blocks.append((label, body))

    md_parts = [f'+++\ntitle = "{title}"\n+++']
    for it in items:
      if it["kind"] == "heading":
        md_parts.append(f"## {it['title']}")
      elif it["kind"] == "section-tika":
        inner = [f"<details><summary>{t}</summary>\n\n{b}\n</details>" for t, b in it["tikas"]]
        md_parts.append("<details><summary>सर्वाष् टीकाः</summary>\n\n" + "\n\n".join(inner) + "\n</details>")
      elif it["kind"] == "cluster":
        md_parts.append(render_cluster(it["mula"], it["tikas"]))
    if orphan_blocks:
      inner = [f"<details><summary>{t}</summary>\n\n{b}\n</details>" for t, b in orphan_blocks]
      md_parts.append("<details><summary>सर्वाष् टीकाः</summary>\n\n" + "\n\n".join(inner) + "\n</details>")

    content = "\n\n".join(md_parts) + "\n"
    assert details_common.has_balanced_details(content), f"Unbalanced Taittirīya {fname}"
    with open(os.path.join(dest_root, fname), "w", encoding="utf-8") as f:
      f.write(content)
    print(f"  {fname}: {len(content):,} chars (orphans={len(orphan_blocks)})")

  idx_md = (
      '+++\ntitle = "+सर्व-प्रस्तुतिः"\n+++\n\n'
      "<details><summary>Sources</summary>\n\n"
      "- **Advaita Sharada (Sringeri):** "
      "[तैत्तिरीयोपनिषद्भाष्यम्](https://advaitasharada.sringeri.net/read/taittiriya-bhashya/1/), "
      "[आनन्दगिरिः - टीका](https://advaitasharada.sringeri.net/split/taittiriya-bhashya/1/AT/), "
      "[सुरेश्वरः - तैत्तिरीयोपनिषद्भाष्यवार्तिकम्](https://advaitasharada.sringeri.net/split/taittiriya-bhashya/1/TV/), "
      "[अच्युतकृष्णानन्द-तीर्थः - वनमाला](https://advaitasharada.sringeri.net/split/taittiriya-bhashya/1/TVN/)\n"
      "</details>\n"
  )
  with open(os.path.join(dest_root, "_index.md"), "w", encoding="utf-8") as f:
    f.write(idx_md)


# ---------------------------------------------------------------------------
# 3. Pañcaratna-stotrāṇi (12 stotras)
# ---------------------------------------------------------------------------

def import_pancharatna_stotrani() -> None:
  dest_root = os.path.join(
      VISHVASA,
      "AgamaH_brAhmaH/content/shAnkara-darshanam/kAvaym/padyam/pancharatna-stotrANi",
  )
  os.makedirs(dest_root, exist_ok=True)
  print("\n=== Importing Pañcaratna-stotrāṇi (12 stotras) ===")

  for i in range(1, 13):
    html = fetch_cached(
        f"{BASE_URL}/read/pancharatna-stotrani/{i}/",
        f"read/pancharatna-stotrani/{i}.html",
    )
    soup = BeautifulSoup(html, "html.parser")
    raw_title = soup.title.string.strip() if soup.title else f"पञ्चरत्नम् {i}"
    # Extract Devanagari title after '—' and before '|'
    m = re.search(r"—\s*([^|]+)", raw_title)
    dev_title = m.group(1).strip() if m else raw_title
    units = []
    for u in soup.select("p.unit, div.unit"):
      t = clean_html(u.decode_contents(), line_sep="  \n")
      if t:
        units.append(t)
    slug = file_helper.get_storage_name(dev_title, source_script=sanscript.DEVANAGARI)
    fname = f"{i:02d}_{slug}.md"
    dev_idx = sanscript.transliterate(f"{i:02d}", sanscript.IAST, sanscript.DEVANAGARI)
    md = (
        f'+++\ntitle = "{dev_idx} {dev_title}"\n+++\n\n'
        + "\n\n".join(units)
        + "\n"
    )
    with open(os.path.join(dest_root, fname), "w", encoding="utf-8") as f:
      f.write(md)
    print(f"  {fname}: {len(units)} units")

  idx_md = (
      '+++\ntitle = "+पञ्चरत्नस्तोत्राणि"\n+++\n\n'
      "<details><summary>Sources</summary>\n\n"
      "- **Advaita Sharada (Sringeri):** [पञ्चरत्नस्तोत्राणि](https://advaitasharada.sringeri.net/read/pancharatna-stotrani/1/)\n"
      "</details>\n"
  )
  with open(os.path.join(dest_root, "_index.md"), "w", encoding="utf-8") as f:
    f.write(idx_md)


# ---------------------------------------------------------------------------
# 4. Sync ALL 52 Advaita Sharada works to map.tsv
# ---------------------------------------------------------------------------

def sync_advaita_sharada_catalog() -> None:
  print("\n=== Syncing ALL 52 Advaita Sharada works to map.tsv ===")

  # Map every Advaita Sharada /read/<slug>/ work -> (read_url, local_rel_path_under_vishvAsa)
  bs_sarva = "AgamaH_brAhmaH/content/shAnkara-darshanam/tattvam/shankaraH/brahma-sUtrANi/sarva-prastutiH/_index.md"
  br_sarva = "vedAH_yajuH/content/vAjasaneyam/kANvam/shatapatha-brAhmaNam/17_bRhadAraNyakopaniShat/shankaraH/sarva-prastutiH/_index.md"
  tt_sarva = "vedAH_yajuH/content/taittirIyam/sArasvata-vibhAgaH/AraNyakam/TIkA/05_taittirIyopaniShat/shankaraH/sarva-prastutiH/_index.md"
  ai_sarva = "vedAH_Rk/content/shAkalam/aitareya-brAhmaNam/upaniShat/shankaraH/shankaraH/sarva-prastutiH.md"
  ch_sarva = "vedAH_sAma/content/tANDyam/ChAndogya-brAhmaNam/ChAndogyopaniShat/shankaraH/sarva-prastutiH/_index.md"
  is_sarva = "vedAH_yajuH/content/vAjasaneyam/mAdhyandinam/IshAvAsyopaniShat/shAnkarAH/sarva-prastutiH.md"
  ka_sarva = "vedAH_yajuH/content/kAThakam/AraNyakam/kaThopaniShat/shankaraH/sarva-prastutiH.md"
  kp_sarva = "vedAH_sAma/content/jaiminIyam/AraNyakam/upaniShad-brAhmaNam/04/10_kenopaniShat/shankaraH/pada-bhAShyam/sarva-prastutiH.md"
  kv_sarva = "vedAH_sAma/content/jaiminIyam/AraNyakam/upaniShad-brAhmaNam/04/10_kenopaniShat/shankaraH/vAkya-bhAShyam/sarva-prastutiH.md"
  mk_sarva = "vedAH/content/atharva/mANDukyopaniShat/shankaraH/sarva-prastutiH.md"
  md_sarva = "vedAH/content/atharva/paippalAdam/muNDakopaniShat/shankaraH/sarva-prastutiH.md"
  pr_sarva = "vedAH/content/atharva/paippalAdam/prashnopaniShat/shankaraH/sarva-prastutiH.md"
  gt_sarva = "mahAbhAratam/content/vyAsaH/shlokashaH/bhagavad-gItA-parva/sarva-prastutiH/_index.md"
  sls_sarva = "AgamaH_brAhmaH/content/shAnkara-darshanam/tattvam/prakIrNam/kRShNAnanda-tIrtha-shAstra-siddhAnta-lesha-sangrahaH/sarva-prastutiH/_index.md"

  mappings: List[Tuple[str, str, str]] = [
      # Brahma-sūtra corpus (12 works)
      ("brahmasutra-bhashya", f"{BASE_URL}/read/brahmasutra-bhashya/1/", bs_sarva),
      ("panchapadika", f"{BASE_URL}/read/panchapadika/1/", bs_sarva),
      ("vaktavyakashika", f"{BASE_URL}/read/vaktavyakashika/1-1/", bs_sarva),
      ("vivaranaprameyasangraha", f"{BASE_URL}/read/vivaranaprameyasangraha/1/", bs_sarva),
      ("bhamati", f"{BASE_URL}/read/bhamati/1-1/", bs_sarva),
      ("kalpataru", f"{BASE_URL}/read/kalpataru/1/", bs_sarva),
      ("parimala", f"{BASE_URL}/read/parimala/1/", bs_sarva),
      ("ratnaprabha", f"{BASE_URL}/read/ratnaprabha/1-1/", bs_sarva),
      ("purnanandi", f"{BASE_URL}/read/purnanandi/1/", bs_sarva),
      ("nyayanirnaya", f"{BASE_URL}/read/nyayanirnaya/1-1/", bs_sarva),
      ("vaiyasika-nyayamala", f"{BASE_URL}/read/vaiyasika-nyayamala/1/", bs_sarva),
      ("nyayarakshamani", f"{BASE_URL}/read/nyayarakshamani/1-1/", bs_sarva),
      # Upaniṣads & Bhagavadgītā (26 works)
      ("aitareya-bhashya", f"{BASE_URL}/read/aitareya-bhashya/1/", ai_sarva),
      ("anandagiri-aitareya", f"{BASE_URL}/read/anandagiri-aitareya/1/", ai_sarva),
      ("bhagavadgita-bhashya", f"{BASE_URL}/read/bhagavadgita-bhashya/1/", gt_sarva),
      ("anandagiri-gita", f"{BASE_URL}/read/anandagiri-gita/1/", gt_sarva),
      ("brihadaranyaka-bhashya", f"{BASE_URL}/read/brihadaranyaka-bhashya/1/", br_sarva),
      ("anandagiri-brha", f"{BASE_URL}/read/anandagiri-brha/1-1/", br_sarva),
      ("brihadaranyakabhashya-vartika", f"{BASE_URL}/read/brihadaranyakabhashya-vartika/1-0-1/", br_sarva),
      ("chandogya-bhashya", f"{BASE_URL}/read/chandogya-bhashya/1/", ch_sarva),
      ("anandagiri-chandogya", f"{BASE_URL}/read/anandagiri-chandogya/1-1/", ch_sarva),
      ("isha-bhashya", f"{BASE_URL}/read/isha-bhashya/1/", is_sarva),
      ("anandagiri-isha", f"{BASE_URL}/read/anandagiri-isha/1/", is_sarva),
      ("kathaka-bhashya", f"{BASE_URL}/read/kathaka-bhashya/1/", ka_sarva),
      ("anandagiri-kathaka", f"{BASE_URL}/read/anandagiri-kathaka/1/", ka_sarva),
      ("kena-pada-bhashya", f"{BASE_URL}/read/kena-pada-bhashya/1/", kp_sarva),
      ("anandagiri-kena-pada", f"{BASE_URL}/read/anandagiri-kena-pada/1/", kp_sarva),
      ("kena-vakya-bhashya", f"{BASE_URL}/read/kena-vakya-bhashya/1/", kv_sarva),
      ("anandagiri-kena-vakya", f"{BASE_URL}/read/anandagiri-kena-vakya/1/", kv_sarva),
      ("mandukya-karika-bhashya", f"{BASE_URL}/read/mandukya-karika-bhashya/1/", mk_sarva),
      ("anandagiri-mandukya", f"{BASE_URL}/read/anandagiri-mandukya/1-1/", mk_sarva),
      ("mundaka-bhashya", f"{BASE_URL}/read/mundaka-bhashya/1/", md_sarva),
      ("anandagiri-mundaka", f"{BASE_URL}/read/anandagiri-mundaka/1/", md_sarva),
      ("prashna-bhashya", f"{BASE_URL}/read/prashna-bhashya/1/", pr_sarva),
      ("anandagiri-prashna", f"{BASE_URL}/read/anandagiri-prashna/1/", pr_sarva),
      ("taittiriya-bhashya", f"{BASE_URL}/read/taittiriya-bhashya/1/", tt_sarva),
      ("anandagiri-taittiriya", f"{BASE_URL}/read/anandagiri-taittiriya/1/", tt_sarva),
      ("taittiriya-vartika", f"{BASE_URL}/read/taittiriya-vartika/1/", tt_sarva),
      ("taittiriya-vanamala", f"{BASE_URL}/read/taittiriya-vanamala/1-1/", tt_sarva),
      # Prakaraṇas & Stotras (14 works)
      ("advaitasiddhi", f"{BASE_URL}/read/advaitasiddhi/1/", "AgamaH_brAhmaH/content/shAnkara-darshanam/tattvam/madhu-sUdana-sarasvatI/advaita-siddhiH/_index.md"),
      ("shastra-siddanthalesha-sangraha", f"{BASE_URL}/read/shastra-siddanthalesha-sangraha/1/", sls_sarva),
      ("krishnalankara", f"{BASE_URL}/read/krishnalankara/1-1/", sls_sarva),
      ("vedantaparibhasha", f"{BASE_URL}/read/vedantaparibhasha/1/", "AgamaH_brAhmaH/content/shAnkara-darshanam/tattvam/prakIrNam/dharmarAjAdhvarI_vedAnta-paribhAShA/_index.md"),
      ("vedantasara", f"{BASE_URL}/read/vedantasara/0/", "AgamaH_brAhmaH/content/shAnkara-darshanam/tattvam/prakIrNam/sadAnanda-yogI_vedAnta-sAraH.md"),
      ("shrutisarasamuddharanam", f"{BASE_URL}/read/shrutisarasamuddharanam/0/", "AgamaH_brAhmaH/content/shAnkara-darshanam/tattvam/prakIrNam/toTakaH/shruti-sAra-samuddharaNam.md"),
      ("hastamalakiya-bhashya", f"{BASE_URL}/read/hastamalakiya-bhashya/0/", "AgamaH_brAhmaH/content/shAnkara-darshanam/tattvam/shankaraH/prakaraNa-granthaH/hastAmalakIya-bhAShyam.md"),
      ("hastamalakiyam", f"{BASE_URL}/read/hastamalakiyam/0/", "AgamaH_brAhmaH/content/shAnkara-darshanam/tattvam/shankaraH/prakaraNa-granthaH/hastAmalakIya-bhAShyam.md"),
      ("sarvavedantasiddhantasarasangraha", f"{BASE_URL}/read/sarvavedantasiddhantasarasangraha/0-1/", "AgamaH_brAhmaH/content/shAnkara-darshanam/tattvam/shankaraH/prakaraNa-granthaH/sarva-vedAnta-siddhAnta-sAra-sangrahaH.md"),
      ("shatashloki", f"{BASE_URL}/read/shatashloki/0/", "AgamaH_brAhmaH/content/shAnkara-darshanam/tattvam/shankaraH/prakaraNa-granthaH/shata-shlokI.md"),
      ("aparoksanubhutih", f"{BASE_URL}/read/aparoksanubhutih/1/", "AgamaH_brAhmaH/content/shAnkara-darshanam/tattvam/prakIrNam/aparoxAnubhUtiH.md"),
      ("sridaksinamurtistotram", f"{BASE_URL}/read/sridaksinamurtistotram/1/", "AgamaH_brAhmaH/content/shAnkara-darshanam/tattvam/pramANa-advaitam/daksinamurti_dakshinamurtyashtaka/sarva-prastutiH/_index.md"),
      ("pancharatna-stotrani", f"{BASE_URL}/read/pancharatna-stotrani/1/", "AgamaH_brAhmaH/content/shAnkara-darshanam/kAvaym/padyam/pancharatna-stotrANi/_index.md"),
  ]
  assert len(mappings) == 52, f"Expected 52 mappings, got {len(mappings)}"

  # Verify every target exists on disk!
  for slug, url, rel in mappings:
    full = os.path.join(VISHVASA, rel)
    assert os.path.exists(full), f"Missing target on disk for {slug}: {full}"

  hugo_site = shutil.which("hugo-site") or os.path.expanduser("~/.cargo/bin/hugo-site")
  existing_data = json.loads(subprocess.check_output([hugo_site, "catalog", "read"], text=True))
  existing = {r["source_path"]: r for r in existing_data["rows"]}
  to_append = []
  to_update = {}
  for slug, url, rel in mappings:
    sp = subprocess.check_output([hugo_site, "catalog", "source-path", url], text=True).strip()
    assert sp == f"advaitasharada:{slug}", f"Unexpected key {sp}"
    site_path = subprocess.check_output([hugo_site, "md-to-site-path", rel], text=True).strip()
    if sp in existing:
      if existing[sp].get("site_path") != site_path:
        to_update[sp] = site_path
    else:
      to_append.append({
          "source_path": sp,
          "archive_urls": url,
          "site_path": site_path,
          "map_source": MAP_SOURCE,
      })

  if to_append:
    res = subprocess.check_output([hugo_site, "catalog", "append", "--rows-json", "-"], input=json.dumps(to_append), text=True)
    print("  Appended:", res)
  if to_update:
    res = subprocess.check_output([hugo_site, "catalog", "update-site-paths", "--updates-json", "-"], input=json.dumps(to_update), text=True)
    print("  Updated:", res)
  print(f"  All 52 Advaita Sharada works verified on disk and synced in map.tsv (added={len(to_append)}, updated={len(to_update)})!")


if __name__ == "__main__":
  import_brihadaranyaka()
  import_taittiriya()
  import_pancharatna_stotrani()
  sync_advaita_sharada_catalog()
