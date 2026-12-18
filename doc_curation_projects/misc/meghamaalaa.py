"""Mapping and scraping runner for srivaishnavan.com (Meghamala) -> vishvAsa collections.

Delegates HTML->Markdown conversion and Tamil/Manipravalam transliteration to the
pure-Rust `doc-curation meghamaalaa` CLI (`src/scraping/misc_sites/meghamaalaa.rs`).
"""

import logging
import os.path
import shutil
import subprocess

from indic_transliteration import sanscript

VISHVASA = "/home/vvasuki/gitland/vishvAsa"
BASE_URL = "https://srivaishnavan.com"


def _doc_curation_bin():
  local = os.path.expanduser("~/.cargo/bin/doc-curation")
  if os.path.isfile(local):
    return local
  repo_rel = "/home/vvasuki/gitland/sanskrit-coders/doc_curation/target/release/doc-curation"
  if os.path.isfile(repo_rel):
    return repo_rel
  return shutil.which("doc-curation") or "doc-curation"


def dump_text(url, dest_path, source_script="devanagari", overwrite=False, dry_run=False):
  cmd = [
    _doc_curation_bin(),
    "meghamaalaa",
    "dump-text",
    url,
    dest_path,
    "--source-script",
    source_script,
  ]
  if overwrite:
    cmd.append("--overwrite")
  if dry_run:
    cmd.append("--dry-run")
  subprocess.run(cmd, check=True)


def dump_series(
    url,
    dest_path,
    start_index=None,
    end_index=None,
    source_script="devanagari",
    overwrite=False,
):
  cmd = [
    _doc_curation_bin(),
    "meghamaalaa",
    "dump-series",
    url,
    dest_path,
    "--source-script",
    source_script,
  ]
  if start_index is not None:
    cmd.extend(["--start-index", str(start_index)])
  if end_index is not None:
    cmd.extend(["--end-index", str(end_index)])
  if overwrite:
    cmd.append("--overwrite")
  subprocess.run(cmd, check=True)


def upanishat():
  # Kaṭhopaniṣat (Varadācārya + Raṅgarāmānuja)
  dump_text(f"{BASE_URL}/%e0%a4%a8%e0%a4%be%e0%a4%af%e0%a4%ae%e0%a4%be%e0%a4%a4%e0%a5%8d%e0%a4%ae%e0%a4%be-%e0%a4%ad%e0%a4%be%e0%a4%b7%e0%a5%8d%e0%a4%af%e0%a4%ae%e0%a5%8d/", f"{VISHVASA}/vedAH_yajuH/content/kAThakam/AraNyakam/kaThopaniShat/varadAchAryaH.md")
  dump_series(f"{BASE_URL}/%e0%a4%95%e0%a4%a0%e0%a5%8b%e0%a4%aa%e0%a4%a8%e0%a4%bf%e0%a4%b7%e0%a4%a4%e0%a5%8d-%e0%a4%aa%e0%a5%8d%e0%a4%b0%e0%a4%a5%e0%a4%ae%e0%a4%be-%e0%a4%b5%e0%a4%b2%e0%a5%8d%e0%a4%b2%e0%a5%80/", f"{VISHVASA}/vedAH_yajuH/content/kAThakam/AraNyakam/kaThopaniShat/rangarAmAnujaH")

  # Chāndogyopaniṣat
  dump_series(f"{BASE_URL}/%e0%a4%9b%e0%a4%be%e0%a4%a8%e0%a5%8d%e0%a4%a6%e0%a5%8b%e0%a4%97%e0%a5%8d%e0%a4%af%e0%a5%8b%e0%a4%aa%e0%a4%a8%e0%a4%bf%e0%a4%b7%e0%a4%a4%e0%a5%8d-%e0%a4%aa%e0%a5%8d%e0%a4%b0%e0%a4%a5%e0%a4%ae%e0%a4%83/", f"{VISHVASA}/vedAH_sAma/content/tANDyam/ChAndogya-brAhmaNam/ChAndogyopaniShat/rangarAmAnujaH/")

  # Māṇḍūkya, Muṇḍaka, Praśna
  dump_series(f"{BASE_URL}/%e0%a4%ae%e0%a4%be%e0%a4%a3%e0%a5%8d%e0%a4%a1%e0%a5%82%e0%a4%95%e0%a5%8d%e0%a4%af%e0%a5%8b%e0%a4%aa%e0%a4%a8%e0%a4%bf%e0%a4%b7%e0%a4%a4%e0%a5%8d%e0%a4%95%e0%a4%be%e0%a4%b0%e0%a4%bf%e0%a4%95%e0%a4%be/", f"{VISHVASA}/vedAH/content/atharva/mANDukyopaniShat/rAmAnuja-sampradAyaH")
  dump_series(f"{BASE_URL}/%e0%a4%ae%e0%a5%81%e0%a4%a3%e0%a5%8d%e0%a4%a1%e0%a4%95%e0%a5%8b%e0%a4%aa%e0%a4%a8%e0%a4%bf%e0%a4%b7%e0%a4%a4%e0%a5%8d-%e0%a4%aa%e0%a5%8d%e0%a4%b0%e0%a4%a5%e0%a4%ae%e0%a4%ae%e0%a5%81%e0%a4%a3%e0%a5%8d/", f"{VISHVASA}/vedAH/content/atharva/paippalAdam/muNDakopaniShat/rangarAmAnujaH")
  dump_series(f"{BASE_URL}/%e0%a4%aa%e0%a5%8d%e0%a4%b0%e0%a4%b6%e0%a5%8d%e0%a4%a8%e0%a5%8b%e0%a4%aa%e0%a4%a8%e0%a4%bf%e0%a4%b7%e0%a4%a4%e0%a5%8d-%e0%a4%aa%e0%a5%8d%e0%a4%b0%e0%a4%a5%e0%a4%ae%e0%a4%83-%e0%a4%aa%e0%a5%8d%e0%a4%b0/", f"{VISHVASA}/vedAH/content/atharva/paippalAdam/prashnopaniShat/rangarAmAnujaH")

  # Kena, Bṛhadāraṇyaka, Subāla, Īśāvāsya
  dump_series(f"{BASE_URL}/%e0%a4%95%e0%a5%87%e0%a4%a8%e0%a5%8b%e0%a4%aa%e0%a4%a8%e0%a4%bf%e0%a4%b7%e0%a4%a4%e0%a5%8d/", f"{VISHVASA}/vedAH_sAma/content/jaiminIyam/AraNyakam/upaniShad-brAhmaNam/04/10_kenopaniShat/rangarAmAnujaH")
  dump_series(f"{BASE_URL}/%e0%a4%ac%e0%a5%83%e0%a4%b9%e0%a4%a6%e0%a4%be%e0%a4%b0%e0%a4%a3%e0%a5%8d%e0%a4%af%e0%a4%95%e0%a5%8b%e0%a4%aa%e0%a4%a8%e0%a4%bf%e0%a4%b7%e0%a4%a4%e0%a5%8d-%e0%a4%85%e0%a4%b7%e0%a5%8d%e0%a4%9f%e0%a4%ae/", f"{VISHVASA}/vedAH_yajuH/content/vAjasaneyam/kANvam/shatapatha-brAhmaNam/17_bRhadAraNyakopaniShat/rangarAmAnujaH")
  dump_series(f"{BASE_URL}/%e0%a4%b8%e0%a5%81%e0%a4%ac%e0%a4%be%e0%a4%b2%e0%a5%8b%e0%a4%aa%e0%a4%a8%e0%a4%bf%e0%a4%b7%e0%a4%a4%e0%a5%8d-%e0%a4%aa%e0%a5%8d%e0%a4%b0%e0%a4%a5%e0%a4%ae%e0%a4%83-%e0%a4%96%e0%a4%a3%e0%a5%8d%e0%a4%a1/", f"{VISHVASA}/vedAH_yajuH/content/vAjasaneyam/subAlopaniShat/sarva-prastutiH")
  dump_text(f"{BASE_URL}/%e0%a4%88%e0%a4%b6%e0%a4%be%e0%a4%b5%e0%a4%be%e0%a4%b8%e0%a5%8d%e0%a4%af%e0%a5%8b%e0%a4%aa%e0%a4%a8%e0%a4%bf%e0%a4%b7%e0%a4%a4%e0%a5%8d-%e0%a4%b6%e0%a5%8d%e0%a4%b0%e0%a5%80%e0%a4%ae%e0%a4%a6%e0%a5%8d/", f"{VISHVASA}/vedAH_yajuH/content/vAjasaneyam/mAdhyandinam/IshAvAsyopaniShat/shrI-vaiShNavAH/sarva-prastutiH/01_OM_IshA_vAsyamida.N.md")
  dump_text(f"{BASE_URL}/isa/", f"{VISHVASA}/vedAH_yajuH/content/vAjasaneyam/mAdhyandinam/IshAvAsyopaniShat/shrI-vaiShNavAH/sarva-prastutiH/01_OM_IshA_vAsyamida.N.md")

  # Aitareya, Kauṣītaki, Taittirīya, Śvetāśvatara
  dump_series(f"{BASE_URL}/%e0%a4%90%e0%a4%a4%e0%a4%b0%e0%a5%87%e0%a4%af%e0%a5%8b%e0%a4%aa%e0%a4%a8%e0%a4%bf%e0%a4%b7%e0%a4%a4%e0%a5%8d/", f"{VISHVASA}/vedAH_Rk/content/shAkalam/aitareya-brAhmaNam/upaniShat/rangarAmAnujaH")
  dump_series(f"{BASE_URL}/%e0%a4%aa%e0%a5%8d%e0%a4%b0%e0%a4%a5%e0%a4%ae%e0%a5%8b%e0%a4%bd%e0%a4%a7%e0%a5%8d%e0%a4%af%e0%a4%be%e0%a4%af%e0%a4%83/", f"{VISHVASA}/vedAH_Rk/content/bAShkalam/kauShItakam/kauShitaki-shAnkhAyana-brAhmaNam/upaniShat/rAmAnujIyam/sarva-prastutiH")
  dump_series(f"{BASE_URL}/%e0%a4%a4%e0%a5%88%e0%a4%a4%e0%a5%8d%e0%a4%a4%e0%a4%bf%e0%a4%b0%e0%a5%80%e0%a4%af%e0%a5%8b%e0%a4%aa%e0%a4%a8%e0%a4%bf%e0%a4%b7%e0%a4%a4%e0%a5%8d-%e0%a4%b6%e0%a4%bf%e0%a4%95%e0%a5%8d%e0%a4%b7%e0%a4%be/", f"{VISHVASA}/vedAH_yajuH/content/taittirIyam/sArasvata-vibhAgaH/AraNyakam/TIkA/05_taittirIyopaniShat/rAmAnujIyA/rangarAmAnujaH")
  dump_series(f"{BASE_URL}/%e0%a4%b6%e0%a5%8d%e0%a4%b5%e0%a5%87%e0%a4%a4%e0%a4%be%e0%a4%b6%e0%a5%8d%e0%a4%b5%e0%a4%a4%e0%a4%b0%e0%a5%8b%e0%a4%aa%e0%a4%a8%e0%a4%bf%e0%a4%b7%e0%a4%a4%e0%a5%8d/", f"{VISHVASA}/vedAH_yajuH/content/taittirIyam/shvetAshvataropaniShat/rangarAmAnujaH")


def shriibhaashya():
  bs_base = f"{VISHVASA}/rAmAnujIyam/content/tattvam/rAmAnujaH/brahma-sUtrANi"
  dump_series(f"{BASE_URL}/%e0%a4%b6%e0%a5%8d%e0%a4%b0%e0%a5%80%e0%a4%ad%e0%a4%be%e0%a4%b7%e0%a5%8d%e0%a4%af%e0%a5%8b%e0%a4%aa%e0%a4%a8%e0%a5%8d%e0%a4%af%e0%a4%be%e0%a4%b8%e0%a4%83-adhyaya-01/", f"{bs_base}/shrI-bhAShyam/mahAchArya-upanyAsaH")
  dump_text(f"{BASE_URL}/%e0%a4%b5%e0%a4%9a%e0%a4%b8%e0%a5%8d%e0%a4%b8%e0%a5%81%e0%a4%a7%e0%a4%be%e0%a4%b5%e0%a4%bf%e0%a4%9a%e0%a4%be%e0%a4%b0%e0%a4%83/", f"{bs_base}/shrI-bhAShyam/vachas-sudhA-vichAraH.md")

  adhyaaya_map = {
    (1, 1): f"{BASE_URL}/sribhasya-01-01-01/",
    (1, 2): f"{BASE_URL}/01-02-12-%e0%a4%b8%e0%a4%b0%e0%a5%8d%e0%a4%b5%e0%a4%a4%e0%a5%8d%e0%a4%b0%e0%a4%aa%e0%a5%8d%e0%a4%b0%e0%a4%b8%e0%a4%bf%e0%a4%a6%e0%a5%8d%e0%a4%a7%e0%a5%8d%e0%a4%af%e0%a4%a7%e0%a4%bf%e0%a4%95%e0%a4%b0/",
    (1, 3): f"{BASE_URL}/%e0%a4%b6%e0%a5%8d%e0%a4%b0%e0%a5%80%e0%a4%ad%e0%a4%be%e0%a4%b7%e0%a5%8d%e0%a4%af%e0%a4%ae%e0%a5%8d-01-03-18-%e0%a4%a6%e0%a5%8d%e0%a4%af%e0%a5%81%e0%a4%ad%e0%a5%8d%e0%a4%b5%e0%a4%be%e0%a4%a6%e0%a5%8d/",
    (1, 4): f"{BASE_URL}/%e0%a4%b6%e0%a5%8d%e0%a4%b0%e0%a5%80%e0%a4%ad%e0%a4%be%e0%a4%b7%e0%a5%8d%e0%a4%af%e0%a4%ae%e0%a5%8d-01-04-28-%e0%a4%86%e0%a4%a8%e0%a5%81%e0%a4%ae%e0%a4%be%e0%a4%a8%e0%a4%bf%e0%a4%95%e0%a4%be%e0%a4%a7/",
    (2, 1): f"{BASE_URL}/%e0%a4%b6%e0%a5%8d%e0%a4%b0%e0%a5%80%e0%a4%ad%e0%a4%be%e0%a4%b7%e0%a5%8d%e0%a4%af%e0%a4%ae%e0%a5%8d-02-01-01-%e0%a4%b8%e0%a5%8d%e0%a4%ae%e0%a5%83%e0%a4%a4%e0%a5%8d%e0%a4%af%e0%a4%a7%e0%a4%bf%e0%a4%95/",
    (2, 2): f"{BASE_URL}/%e0%a4%b6%e0%a5%8d%e0%a4%b0%e0%a5%80%e0%a4%ad%e0%a4%be%e0%a4%b7%e0%a5%8d%e0%a4%af%e0%a4%ae%e0%a5%8d-02-02-01-%e0%a4%b0%e0%a4%9a%e0%a4%a8%e0%a4%be%e0%a4%a8%e0%a5%81%e0%a4%aa%e0%a4%aa%e0%a4%a4%e0%a5%8d/",
    (2, 3): f"{BASE_URL}/%e0%a4%b6%e0%a5%8d%e0%a4%b0%e0%a5%80%e0%a4%ad%e0%a4%be%e0%a4%b7%e0%a5%8d%e0%a4%af%e0%a4%ae%e0%a5%8d-02-03-01-%e0%a4%b5%e0%a4%bf%e0%a4%af%e0%a4%a6%e0%a4%a7%e0%a4%bf%e0%a4%95%e0%a4%b0%e0%a4%a3%e0%a4%ae/",
    (2, 4): f"{BASE_URL}/%e0%a4%b6%e0%a5%8d%e0%a4%b0%e0%a5%80%e0%a4%ad%e0%a4%be%e0%a4%b7%e0%a5%8d%e0%a4%af%e0%a4%ae%e0%a5%8d-02-04-01-%e0%a4%aa%e0%a5%8d%e0%a4%b0%e0%a4%be%e0%a4%a3%e0%a5%8b%e0%a4%a4%e0%a5%8d%e0%a4%aa%e0%a4%a4/",
    (3, 1): f"{BASE_URL}/%e0%a4%b6%e0%a5%8d%e0%a4%b0%e0%a5%80%e0%a4%ad%e0%a4%be%e0%a4%b7%e0%a5%8d%e0%a4%af%e0%a4%ae%e0%a5%8d-03-01-01-%e0%a4%a4%e0%a4%a6%e0%a4%a8%e0%a5%8d%e0%a4%a4%e0%a4%b0%e0%a4%aa%e0%a5%8d%e0%a4%b0%e0%a4%a4/",
    (3, 2): f"{BASE_URL}/%e0%a4%b6%e0%a5%8d%e0%a4%b0%e0%a5%80%e0%a4%ad%e0%a4%be%e0%a4%b7%e0%a5%8d%e0%a4%af%e0%a4%ae%e0%a5%8d-03-02-01-%e0%a4%b8%e0%a4%a8%e0%a5%8d%e0%a4%a7%e0%a5%8d%e0%a4%af%e0%a4%be%e0%a4%a7%e0%a4%bf%e0%a4%95/",
    (3, 3): f"{BASE_URL}/%e0%a4%b6%e0%a5%8d%e0%a4%b0%e0%a5%80%e0%a4%ad%e0%a4%be%e0%a4%b7%e0%a5%8d%e0%a4%af%e0%a4%ae%e0%a5%8d-03-03-01-%e0%a4%b8%e0%a4%b0%e0%a5%8d%e0%a4%b5%e0%a4%b5%e0%a5%87%e0%a4%a6%e0%a4%be%e0%a4%a8%e0%a5%8d/",
    (3, 4): f"{BASE_URL}/%e0%a4%b6%e0%a5%8d%e0%a4%b0%e0%a5%80%e0%a4%ad%e0%a4%be%e0%a4%b7%e0%a5%8d%e0%a4%af%e0%a4%ae%e0%a5%8d-03-04-01-%e0%a4%aa%e0%a5%81%e0%a4%b0%e0%a5%81%e0%a4%b7%e0%a4%be%e0%a4%b0%e0%a5%8d%e0%a4%a5%e0%a4%be/",
    (4, 1): f"{BASE_URL}/%e0%a4%b6%e0%a5%8d%e0%a4%b0%e0%a5%80%e0%a4%ad%e0%a4%be%e0%a4%b7%e0%a5%8d%e0%a4%af%e0%a4%ae%e0%a5%8d-04-01-11-%e0%a4%86%e0%a4%b5%e0%a5%83%e0%a4%a4%e0%a5%8d%e0%a4%a4%e0%a5%8d%e0%a4%af%e0%a4%a7%e0%a4%bf/",
    (4, 2): f"{BASE_URL}/%e0%a4%b6%e0%a5%8d%e0%a4%b0%e0%a5%80%e0%a4%ad%e0%a4%be%e0%a4%b7%e0%a5%8d%e0%a4%af%e0%a4%ae%e0%a5%8d-04-02-01-%e0%a4%b5%e0%a4%be%e0%a4%97%e0%a4%a7%e0%a4%bf%e0%a4%95%e0%a4%b0%e0%a4%a3%e0%a4%ae%e0%a5%8d/",
    (4, 3): f"{BASE_URL}/%e0%a4%b6%e0%a5%8d%e0%a4%b0%e0%a5%80%e0%a4%ad%e0%a4%be%e0%a4%b7%e0%a5%8d%e0%a4%af%e0%a4%ae%e0%a5%8d-04-03-01-%e0%a4%85%e0%a4%b0%e0%a5%8d%e0%a4%9a%e0%a4%bf%e0%a4%b0%e0%a4%be%e0%a4%a6%e0%a5%8d%e0%a4%af/",
    (4, 4): f"{BASE_URL}/%e0%a4%b6%e0%a5%8d%e0%a4%b0%e0%a5%80%e0%a4%ad%e0%a4%be%e0%a4%b7%e0%a5%8d%e0%a4%af%e0%a4%ae%e0%a5%8d-04-04-01-%e0%a4%b8%e0%a4%ae%e0%a5%8d%e0%a4%aa%e0%a4%a6%e0%a5%8d%e0%a4%af%e0%a4%be%e0%a4%b5%e0%a4%bf/",
  }
  for adhyaaya in range(1, 5):
    for paada in range(1, 5):
      dump_series(
        adhyaaya_map[(adhyaaya, paada)],
        f"{bs_base}/shrI-bhAShyam/mUlam/ma/{adhyaaya}/{paada}/",
      )

  # Other Brahma Sutra works on Meghamala (all now in rAmAnujIyam)
  # - Adhikaraṇasārāvalī -> {bs_base}/shrI-bhAShyam/venkaTa-nAthaH/adhikaraNa-sArAvalI/sarva-prastutiH/
  # - Nayamayūkhamālikā -> {bs_base}/shrI-bhAShyam/appayya-naya-mayUkha-mAlikA/
  # - Nayasaṅgatimālikā -> {VISHVASA}/rAmAnujIyam/content/tattvam/pramANa-sankalanam/purvacarya_nayasangatimalika/sarva-prastutiH/
  # - Nyāyakalāpasaṅgraha -> {bs_base}/shrI-bhAShyam/laxmI-pura-shrInivAsaH/nyAyakalApasangrahaH/
  # - Śārīrakaśāstrārthadīpikā -> {bs_base}/shrI-bhAShyam/rangarAmAnujaH/shArIrika-shAstrArtha-dIpikA/
  # - Tattvasāra -> {bs_base}/shrI-bhAShyam/vAtsya-varadaH/tattva-sAraH/
  # - Vedāntadīpa -> {bs_base}/vedAnta-dIpaH/sarva-prastutiH/
  # - Vedāntasāra -> {bs_base}/vedAnta-sAraH/sarva-prastutiH/
  # - Viṣayavākyadīpikā -> {bs_base}/shrI-bhAShyam/rangarAmAnujaH/viShaya-vAkya-dIpikA/


def misc():
  tattvam = f"{VISHVASA}/rAmAnujIyam/content/tattvam"
  # Āgamaprāmāṇyam
  dump_series(f"{BASE_URL}/%e0%a4%86%e0%a4%97%e0%a4%ae%e0%a4%aa%e0%a5%8d%e0%a4%b0%e0%a4%be%e0%a4%ae%e0%a4%be%e0%a4%a3%e0%a5%8d%e0%a4%af%e0%a4%ae%e0%a5%8d-part-1/", f"{tattvam}/yAmunaH/Agama-prAmANyam/sarva-prastutiH")
  # Jitantē stotram & Vyākhyāna (Periyavāccāṉ Piḷḷai)
  dump_text(f"{BASE_URL}/%e0%a4%9c%e0%a4%bf%e0%a4%a4%e0%a4%a4%e0%a4%a8%e0%a5%8d%e0%a4%a4%e0%a4%be-%e0%a4%b8%e0%a5%8d%e0%a4%a4%e0%a5%8b%e0%a4%a4%e0%a5%8d%e0%a4%b0%e0%a4%be%e0%a4%a3%e0%a4%bf-%e0%a4%b7%e0%a4%9f%e0%a5%8d/", f"{VISHVASA}/AgamaH_vaiShNavaH/content/pAncharAtrAgamaH/jitan-te-stotram/_index.md")
  dump_series(f"{BASE_URL}/%e0%ae%9c%e0%ae%bf%e0%ae%a4%e0%ae%a8%e0%af%8d%e0%ae%a4%e0%af%87-%e0%ae%b8%e0%af%8d%e0%ae%a4%e0%af%8b%e0%ae%a4%e0%af%8d%e0%ae%b0-%e0%ae%b5%e0%af%8d%e0%ae%af%e0%ae%be%e0%ae%95%e0%af%8d%e0%ae%af%e0%ae%be/", f"{VISHVASA}/AgamaH_vaiShNavaH/content/pAncharAtrAgamaH/jitan-te-stotram/periyav-AchAn-piLLai", source_script=sanscript.TAMIL)

  # Tattva & Vāda works in rAmAnujIyam
  dump_series(f"{BASE_URL}/%e0%a4%b8%e0%a4%bf%e0%a4%a6%e0%a5%8d%e0%a4%a7%e0%a4%be%e0%a4%a8%e0%a5%8d%e0%a4%a4%e0%a4%b8%e0%a4%bf%e0%a4%a6%e0%a5%8d%e0%a4%a7%e0%a4%be%e0%a4%9e%e0%a5%8d%e0%a4%9c%e0%a4%a8%e0%a4%ae%e0%a5%8d-3/", f"{tattvam}/lokAchArya-shAkhA/anantAryaH/siddhAnta-siddhAnjanam")
  dump_text(f"{BASE_URL}/%e0%a4%b8%e0%a4%bf%e0%a4%a6%e0%a5%8d%e0%a4%a7%e0%a4%a7%e0%a4%b0%e0%a5%8d%e0%a4%ae%e0%a4%b5%e0%a4%bf%e0%a4%9c%e0%a4%af%e0%a4%ae%e0%a4%99%e0%a5%8d%e0%a4%97%e0%a4%b2%e0%a4%a6%e0%a5%80%e0%a4%aa%e0%a4%bf/", f"{tattvam}/misc/vAdhUla-shrInivAsa-siddha-dharma-vijaya-mangala-dIpikA.md")
  dump_text(f"{BASE_URL}/%e0%a4%ae%e0%a5%81%e0%a4%95%e0%a5%8d%e0%a4%a4%e0%a4%bf%e0%a4%aa%e0%a4%a6%e0%a4%b6%e0%a4%95%e0%a5%8d%e0%a4%a4%e0%a4%bf%e0%a4%b5%e0%a4%be%e0%a4%a6%e0%a4%83/", f"{tattvam}/misc/mukti-pada-shakti-vAdaH.md")
  dump_text(f"{BASE_URL}/%e0%ae%a4%e0%ae%b6%e0%ae%ae%e0%ae%a4-%e0%ae%a4%e0%ae%b0%e0%af%8d%e0%ae%b6%e0%ae%bf%e0%ae%a8%e0%af%80/", f"{tattvam}/misc/dasha-mata-darshinI.md", source_script=sanscript.TAMIL)
  dump_text(f"{BASE_URL}/%e0%ae%aa%e0%af%82%e0%ae%95%e0%af%8b%e0%ae%b3%e0%ae%95%e0%ae%95%e0%af%8b%e0%ae%b3-%e0%ae%b5%e0%ae%bf%e0%ae%b7%e0%ae%af%e0%ae%ae%e0%af%8d/", f"{VISHVASA}/jyotiSham/content/astrophysics/history/paurANika-darshanam/bhUgola-khagola-nirNayam.md", source_script=sanscript.TAMIL)
  dump_text(f"{BASE_URL}/vedanta-kaarikaavazhi/", f"{tattvam}/venkaTa-nAtha-shAkhA/bukka-paTTana-venkaTaH/vedAnta-kArikAvalI/mUlam.md")
  dump_text(f"{BASE_URL}/%e0%a4%85%e0%a4%a7%e0%a5%8d%e0%a4%af%e0%a4%be%e0%a4%a4%e0%a5%8d%e0%a4%ae%e0%a4%9a%e0%a4%bf%e0%a4%a8%e0%a5%8d%e0%a4%a4%e0%a4%be/", f"{tattvam}/shAnkhAntarANi/vAdikesari-saumya-sundara-jAmAtR-muniH_devarAjaH/adhyAtma-chintA/sarva-prastutiH.md")
  dump_text(f"{BASE_URL}/%e0%a4%b6%e0%a4%b0%e0%a4%a3%e0%a4%b6%e0%a4%ac%e0%a5%8d%e0%a4%a6%e0%a4%be%e0%a4%b0%e0%a5%8d%e0%a4%a5%e0%a4%b5%e0%a4%bf%e0%a4%9a%e0%a4%be%e0%a4%b0%e0%a4%83/", f"{tattvam}/misc/sharaNa-shabdArtha-vichAraH.md")
  dump_text(f"{BASE_URL}/%e0%a4%aa%e0%a5%8d%e0%a4%b0%e0%a4%aa%e0%a4%a4%e0%a5%8d%e0%a4%a4%e0%a5%8d%e0%a4%af%e0%a4%a8%e0%a5%81%e0%a4%aa%e0%a4%be%e0%a4%af%e0%a4%a4%e0%a5%8d%e0%a4%b5-%e0%a4%b5%e0%a4%bf%e0%a4%9a%e0%a4%be%e0%a4%b0/", f"{tattvam}/misc/prapatty-anupAyatva-vichAraH.md")
  dump_text(f"{BASE_URL}/%e0%a4%ac%e0%a5%8d%e0%a4%b0%e0%a4%b9%e0%a5%8d%e0%a4%ae%e0%a4%aa%e0%a4%a6%e0%a4%b6%e0%a4%95%e0%a5%8d%e0%a4%a4%e0%a4%bf%e0%a4%b5%e0%a4%be%e0%a4%a6%e0%a4%83/", f"{tattvam}/misc/brahma-pada-shakti-vAdaH.md")
  dump_text(f"{BASE_URL}/%e0%a4%b8%e0%a4%bf%e0%a4%a6%e0%a5%8d%e0%a4%a7%e0%a4%be%e0%a4%a8%e0%a5%8d%e0%a4%a4%e0%a4%a4%e0%a5%82%e0%a4%b2%e0%a4%bf%e0%a4%95%e0%a4%be/", f"{tattvam}/misc/siddhAnta-tUlikA.md")
  dump_text(f"{BASE_URL}/%e0%a4%95%e0%a5%88%e0%a4%b5%e0%a4%b2%e0%a5%8d%e0%a4%af%e0%a4%b6%e0%a4%a4%e0%a4%a6%e0%a5%82%e0%a4%b7%e0%a4%a3%e0%a5%80/", f"{tattvam}/misc/bhUta-purI-shrInivAsaH/kaivalya-shata-dUShaNI/1.md")
  dump_text(f"{BASE_URL}/%e0%a4%b8%e0%a4%be%e0%a4%b0%e0%a4%a8%e0%a4%bf%e0%a4%b7%e0%a5%8d%e0%a4%95%e0%a4%b0%e0%a5%8d%e0%a4%b7%e0%a4%9f%e0%a4%bf%e0%a4%aa%e0%a5%8d%e0%a4%aa%e0%a4%a3%e0%a5%80/", f"{tattvam}/misc/bhUta-purI-shrInivAsaH/sAra-niShkarSha-TippanI.md")
  dump_text(f"{BASE_URL}/%e0%a4%a8%e0%a4%be%e0%a4%af%e0%a4%ae%e0%a4%be%e0%a4%a4%e0%a5%8d%e0%a4%ae%e0%a4%be-%e0%a4%ad%e0%a4%be%e0%a4%b7%e0%a5%8d%e0%a4%af%e0%a4%ae%e0%a5%8d/", f"{tattvam}/misc/nAyam-AtmA-bhAShyam.md")
  dump_text(f"{BASE_URL}/astasloki/", f"{tattvam}/parAshara-bhaTTaH/aShTa-shlokI/sarva-prastutiH.md")
  dump_text(f"{BASE_URL}/%e0%a4%86%e0%a4%a8%e0%a4%a8%e0%a5%8d%e0%a4%a6%e0%a4%a4%e0%a4%be%e0%a4%b0%e0%a4%a4%e0%a4%ae%e0%a5%8d%e0%a4%af%e0%a4%96%e0%a4%a3%e0%a5%8d%e0%a4%a1%e0%a4%a8%e0%a4%ae%e0%a5%8d/", f"{tattvam}/misc/Ananda-tAratamya-khaNDanam.md")
  dump_text(f"{BASE_URL}/astaksara-sarvaadhikara-samartanam/", f"{tattvam}/misc/aShTAxarI_adhyayanam/08a_sarvAdhikAra-samarthanam.md")
  dump_text(f"{BASE_URL}/%e0%a4%b8%e0%a4%a6%e0%a4%a6%e0%a4%b0%e0%a5%8d%e0%a4%b6%e0%a4%a8-%e0%a4%b8%e0%a5%81%e0%a4%a6%e0%a4%b0%e0%a5%8d%e0%a4%b6%e0%a4%a8-%e0%a4%9a%e0%a4%82%e0%a4%aa%e0%a5%82%e0%a4%83/", f"{tattvam}/misc/saddarshana-sudarshana-champUH.md")
  dump_text(f"{BASE_URL}/%e0%a4%b8%e0%a4%b0%e0%a5%8d%e0%a4%b5%e0%a4%b8%e0%a4%bf%e0%a4%a6%e0%a5%8d%e0%a4%a7%e0%a4%be%e0%a4%a8%e0%a5%8d%e0%a4%a4-%e0%a4%b8%e0%a4%99%e0%a5%8d%e0%a4%97%e0%a5%8d%e0%a4%b0%e0%a4%b9/", f"{VISHVASA}/AgamaH_brAhmaH/content/shAnkara-darshanam/tattvam/shankaraH/prakaraNa-granthaH/sarva-siddhAnta-sangrahaH.md")
  dump_series(f"{BASE_URL}/%e0%a4%b5%e0%a5%87%e0%a4%a6%e0%a4%be%e0%a4%b0%e0%a5%8d%e0%a4%a5%e0%a4%b8%e0%a4%99%e0%a5%8d%e0%a4%97%e0%a5%8d%e0%a4%b0%e0%a4%b9-part-i/", f"{tattvam}/rAmAnujaH/vedArtha-sangrahaH/mUlam/")


def kaavyam():
  pv_k = f"{VISHVASA}/purANam_vaiShNavam/content/kAvyam"
  rm_k = f"{VISHVASA}/rAmAnujIyam/content/kAvyam"

  # Parāśara Bhaṭṭa, Kūreśa, Yāmuna
  dump_series(f"{BASE_URL}/%e0%a4%b6%e0%a5%8d%e0%a4%b0%e0%a5%80%e0%a4%97%e0%a5%81%e0%a4%a3%e0%a4%b0%e0%a4%a4%e0%a5%8d%e0%a4%a8%e0%a4%95%e0%a5%8b%e0%a4%b6%e0%a4%83-%e0%a4%b5%e0%a5%8d%e0%a4%af%e0%a4%be%e0%a4%96%e0%a5%8d-2/", f"{VISHVASA}/rAmAnujIyam/content/tattvam/parAshara-bhaTTaH/guNa-ratna-koshaH")
  dump_series(f"{BASE_URL}/%e0%a4%b5%e0%a4%b0%e0%a4%a6%e0%a4%b0%e0%a4%be%e0%a4%9c%e0%a4%b8%e0%a5%8d%e0%a4%a4%e0%a4%b5%e0%a4%b5%e0%a5%8d%e0%a4%af%e0%a4%be%e0%a4%96%e0%a5%8d%e0%a4%af%e0%a4%be%e0%a4%a8%e0%a4%ae%e0%a5%8d/", f"{pv_k}/padyam/shrIvaiShNava-kRtam/kUresha-shrIvatsAnka-mishraH/TIkA")
  dump_text(f"{BASE_URL}/%e0%a4%b5%e0%a5%87%e0%a4%a6%e0%a4%be%e0%a4%a8%e0%a5%8d%e0%a4%a4%e0%a4%be%e0%a4%9a%e0%a4%be%e0%a4%b0%e0%a5%8d%e0%a4%af%e0%a4%b8%e0%a5%8d%e0%a4%af-%e0%a4%b8%e0%a5%8d%e0%a4%a4%e0%a5%8b%e0%a4%a4%e0%a5%8d/", f"{VISHVASA}/rAmAnujIyam/content/kriyA/yAmunaH/stotra-ratnam/sarva-prastutiH")
  dump_text(f"{BASE_URL}/%e0%a4%b6%e0%a5%8d%e0%a4%b0%e0%a5%80%e0%a4%b2%e0%a5%8b%e0%a4%95%e0%a4%be%e0%a4%9a%e0%a4%be%e0%a4%b0%e0%a5%8d%e0%a4%af-%e0%a4%aa%e0%a4%9e%e0%a5%8d%e0%a4%9a%e0%a4%be%e0%a4%b6%e0%a4%a4%e0%a5%8d/", f"{rm_k}/padyam/dAxiNAchAryAH/lokAchArya-panchAshat.md")

  # Missing Stotras & Gadyas
  dump_text(f"{BASE_URL}/%e0%a4%b6%e0%a5%8d%e0%a4%b0%e0%a5%80%e0%a4%b5%e0%a5%88%e0%a4%95%e0%a5%81%e0%a4%a3%e0%a5%8d%e0%a4%a0%e0%a4%97%e0%a4%a6%e0%a5%8d%e0%a4%af%e0%a4%ae%e0%a5%8d-%e0%ae%aa%e0%af%86%e0%ae%b0%e0%ae%bf%e0%ae%af/", f"{pv_k}/gadyam/shrI-vaiShNava-kRtam/rAmAnujaH/vaikuNTha-gadyam/periyav-AchAn-piLLai.md", source_script=sanscript.TAMIL)
  dump_text(f"{BASE_URL}/%e0%a4%b6%e0%a5%8d%e0%a4%b0%e0%a5%80%e0%a4%b0%e0%a4%99%e0%a5%8d%e0%a4%97%e0%a4%97%e0%a4%a6%e0%a5%8d%e0%a4%af%e0%a4%ae%e0%a5%8d-%e0%ae%aa%e0%af%86%e0%ae%b0%e0%ae%bf%e0%ae%af%e0%ae%b5%e0%ae%be%e0%ae%9a/", f"{pv_k}/gadyam/shrI-vaiShNava-kRtam/rAmAnujaH/shrI-ranga-gadyam/periyav-AchAn-piLLai.md", source_script=sanscript.TAMIL)
  dump_text(f"{BASE_URL}/%e0%a4%b6%e0%a5%8d%e0%a4%b0%e0%a5%80%e0%a4%a8%e0%a5%8d%e0%a4%af%e0%a4%be%e0%a4%b8%e0%a4%a4%e0%a4%bf%e0%a4%b2%e0%a4%95%e0%a4%ae%e0%a5%8d/", f"{VISHVASA}/rAmAnujIyam/content/kriyA/venkaTa-nAtha-shAkhA/venkaTanAthaH/nyAsaH/nyAsa-tilakam/sarva-prastutiH.md")
  dump_text(f"{BASE_URL}/%e0%ae%9a%e0%ae%9f%e0%ae%95%e0%af%8b%e0%ae%aa%e0%ae%b0%e0%af%8d-%e0%ae%85%e0%ae%a8%e0%af%8d%e0%ae%a4%e0%ae%be%e0%ae%a4%e0%ae%bf/", f"{rm_k}/drAviDam/shaThakopar-antAdi.md", source_script=sanscript.TAMIL)
  dump_text(f"{BASE_URL}/tirumanjana-kattiyam/", f"{rm_k}/drAviDam/snapana-bandhAH_kaTTiyam/rAmAnuja-vaDivaLHaku-kaTTiyam.md", source_script=sanscript.TAMIL)


def puraaNam():
  sp = f"{VISHVASA}/purANam_vaiShNavam/content/sthala-purANam"
  dump_series(f"{BASE_URL}/%e0%a4%b6%e0%a5%8d%e0%a4%b0%e0%a5%80%e0%a4%b0%e0%a4%99%e0%a5%8d%e0%a4%97%e0%a4%ae%e0%a4%be%e0%a4%b9%e0%a4%be%e0%a4%a4%e0%a5%8d%e0%a4%ae%e0%a5%8d%e0%a4%af%e0%a4%ae%e0%a5%8d-part-01/", f"{sp}/shrIranga-mAhAtmyam", start_index=4)
  dump_series(f"{BASE_URL}/%e0%a4%af%e0%a4%be%e0%a4%a6%e0%a4%b5%e0%a4%be%e0%a4%a6%e0%a5%8d%e0%a4%b0%e0%a4%bf%e0%a4%a6%e0%a4%b0%e0%a5%8d%e0%a4%b6%e0%a4%a8%e0%a4%ae%e0%a5%8d-part-1/", f"{sp}/yAdavAdri-darshanam")
  dump_series(f"{BASE_URL}/%e0%a4%a8%e0%a4%b5%e0%a4%a4%e0%a4%bf%e0%a4%b0%e0%a5%81%e0%a4%aa%e0%a5%8d%e0%a4%aa%e0%a4%a4%e0%a4%bf-%e0%a4%ae%e0%a4%be%e0%a4%b9%e0%a4%be%e0%a4%a4%e0%a5%8d%e0%a4%ae%e0%a4%bf%e0%a4%af%e0%a4%ae%e0%a5%8d/", f"{sp}/kurukkUr-nava-tirupadi-nidhi-vana-xetra-mAhAtmyam", start_index=2)
  dump_series(f"{BASE_URL}/%e0%a4%b6%e0%a5%8d%e0%a4%b0%e0%a5%80%e0%a4%ae%e0%a4%a6%e0%a5%8d-%e0%a4%ad%e0%a5%82%e0%a4%a4%e0%a4%aa%e0%a5%81%e0%a4%b0%e0%a5%80%e0%a4%ae%e0%a4%be%e0%a4%b9%e0%a4%be%e0%a4%a4%e0%a5%8d%e0%a4%ae%e0%a5%8d/", f"{sp}/bhUta-purI-mAhAtmyam", start_index=2)
  dump_series(f"{BASE_URL}/%e0%a4%b6%e0%a5%8d%e0%a4%b0%e0%a5%80%e0%a4%ac%e0%a5%83%e0%a4%a8%e0%a5%8d%e0%a4%a6%e0%a4%be%e0%a4%b0%e0%a4%a3%e0%a5%8d%e0%a4%af%e0%a4%95%e0%a5%8d%e0%a4%b7%e0%a5%87%e0%a4%a4%e0%a5%8d%e0%a4%b0%e0%a4%ae/", f"{sp}/bRndAraNya-xetra-mAhAtmyam", start_index=2)
  dump_series(f"{BASE_URL}/%e0%a4%b6%e0%a5%8d%e0%a4%b0%e0%a5%80%e0%a4%ae%e0%a4%a6%e0%a4%b9%e0%a5%8b%e0%a4%ac%e0%a4%bf%e0%a4%b2%e0%a4%ae%e0%a4%be%e0%a4%b9%e0%a4%be%e0%a4%a4%e0%a5%8d%e0%a4%ae%e0%a5%8d%e0%a4%af%e0%a4%82-part-1/", f"{sp}/ahobila-mAhAtmyam", start_index=3)
  dump_text(f"{BASE_URL}/%e0%a4%b6%e0%a5%8d%e0%a4%b0%e0%a5%80%e0%a4%98%e0%a4%9f%e0%a4%bf%e0%a4%95%e0%a4%be%e0%a4%9a%e0%a4%b2%e0%a4%ae%e0%a4%be%e0%a4%b9%e0%a4%be%e0%a4%a4%e0%a5%8d%e0%a4%ae%e0%a5%8d%e0%a4%af%e0%a4%ae%e0%a5%8d/", f"{sp}/ghaTikAchala-mAhAtmyam.md")

  vp_tika = f"{VISHVASA}/purANam_vaiShNavam/content/viShNu-purANam/TIkAH/visnucitta"
  dump_series(f"{BASE_URL}/%e0%a4%b6%e0%a5%8d%e0%a4%b0%e0%a5%80%e0%a4%b5%e0%a4%bf%e0%a4%b7%e0%a5%8d%e0%a4%a3%e0%a5%81%e0%a4%aa%e0%a5%81%e0%a4%b0%e0%a4%be%e0%a4%a3%e0%a4%ae%e0%a5%8d-amsa-01-ady-01/", f"{vp_tika}/01.md")
  dump_series(f"{BASE_URL}/amsa-02-ady-01/", f"{vp_tika}/02.md")
  dump_series(f"{BASE_URL}/%e0%a4%b6%e0%a5%8d%e0%a4%b0%e0%a5%80%e0%a4%b5%e0%a4%bf%e0%a4%b7%e0%a5%8d%e0%a4%a3%e0%a5%81%e0%a4%aa%e0%a5%81%e0%a4%b0%e0%a4%be%e0%a4%a3%e0%a4%ae%e0%a5%8d-amsa-03-ady-01-2/", f"{vp_tika}/03.md")
  dump_series(f"{BASE_URL}/amsa-04-ady-01-10/", f"{vp_tika}/04.md")
  dump_series(f"{BASE_URL}/%e0%a4%b6%e0%a5%8d%e0%a4%b0%e0%a5%80%e0%a4%b5%e0%a4%bf%e0%a4%b7%e0%a5%8d%e0%a4%a3%e0%a5%81%e0%a4%aa%e0%a5%81%e0%a4%b0%e0%a4%be%e0%a4%a3%e0%a4%ae%e0%a5%8d-amsa-05-ady-01-10/", f"{VISHVASA}/purANam_vaiShNavam/content/viShNu-purANam/sarva-prastutiH/05")
  dump_series(f"{BASE_URL}/%e0%a4%b6%e0%a5%8d%e0%a4%b0%e0%a5%80%e0%a4%b5%e0%a4%bf%e0%a4%b7%e0%a5%8d%e0%a4%a3%e0%a5%81%e0%a4%aa%e0%a5%81%e0%a4%b0%e0%a4%be%e0%a4%a3%e0%a4%ae%e0%a5%8d-amsa-06-ady-01-05/", f"{VISHVASA}/purANam_vaiShNavam/content/viShNu-purANam/sarva-prastutiH/06")


def raamaayaNam():
  gb_base = f"{VISHVASA}/rAmAyaNam/content/vAlmIkIyam/drAviDa-pAThaH/TIkA/govindarAja-bhUShaNam"
  dump_series(f"{BASE_URL}/srimad-ramayanam-baala-kaanda-sarga-01/", f"{gb_base}/1_bAlakANDam", start_index=1)
  dump_series(f"{BASE_URL}/01-sarga-%e0%a4%85%e0%a4%af%e0%a5%8b%e0%a4%a7%e0%a5%8d%e0%a4%af%e0%a4%be%e0%a4%95%e0%a4%be%e0%a4%a3%e0%a5%8d%e0%a4%a1%e0%a4%ae%e0%a5%8d/", f"{gb_base}/2_ayodhyAkANDam", start_index=1)
  dump_series(f"{BASE_URL}/01-sarga-%e0%a4%85%e0%a4%af%e0%a5%8b%e0%a4%a7%e0%a5%8d%e0%a4%af%e0%a4%be%e0%a4%95%e0%a4%be%e0%a4%a3%e0%a5%8d%e0%a4%a1%e0%a4%ae%e0%a5%8d-2/", f"{gb_base}/3_araNyakANDam", start_index=1)
  dump_series(f"{BASE_URL}/01-sarga-%e0%a4%95%e0%a4%bf%e0%a4%b7%e0%a5%8d%e0%a4%95%e0%a4%bf%e0%a4%a8%e0%a5%8d%e0%a4%a7%e0%a4%be%e0%a4%95%e0%a4%be%e0%a4%a3%e0%a5%8d%e0%a4%a1%e0%a4%83/", f"{gb_base}/4_kiShkindhAkANDam", start_index=1)
  dump_series(f"{BASE_URL}/01-sarga-%e0%a4%b8%e0%a5%81%e0%a4%a8%e0%a5%8d%e0%a4%a6%e0%a4%b0%e0%a4%95%e0%a4%be%e0%a4%a3%e0%a5%8d%e0%a4%a1%e0%a4%83/", f"{gb_base}/5_sundarakANDam", start_index=1)
  dump_series(f"{BASE_URL}/01-sarga-%e0%a4%af%e0%a5%81%e0%a4%a6%e0%a5%8d%e0%a4%a7%e0%a4%95%e0%a4%be%e0%a4%a3%e0%a5%8d%e0%a4%a1%e0%a4%83/", f"{gb_base}/6_yuddhakANDam", start_index=1)
  dump_series(f"{BASE_URL}/01-sarga-%e0%a4%89%e0%a4%a4%e0%a5%8d%e0%a4%a4%e0%a4%b0%e0%a4%95%e0%a4%be%e0%a4%a3%e0%a5%8d%e0%a4%a1%e0%a4%83/", f"{gb_base}/7_uttarakANDam", start_index=1)
  dump_text(f"{BASE_URL}/paasurappadi-ramayanam-moolam/", f"{VISHVASA}/rAmAnujIyam/content/kAvyam/drAviDam/pAsurap-paDi-rAmAyaNam.md", source_script=sanscript.TAMIL)


def rahasya():
  tattvam = f"{VISHVASA}/rAmAnujIyam/content/tattvam"
  kriya = f"{VISHVASA}/rAmAnujIyam/content/kriyA"

  # Veṅkaṭanātha / Vātsya Varada / Saumya Jāmātṛ
  dump_series(f"{BASE_URL}/%e0%a4%b6%e0%a5%8d%e0%a4%b0%e0%a5%80%e0%a4%ae%e0%a4%a6%e0%a5%8d%e0%a4%b0%e0%a4%b9%e0%a4%b8%e0%a5%8d%e0%a4%af%e0%a4%a4%e0%a5%8d%e0%a4%b0%e0%a4%af%e0%a4%b8%e0%a4%be%e0%a4%b0%e0%a5%87-%e0%a4%aa-5/", f"{tattvam}/venkaTa-nAtha-shAkhA/venkaTanAthaH/rahasya-traya-sAraH/mUlam/me/", source_script=sanscript.TAMIL, overwrite=False)
  dump_text(f"{BASE_URL}/%e0%ae%aa%e0%af%8d%e0%ae%b0%e0%ae%a4%e0%ae%be%e0%ae%a8-%e0%ae%9a%e0%ae%a4%e0%ae%95%e0%ae%ae%e0%af%8d/", f"{tattvam}/venkaTa-nAtha-shAkhA/venkaTanAthaH/chillarai-rahasyangaL/mUlam/pradAnashadagam.md", source_script=sanscript.TAMIL)
  dump_text(f"{BASE_URL}/%e0%a4%aa%e0%a4%b0%e0%a4%a4%e0%a4%a4%e0%a5%8d%e0%a4%a4%e0%a5%8d%e0%a4%b5%e0%a4%a8%e0%a4%bf%e0%a4%b0%e0%a5%8d%e0%a4%a3%e0%a4%af%e0%a4%83/", f"{tattvam}/venkaTa-nAtha-shAkhA/vAtysa-varadaH/paratattva-nirNayaH.md")
  dump_text(f"{BASE_URL}/%e0%a4%aa%e0%a5%8d%e0%a4%b0%e0%a4%ae%e0%a5%87%e0%a4%af%e0%a4%ae%e0%a4%be%e0%a4%b2%e0%a4%be/", f"{tattvam}/venkaTa-nAtha-shAkhA/vAtysa-varadaH/prameya-mAlA.md")
  dump_text(f"{BASE_URL}/%e0%a4%aa%e0%a5%8d%e0%a4%b0%e0%a4%aa%e0%a4%a8%e0%a5%8d%e0%a4%a8%e0%a4%aa%e0%a4%be%e0%a4%b0%e0%a4%bf%e0%a4%9c%e0%a4%be%e0%a4%a4%e0%a4%83/", f"{kriya}/venkaTa-nAtha-shAkhA/vAtsya-varadaH/prapanna-pArijAtaH/sarva-prastutiH/")
  dump_series(f"{BASE_URL}/%e0%a4%a4%e0%a4%a4%e0%a5%8d%e0%a4%a4%e0%a5%8d%e0%a4%b5%e0%a4%a6%e0%a5%80%e0%a4%aa%e0%a4%83-%e0%a4%aa%e0%a5%8d%e0%a4%b0%e0%a4%a3%e0%a4%b5%e0%a4%be%e0%a4%b0%e0%a5%8d%e0%a4%a5%e0%a4%b5%e0%a4%bf%e0%a4%9a/", f"{tattvam}/shAnkhAntarANi/vAdikesari-saumya-sundara-jAmAtR-muniH_devarAjaH/tattva-dIpaH/", source_script=sanscript.TAMIL)
  dump_text(f"{BASE_URL}/tattvadeepa-sangraha-kaarika/", f"{tattvam}/shAnkhAntarANi/vAdikesari-saumya-sundara-jAmAtR-muniH_devarAjaH/tattva-dIpa-sangrahaH.md")

  # Periyavāccāṉ Piḷḷai
  pvp = f"{tattvam}/lokAchArya-shAkhA/periyav-AchAn-piLLai"
  dump_series(f"{BASE_URL}/%e0%ae%85%e0%ae%b5%e0%ae%a4%e0%ae%be%e0%ae%b0%e0%ae%bf%e0%ae%95%e0%af%88-%e0%ae%b8%e0%ae%ae%e0%af%8d%e0%ae%aa%e0%af%82%e0%ae%b0%e0%af%8d%e0%ae%a3%e0%ae%ae%e0%af%8d/", f"{pvp}/paranda-rahasyam/", start_index=1, source_script=sanscript.TAMIL)
  dump_text(f"{BASE_URL}/%e0%ae%95%e0%ae%b2%e0%ae%bf%e0%ae%af%e0%ae%a9%e0%ae%b0%e0%af%81%e0%ae%b3%e0%ae%aa%e0%af%8d%e0%ae%aa%e0%ae%be%e0%ae%9f%e0%af%81/", f"{pvp}/kaliyan-aruLpADu.md", source_script=sanscript.TAMIL)
  dump_text(f"{BASE_URL}/%e0%ae%b0%e0%ae%b9%e0%ae%b8%e0%af%8d%e0%ae%af%e0%ae%a4%e0%af%8d%e0%ae%b0%e0%ae%af-%e0%ae%b5%e0%ae%bf%e0%ae%b5%e0%ae%b0%e0%ae%a3%e0%ae%ae%e0%af%8d/", f"{pvp}/rahasya-traya-vivaraNam.md", source_script=sanscript.TAMIL)
  dump_text(f"{BASE_URL}/%e0%ae%b0%e0%ae%b9%e0%ae%b8%e0%af%8d%e0%ae%af%e0%ae%a4%e0%af%8d%e0%ae%b0%e0%ae%af-%e0%ae%a4%e0%af%80%e0%ae%aa%e0%ae%bf%e0%ae%95%e0%af%88/", f"{pvp}/rahasya-traya-dIpikA.md", source_script=sanscript.TAMIL)
  dump_text(f"{BASE_URL}/maanikkamaalai/", f"{pvp}/mANikka-mAlai.md", source_script=sanscript.TAMIL)
  dump_text(f"{BASE_URL}/nigamanapadi/", f"{pvp}/nigamana-paDi.md", source_script=sanscript.TAMIL)

  # Piḷḷai Lokācārya
  pl = f"{tattvam}/lokAchArya-shAkhA/lokAchAryaH"
  dump_text(f"{BASE_URL}/%e0%ae%9a%e0%ae%b0%e0%ae%ae%e0%af%87%e0%ae%be%e0%ae%aa%e0%ae%be%e0%ae%af-%e0%ae%a8%e0%ae%bf%e0%ae%b0%e0%af%8d%e0%ae%a3%e0%ae%af%e0%ae%ae%e0%af%8d/", f"{tattvam}/lokAchArya-shAkhA/nAyanAr-AchAn-piLLai/charamopAya-nirNayaH/sarva-prastutiH.md", source_script=sanscript.TAMIL)
  dump_text(f"{BASE_URL}/%e0%ae%9a%e0%ae%b0%e0%ae%ae%e0%af%8b%e0%ae%aa%e0%ae%be%e0%ae%af-%e0%ae%a4%e0%ae%be%e0%ae%a4%e0%af%8d%e0%ae%aa%e0%ae%b0%e0%af%8d%e0%ae%af%e0%ae%ae%e0%af%8d/", f"{tattvam}/lokAchArya-shAkhA/charamopAya-tAtparyam.md", source_script=sanscript.TAMIL)
  dump_text(f"{BASE_URL}/%e0%ae%a4%e0%ae%a9%e0%ae%bf-%e0%ae%a4%e0%af%8d%e0%ae%b5%e0%ae%af%e0%ae%ae%e0%af%8d/", f"{pl}/tani-dvayam.md", source_script=sanscript.TAMIL)
  dump_text(f"{BASE_URL}/%e0%ae%a4%e0%ae%a9%e0%ae%bf-%e0%ae%9a%e0%ae%b0%e0%ae%ae%e0%ae%ae%e0%af%8d/", f"{pl}/tani-charamam.md", source_script=sanscript.TAMIL)
  dump_text(f"{BASE_URL}/%e0%ae%85%e0%ae%b0%e0%af%8d%e0%ae%a4%e0%af%8d%e0%ae%a4-%e0%ae%aa%e0%ae%9e%e0%af%8d%e0%ae%9a%e0%ae%95%e0%ae%ae%e0%af%8d/", f"{pl}/artha-panchakam.md", source_script=sanscript.TAMIL)
  dump_text(f"{BASE_URL}/%e0%ae%a4%e0%ae%a4%e0%af%8d%e0%ae%a4%e0%af%8d%e0%ae%b5-%e0%ae%b6%e0%af%87%e0%ae%95%e0%ae%b0%e0%ae%ae%e0%af%8d/", f"{pl}/tattva-shekharam.md", source_script=sanscript.TAMIL)
  dump_text(f"{BASE_URL}/%e0%ae%a4%e0%ae%a4%e0%af%8d%e0%ae%b5%e0%ae%a4%e0%af%8d%e0%ae%b0%e0%ae%af%e0%ae%ae%e0%af%8d-%e0%ae%9a%e0%ae%bf%e0%ae%a4%e0%af%8d%e0%ae%aa%e0%af%8d%e0%ae%b0%e0%ae%95%e0%ae%b0%e0%ae%a3%e0%ae%ae%e0%af%8d/", f"{pl}/tattva-trayam/mUlam.md", source_script=sanscript.TAMIL)
  dump_text(f"{BASE_URL}/%e0%ae%a4%e0%ae%a4%e0%af%8d%e0%ae%b5%e0%ae%a4%e0%af%8d%e0%ae%b0%e0%ae%af%e0%ae%ae%e0%af%8d-%e0%ae%85%e0%ae%9a%e0%ae%bf%e0%ae%a4%e0%af%8d%e0%ae%aa%e0%af%8d%e0%ae%b0%e0%ae%95%e0%ae%b0%e0%ae%a3%e0%ae%ae/", f"{pl}/tattva-trayam/mUlam_achit.md", source_script=sanscript.TAMIL)
  dump_text(f"{BASE_URL}/%e0%ae%a4%e0%ae%a4%e0%af%8d%e0%ae%b5%e0%ae%a4%e0%af%8d%e0%ae%b0%e0%ae%af%e0%ae%ae%e0%af%8d-%e0%ae%88%e0%ae%b6%e0%af%8d%e0%ae%b5%e0%ae%b0%e0%ae%aa%e0%af%8d%e0%ae%b0%e0%ae%95%e0%ae%b0%e0%ae%a3%e0%ae%ae/", f"{pl}/tattva-trayam/mUlam_Ishvara.md", source_script=sanscript.TAMIL)
  dump_text(f"{BASE_URL}/nava-vidha-sambhandam/", f"{pl}/nava-vidha-sambandham.md", source_script=sanscript.TAMIL)
  dump_text(f"{BASE_URL}/navaratnamaalai/", f"{pl}/navaratna-mAlai.md", source_script=sanscript.TAMIL)
  dump_text(f"{BASE_URL}/sara-sangraham/", f"{pl}/sAra-sangraham.md", source_script=sanscript.TAMIL)
  dump_text(f"{BASE_URL}/prameya-sekaram/", f"{pl}/prameya-shekharam.md", source_script=sanscript.TAMIL)
  dump_text(f"{BASE_URL}/%e0%ae%aa%e0%ae%b0%e0%ae%a8%e0%af%8d%e0%ae%a4%e0%ae%aa%e0%ae%9f%e0%ae%bf/", f"{pl}/parandap-paDi.md", source_script=sanscript.TAMIL)
  dump_text(f"{BASE_URL}/yadrucchikappadi/", f"{pl}/yadRchChikA-paDi.md", source_script=sanscript.TAMIL)
  dump_text(f"{BASE_URL}/%e0%ae%b6%e0%af%8d%e0%ae%b0%e0%ae%bf%e0%ae%af%e0%ae%aa%e0%ae%a4%e0%ae%bf%e0%ae%aa%e0%af%8d%e0%ae%aa%e0%ae%9f%e0%ae%bf/", f"{pl}/shriyaH-pati-paDi.md", source_script=sanscript.TAMIL)
  dump_text(f"{BASE_URL}/sakala-pramana-taatparyam/", f"{pl}/sakala-pramANa-tAtparyam.md", source_script=sanscript.TAMIL)
  dump_text(f"{BASE_URL}/%e0%ae%a4%e0%ae%a9%e0%ae%bf-%e0%ae%aa%e0%af%8d%e0%ae%b0%e0%ae%a3%e0%ae%b5%e0%ae%ae%e0%af%8d/", f"{pl}/tani-praNavam.md", source_script=sanscript.TAMIL)
  dump_text(f"{BASE_URL}/samsaara-saamrajyam/", f"{pl}/saMsAra-sAmrAjyam.md", source_script=sanscript.TAMIL)
  dump_text(f"{BASE_URL}/prapanna-paritranam/", f"{pl}/prapanna-paritrANam.md", source_script=sanscript.TAMIL)
  dump_series(f"{BASE_URL}/%e0%ae%ae%e0%af%81%e0%ae%ae%e0%af%81%e0%ae%95%e0%af%8d%e0%ae%b7%e0%af%81%e0%ae%aa%e0%af%8d%e0%ae%aa%e0%ae%9f%e0%ae%bf-%e0%ae%a4%e0%ae%bf%e0%ae%b0%e0%af%81%e0%ae%ae%e0%ae%a8%e0%af%8d%e0%ae%a4%e0%af%8d/", f"{pl}/mumuxup-paDi/", start_index=1, source_script=sanscript.TAMIL)
  dump_series(f"{BASE_URL}/archiradi/", f"{pl}/archir-Adi/", start_index=1, source_script=sanscript.TAMIL)
  dump_series(f"{BASE_URL}/%e0%ae%b8%e0%ae%aa%e0%af%8d%e0%ae%a4%e0%ae%95%e0%ae%be%e0%ae%a4%e0%af%88-part-1/", f"{pl}/sapta-gAthA/", start_index=1, source_script=sanscript.TAMIL)
  dump_series(f"{BASE_URL}/srivacanabusanam-prk-01-ayee/", f"{pl}/shrI-vachana-bhUShaNam/vyAkhyA/", start_index=1, source_script=sanscript.TAMIL)

  # Other Lokācārya-śākhā ācāryas
  dump_text(f"{BASE_URL}/%e0%ae%9a%e0%af%86%e0%ae%af%e0%af%8d%e0%ae%af%e0%ae%a4%e0%ae%be%e0%ae%ae%e0%ae%b0%e0%af%88%e0%ae%a4%e0%af%8d-%e0%ae%a4%e0%ae%be%e0%ae%b3%e0%ae%bf%e0%ae%a3%e0%af%88-%e0%ae%b5%e0%af%8d%e0%ae%af/", f"{kriya}/lokAchArya-shAkhA/piLLai-lokaM-jIyar/seyya-tAmarai-tAlinai_vALHiye_bhAShyam.md", source_script=sanscript.TAMIL)
  dump_text(f"{BASE_URL}/muktabhogavalee/", f"{tattvam}/lokAchArya-shAkhA/AchchAn-piLLai/mukta-bhogAvalI.md", source_script=sanscript.TAMIL)
  dump_text(f"{BASE_URL}/atma-vivaham-of-swami-namjeer/", f"{tattvam}/lokAchArya-shAkhA/nan-jIyar/Atma-vivAhaH.md", source_script=sanscript.TAMIL)
  dump_text(f"{BASE_URL}/mumukshukrityam-of-swami-namjeer/", f"{tattvam}/lokAchArya-shAkhA/nan-jIyar/mumuxu-kRtyam.md", source_script=sanscript.TAMIL)
  dump_text(f"{BASE_URL}/%e0%ae%a4%e0%ae%bf%e0%ae%b0%e0%af%81%e0%ae%95%e0%af%8d%e0%ae%95%e0%af%8b%e0%ae%b3%e0%af%82%e0%ae%b0%e0%af%8d%e0%ae%aa%e0%af%8d-%e0%ae%aa%e0%af%86%e0%ae%a3%e0%af%8d%e0%ae%aa%e0%ae%bf%e0%ae%b3%e0%af%8d/", f"{tattvam}/lokAchArya-shAkhA/tiruk-kOlUr-peNpiLLai-rahasyam.md", source_script=sanscript.TAMIL)
  dump_series(f"{BASE_URL}/%e0%ae%a4%e0%ae%bf%e0%ae%b0%e0%af%81%e0%ae%ae%e0%ae%a8%e0%af%8d%e0%ae%a4%e0%af%8d%e0%ae%b0-%e0%ae%aa%e0%af%8d%e0%ae%b0%e0%ae%95%e0%ae%b0%e0%ae%a3%e0%ae%ae%e0%af%8d/", f"{tattvam}/lokAchArya-shAkhA/aLHagiya-manavALa-nAyanAr/aruLi-cheyAl-rahasyam/tirumandra-pragaraNa/", start_index=1, source_script=sanscript.TAMIL)
  dump_text(f"{BASE_URL}/acharya-hrudayam-moolam/", f"{tattvam}/lokAchArya-shAkhA/aLHagiya-manavALa-nAyanAr/AchArya-hRdayam/mUlam.md", source_script=sanscript.TAMIL)
  dump_series(f"{BASE_URL}/acharya-hrudayam-prk-01/", f"{tattvam}/lokAchArya-shAkhA/aLHagiya-manavALa-nAyanAr/AchArya-hRdayam/AyI_vyAkhyA/", start_index=1, source_script=sanscript.TAMIL)
  dump_series(f"{BASE_URL}/ciriya-rahasyangal-part-1/", f"{tattvam}/lokAchArya-shAkhA/chiriya-rahasyangaL", source_script=sanscript.TAMIL)
  dump_text(f"{BASE_URL}/rahasyatraya-kaarikaavazhi/", f"{tattvam}/lokAchArya-shAkhA/ajnAta-kartA/rahasya-traya-kArikAvalI/", source_script=sanscript.DEVANAGARI)
  dump_text(f"{BASE_URL}/tattva-boosanam/", f"{tattvam}/misc/tattva-bhUShaNam.md", source_script=sanscript.TAMIL)

  # Aruḷāḷapperumāḷ Emperumāṉār
  dump_text(f"{BASE_URL}/gnana-saram/", f"{tattvam}/aruLALa-p-emberumAn_yajna-mUrtiH/jnAna-sAraH/mUlam.md", source_script=sanscript.TAMIL)
  dump_text(f"{BASE_URL}/%e0%ae%9e%e0%ae%be%e0%ae%a9-%e0%ae%b8%e0%ae%be%e0%ae%b0-%e0%ae%b5%e0%af%8d%e0%ae%af%e0%ae%be%e0%ae%95%e0%af%8d%e0%ae%af%e0%ae%be%e0%ae%a9%e0%ae%ae%e0%af%8d/", f"{tattvam}/aruLALa-p-emberumAn_yajna-mUrtiH/jnAna-sAraH/maNavALa-mAmuniH.md", source_script=sanscript.TAMIL)
  dump_text(f"{BASE_URL}/prameya-saram/", f"{tattvam}/aruLALa-p-emberumAn_yajna-mUrtiH/prameya-sAraH/mUlam.md", source_script=sanscript.TAMIL)
  dump_text(f"{BASE_URL}/%e0%ae%aa%e0%af%8d%e0%ae%b0%e0%ae%ae%e0%af%87%e0%ae%af-%e0%ae%b8%e0%ae%be%e0%ae%b0%e0%ae%ae%e0%af%8d-%e0%ae%b5%e0%af%8d%e0%ae%af%e0%ae%be%e0%ae%95%e0%af%8d%e0%ae%af%e0%ae%be%e0%ae%a9%e0%ae%ae%e0%af%8d/", f"{tattvam}/aruLALa-p-emberumAn_yajna-mUrtiH/prameya-sAraH/maNavALa-mAmuniH.md", source_script=sanscript.TAMIL)


def bhagavad_vishayam():
  base_dir = f"{VISHVASA}/rAmAnujIyam/content/kAvyam/drAviDam/4k-divya-prabandha/sarva-prastutiH/23_tiru-vAy-moLHi_namm-ALHvAr_2791-3892"
  bv_dir = f"{base_dir}/bhagavad-viShayam"
  dump_text(f"{BASE_URL}/dramidaamnaaya-sanghathi/", f"{bv_dir}/vAdi-kesari-dramiDopaniShat-sangatiH/00.md")
  dump_text(f"{BASE_URL}/dramidopanishat-tatparya-ratnavazhi-moolam/", f"{bv_dir}/venkaTa-nAthAryaH/en_rangAchArI_ratnAvalI_sAra/01_tatparya_ratnavali.md")
  dump_text(f"{BASE_URL}/dramidopanishat-saram/", f"{bv_dir}/venkaTa-nAthAryaH/en_rangAchArI_ratnAvalI_sAra/02_sara.md")
  # 6000-padi, 9000-padi, 12000-padi, 36000-padi are interleaved into {base_dir}/sarva-prastutiH/
  dump_series(f"{BASE_URL}/6000-padi-centum-01/", f"{bv_dir}/6k_tiruk-kurugaip-pirAn-piLLAn", source_script=sanscript.TAMIL)
  dump_series(f"{BASE_URL}/9000-padi-centum-01/", f"{bv_dir}/9k_nan-jIyar_nam-piLLai", source_script=sanscript.TAMIL)
  for centum in range(1, 5):
    dump_series(f"{BASE_URL}/{centum:02d}-01-12000-36000-padi/", f"{bv_dir}/12k_vAdikesari-jIyar__36k_IDu_nam-piLLai_vaDakkut-tiru-vIdi-piLLai/sarva-prastutiH/{centum:02d}", source_script=sanscript.TAMIL)


def bhagavad_gItA():
  # Interleaved into mahAbhAratam/.../bhagavad-gItA-parva/sarva-prastutiH/ + static/vyAsaH/.../rAmAnujaH/
  base_dir = f"{VISHVASA}/mahAbhAratam/content/vyAsaH/shlokashaH/bhagavad-gItA-parva/TIkA"
  dump_text(f"{BASE_URL}/%e0%ae%ae%e0%af%81%e0%ae%a4%e0%ae%b2%e0%af%8d-%e0%ae%85%e0%ae%a4%e0%af%8d%e0%ae%a4%e0%ae%bf%e0%ae%af%e0%ae%be%e0%ae%af%e0%ae%ae%e0%af%8d/", f"{base_dir}/ta_gItA-veNpA_01.md", source_script=sanscript.TAMIL)
  dump_text(f"{BASE_URL}/gitarthasangraha-raksa/", f"{VISHVASA}/mahAbhAratam/content/vyAsaH/shlokashaH/bhagavad-gItA-parva/meta/yAmuna-gItArtha-sangrahaH/")
  dump_series(f"{BASE_URL}/%e0%a4%a4%e0%a4%be%e0%a4%a4%e0%a5%8d%e0%a4%aa%e0%a4%b0%e0%a5%8d%e0%a4%af%e0%a4%9a%e0%a4%a8%e0%a5%8d%e0%a4%a6%e0%a5%8d%e0%a4%b0%e0%a4%bf%e0%a4%95%e0%a4%be-%e0%a4%aa%e0%a5%8d%e0%a4%b0%e0%a4%a5%e0%a4%ae/", f"{VISHVASA}/mahAbhAratam/content/vyAsaH/shlokashaH/bhagavad-gItA-parva/sarva-prastutiH/")
  dump_series(f"{BASE_URL}/%e0%a4%b6%e0%a5%8d%e0%a4%b0%e0%a5%80%e0%a4%ae%e0%a4%a6%e0%a5%8d%e0%a4%97%e0%a5%80%e0%a4%a4%e0%a4%be%e0%a4%ad%e0%a4%be%e0%a4%b7%e0%a5%8d%e0%a4%af%e0%a4%ae%e0%a5%8d-%e0%a4%aa%e0%a5%8d%e0%a4%b0%e0%a4%a5/", f"{VISHVASA}/mahAbhAratam/static/vyAsaH/shlokashaH/06-bhIShma-parva/03-bhagavad-gItA-parva/saMskRtam/rAmAnujaH/sarvASh_TIkAH/")


def divya_prabandham():
  dp = f"{VISHVASA}/rAmAnujIyam/content/kAvyam/drAviDam/4k-divya-prabandha/sarva-prastutiH"
  dump_text(f"{BASE_URL}/%e0%a4%b6%e0%a5%8d%e0%a4%b0%e0%a5%80-%e0%a4%b9%e0%a4%b8%e0%a5%8d%e0%a4%a4%e0%a4%bf%e0%a4%97%e0%a4%bf%e0%a4%b0%e0%a4%bf%e0%a4%ae%e0%a4%be%e0%a4%b9%e0%a4%be%e0%a4%a4%e0%a5%8d%e0%a4%ae%e0%a5%8d%e0%a4%af/", f"{VISHVASA}/rAmAnujIyam/content/tattvam/venkaTa-nAtha-shAkhA/venkaTanAthaH/chillarai-rahasyangaL/mUlam/hastigirimAhAtmyam.md", source_script=sanscript.TAMIL)
  dump_text(f"{BASE_URL}/thiruppavai-2000padi-vyakya/", f"{dp}/02_tirup-pAvai_ANDAL_474-503/TIkA/2000_AyI-jananyAchAryaH.md", source_script=sanscript.TAMIL)
  dump_text(f"{BASE_URL}/thiruppavai-3000padi-vyakya/", f"{dp}/02_tirup-pAvai_ANDAL_474-503/TIkA/3000_periyav-AchAn-piLLai.md", source_script=sanscript.TAMIL)
  dump_text(f"{BASE_URL}/thiruppavai-4000padi-vyakya/", f"{dp}/02_tirup-pAvai_ANDAL_474-503/TIkA/4000_AyI-jananyAchAryaH.md", source_script=sanscript.TAMIL)
  dump_text(f"{BASE_URL}/perumal-thirumozhi-vyakya/", f"{dp}/04_perumAL_tiru-moLHi_kula-shEkhara_647-751/periyav-AchAn-piLLai.md", source_script=sanscript.TAMIL)
  dump_text(f"{BASE_URL}/thirupallandu-vyakyanam-part-1/", f"{dp}/01_tirup-pallaNDu_tiru-moLHi_pEriyaLHvar_1-473/00_tiru-pallANDu/periyav-AchchAn-piLLai_me/01.md", source_script=sanscript.TAMIL)
  dump_text(f"{BASE_URL}/thirupallandu-vyakyanam-part-2/", f"{dp}/01_tirup-pallaNDu_tiru-moLHi_pEriyaLHvar_1-473/00_tiru-pallANDu/periyav-AchchAn-piLLai_me/02.md", source_script=sanscript.TAMIL)
  dump_text(f"{BASE_URL}/thirupalliezuchi-vyakyanam/", f"{dp}/07_tirup-paLLiy-eLHuchchi_toNDar-aDip-poDi-ALHvAr_917-926/periyav-AchAn-piLLai.md", source_script=sanscript.TAMIL)
  dump_text(f"{BASE_URL}/amalanaadipirraan-vyakyanam/", f"{dp}/08_amalan_Adi-pirAn_tirup-pAN-ALHvAr_927-936/periyav-AchAn-piLLai.md", source_script=sanscript.TAMIL)
  dump_text(f"{BASE_URL}/kanninum-ciruttambu-vyakyanam/", f"{dp}/09_kaNNi-nuN-siRHut-tAmbu_madhura-kavi-ALHvAr_937-947/vyAkhyAnam.md", source_script=sanscript.TAMIL)
  dump_text(f"{BASE_URL}/thiruvaciriyam-vyakyanam/", f"{dp}/18_tiruv-Asiriyam_namm-ALHvAr_2578-2584/vyAkhyAnam.md", source_script=sanscript.TAMIL)


def guruparampara_smrithi():
  aitihyam = f"{VISHVASA}/rAmAnujIyam/content/kAvyam/drAviDam/aitihyam"
  dump_text(f"{BASE_URL}/guruparampara-sangraham/", f"{aitihyam}/bhagavad-bhAgavatAchArya-janmadina-stotram.md")
  dump_text(f"{BASE_URL}/%e0%ae%b5%e0%ae%be%e0%ae%95%e0%af%8d%e0%ae%af-%e0%ae%95%e0%af%81%e0%ae%b0%e0%af%81%e0%ae%aa%e0%ae%b0%e0%ae%ae%e0%af%8d%e0%ae%aa%e0%ae%b0%e0%ae%be/", f"{aitihyam}/vAkya-guruparamparA.md", source_script=sanscript.TAMIL)
  dump_text(f"{BASE_URL}/%e0%ae%9c%e0%af%80%e0%ae%af%e0%ae%b0%e0%af%8d%e0%ae%aa%e0%ae%9f%e0%ae%bf-%e0%ae%a4%e0%ae%bf%e0%ae%b0%e0%af%81%e0%ae%b5%e0%ae%be%e0%ae%b0%e0%ae%be%e0%ae%a4%e0%ae%a9%e0%ae%95%e0%af%8d%e0%ae%b0%e0%ae%ae/", f"{VISHVASA}/rAmAnujIyam/content/kriyA/lokAchArya-shAkhA/jIyar-paDi-tiruvArAdhana-kramaH.md", source_script=sanscript.TAMIL)
  dump_text(f"{BASE_URL}/%e0%a4%a8%e0%a4%bf%e0%a4%a4%e0%a5%8d%e0%a4%af%e0%a4%be%e0%a4%b0%e0%a4%be%e0%a4%a7%e0%a4%a8%e0%a4%b5%e0%a4%bf%e0%a4%a7%e0%a4%bf-%e0%a4%b6%e0%a5%8d%e0%a4%b0%e0%a5%80%e0%a4%b5%e0%a4%be%e0%a4%a6%e0%a4%bf/", f"{VISHVASA}/rAmAnujIyam/content/kriyA/lokAchArya-shAkhA/vAdi-bhIkara-nityArAdhana-vidhiH.md")


def stotras():
  rm_p = f"{VISHVASA}/rAmAnujIyam/content/kAvyam/padyam"
  rm_d = f"{VISHVASA}/rAmAnujIyam/content/kAvyam/drAviDam"
  pv_p = f"{VISHVASA}/purANam_vaiShNavam/content/kAvyam/padyam/shrIvaiShNava-kRtam"
  # Āyī Jananyācārya
  dump_text(f"{BASE_URL}/ayee-prapatti/", f"{rm_p}/dAxiNAchAryAH/AyI-jananyAchAryaH/prapattiH.md")
  dump_text(f"{BASE_URL}/ayee-mangalam/", f"{rm_p}/dAxiNAchAryAH/AyI-jananyAchAryaH/mangalam.md")
  dump_text(f"{BASE_URL}/kuranghee-panchakam/", f"{rm_p}/dAxiNAchAryAH/AyI-jananyAchAryaH/kurangI-panchakam.md")
  dump_text(f"{BASE_URL}/ayee-andadi/", f"{rm_d}/AyI-antAdi.md")
  # Rāmānuja stotra-s
  dump_text(f"{BASE_URL}/%e0%a4%b6%e0%a5%8d%e0%a4%b0%e0%a5%80%e0%a4%b0%e0%a4%be%e0%a4%ae%e0%a4%be%e0%a4%a8%e0%a5%81%e0%a4%9c%e0%a4%be%e0%a4%b7%e0%a5%8d%e0%a4%9f%e0%a4%aa%e0%a4%a6%e0%a5%80/", f"{rm_p}/rAmAnuja-stutiH/rAmAnujAShTapadI.md")
  dump_text(f"{BASE_URL}/%e0%a4%af%e0%a4%a4%e0%a4%bf%e0%a4%b0%e0%a4%be%e0%a4%9c%e0%a4%ae%e0%a4%99%e0%a5%8d%e0%a4%97%e0%a4%b2%e0%a4%ae%e0%a5%8d/", f"{rm_p}/rAmAnuja-stutiH/yatirAja-mangalam_2.md")
  dump_text(f"{BASE_URL}/%e0%a4%b6%e0%a5%8d%e0%a4%b0%e0%a5%80%e0%a4%aa%e0%a4%be%e0%a4%a6%e0%a4%a4%e0%a5%80%e0%a4%b0%e0%a5%8d%e0%a4%a5%e0%a4%b6%e0%a5%8d%e0%a4%b2%e0%a5%8b%e0%a4%95%e0%a4%be%e0%a4%83/", f"{rm_p}/rAmAnuja-stutiH/shrIpAdatIrtha-shlokAH.md")
  dump_text(f"{BASE_URL}/%e0%a4%af%e0%a4%a4%e0%a4%bf%e0%a4%b0%e0%a4%be%e0%a4%9c-%e0%a4%a6%e0%a4%a3%e0%a5%8d%e0%a4%a1%e0%a4%95%e0%a4%83/", f"{rm_p}/rAmAnuja-stutiH/yatirAja-daNDakaH.md")
  dump_text(f"{BASE_URL}/tirumanjana-kattiyam/", f"{rm_d}/snapana-bandhAH_kaTTiyam/rAmAnuja-vaDivaLHaku-kaTTiyam.md", source_script=sanscript.TAMIL)
  dump_text(f"{BASE_URL}/sri-ramanuja-astottarasatanamavazhi/", f"{rm_p}/rAmAnuja-stutiH/aShTottara-shata-nAmAvaliH.md")
  dump_text(f"{BASE_URL}/%e0%a4%aa%e0%a5%8d%e0%a4%b0%e0%a4%be%e0%a4%b0%e0%a5%8d%e0%a4%a5%e0%a4%a8%e0%a4%be%e0%a4%aa%e0%a4%9e%e0%a5%8d%e0%a4%9a%e0%a4%95%e0%a4%ae%e0%a5%8d/", f"{rm_p}/rAmAnuja-stutiH/shrI-rAmAnuja-stotra-ratnAvalI/sa.md")
  # Kūreśa, Godā, Piḷḷai Lokācārya, Sudarśana, Tirumaḻisai Aṇṇāvappaṅgār
  dump_text(f"{BASE_URL}/%e0%a4%b6%e0%a5%8d%e0%a4%b0%e0%a5%80-%e0%a4%95%e0%a5%82%e0%a4%b0%e0%a5%87%e0%a4%b6%e0%a4%b5%e0%a4%bf%e0%a4%9c%e0%a4%af%e0%a4%83/", f"{pv_p}/kUresha-shrIvatsAnka-mishraH/stutiH/kUresha-vijayaH.md")
  dump_text(f"{BASE_URL}/%e0%a4%b6%e0%a5%8d%e0%a4%b0%e0%a5%80%e0%a4%95%e0%a5%82%e0%a4%b0%e0%a4%a8%e0%a4%be%e0%a4%a5-%e0%a4%aa%e0%a4%9e%e0%a5%8d%e0%a4%9a%e0%a4%be%e0%a4%b6%e0%a4%a4%e0%a5%8d/", f"{pv_p}/kUresha-shrIvatsAnka-mishraH/stutiH/kUranAtha-panchAshat.md")
  dump_text(f"{BASE_URL}/%e0%a4%b6%e0%a5%8d%e0%a4%b0%e0%a5%80-%e0%a4%95%e0%a5%82%e0%a4%b0%e0%a5%87%e0%a4%b6-%e0%a4%b5%e0%a4%bf%e0%a4%82%e0%a4%b6%e0%a4%a4%e0%a4%bf%e0%a4%83/", f"{pv_p}/kUresha-shrIvatsAnka-mishraH/stutiH/kUresha-viMshatiH.md")
  dump_text(f"{BASE_URL}/%e0%a4%97%e0%a5%8b%e0%a4%a6%e0%a4%be-%e0%a4%ae%e0%a4%99%e0%a5%8d%e0%a4%97%e0%a4%b3%e0%a4%ae%e0%a5%8d/", f"{pv_p}/prakIrNam/godA-mangalam.md")
  dump_text(f"{BASE_URL}/%e0%a4%95%e0%a5%8d%e0%a4%b7%e0%a4%be%e0%a4%ae%e0%a4%be%e0%a4%b8%e0%a5%8d%e0%a4%a4%e0%a4%b5%e0%a4%83/", f"{rm_p}/dAxiNAchAryAH/lokAchArya-stutiH/xAmA-stavaH.md")
  dump_text(f"{BASE_URL}/%e0%a4%a8%e0%a4%bf%e0%a4%a4%e0%a5%8d%e0%a4%af%e0%a4%a4%e0%a4%a8%e0%a4%bf%e0%a4%af%e0%a4%a8%e0%a5%8d/", f"{rm_p}/dAxiNAchAryAH/lokAchArya-stutiH/nitya-taniyan.md")
  dump_text(f"{BASE_URL}/sudarshana-stotram/", f"{VISHVASA}/AgamaH_vaiShNavaH/content/pAncharAtrAgamaH/ahirbudhnya-saMhitA/61.md")
  for slug, fname in [
    ("%e0%a4%b6%e0%a5%8d%e0%a4%b0%e0%a5%80%e0%a4%b8%e0%a5%81%e0%a4%a6%e0%a4%b0%e0%a5%8d%e0%a4%b6%e0%a4%a8%e0%a4%95%e0%a4%b5%e0%a4%9a%e0%a4%ae%e0%a5%8d", "kavacham.md"),
    ("%e0%a4%b8%e0%a5%81%e0%a4%a6%e0%a4%b0%e0%a5%8d%e0%a4%b6%e0%a4%a8%e0%a4%9a%e0%a4%95%e0%a5%8d%e0%a4%b0-%e0%a4%a8%e0%a4%be%e0%a4%ae%e0%a4%be%e0%a4%b5%e0%a4%b2%e0%a4%bf%e0%a4%83", "chakra-nAmAvaliH.md"),
    ("%e0%a4%b6%e0%a5%8d%e0%a4%b0%e0%a5%80%e0%a4%b8%e0%a5%81%e0%a4%a6%e0%a4%b0%e0%a5%8d%e0%a4%b6%e0%a4%a8-%e0%a4%ae%e0%a4%99%e0%a5%8d%e0%a4%97%e0%a4%b2%e0%a4%ae%e0%a5%8d", "mangalam.md"),
    ("%e0%a4%b6%e0%a5%8d%e0%a4%b0%e0%a5%80%e0%a4%b8%e0%a5%81%e0%a4%a6%e0%a4%b0%e0%a5%8d%e0%a4%b6%e0%a4%a8-%e0%a4%aa%e0%a5%8d%e0%a4%b0%e0%a4%aa%e0%a4%a4%e0%a5%8d%e0%a4%a4%e0%a4%bf%e0%a4%83", "prapattiH.md"),
    ("%e0%a4%b6%e0%a5%8d%e0%a4%b0%e0%a5%80%e0%a4%b8%e0%a5%81%e0%a4%a6%e0%a4%b0%e0%a5%8d%e0%a4%b6%e0%a4%a8%e0%a4%9a%e0%a4%95%e0%a5%8d%e0%a4%b0%e0%a4%b8%e0%a5%8d%e0%a4%a4%e0%a5%81%e0%a4%a4%e0%a4%bf", "chakra-stutiH.md"),
    ("%e0%a4%b6%e0%a5%8d%e0%a4%b0%e0%a5%80%e0%a4%b8%e0%a5%81%e0%a4%a6%e0%a4%b0%e0%a5%8d%e0%a4%b6%e0%a4%a8%e0%a4%be%e0%a4%b7%e0%a5%8d%e0%a4%9f%e0%a5%8b%e0%a4%a4%e0%a5%8d%e0%a4%a4%e0%a4%b0%e0%a4%b6%e0%a4%a4", "aShTottara-shatanAma-stotram.md"),
  ]:
    dump_text(f"{BASE_URL}/{slug}/", f"{pv_p}/prakIrNam/sudarshanaH/{fname}")
  dump_text(f"{BASE_URL}/%e0%a4%b5%e0%a4%b0%e0%a4%a3%e0%a4%aa%e0%a4%9e%e0%a5%8d%e0%a4%9a%e0%a4%b5%e0%a4%bf%e0%a4%ae%e0%a5%8d%e0%a4%b6%e0%a4%a4%e0%a4%bf%e0%a4%83/", f"{rm_p}/dAxiNAchAryAH/tirumaLHisai-aNNavappangAr/varaNa-panchaviMshatiH.md")
  dump_text(f"{BASE_URL}/%e0%a4%b2%e0%a4%95%e0%a5%8d%e0%a4%b7%e0%a5%8d%e0%a4%ae%e0%a5%80%e0%a4%b8%e0%a5%8d%e0%a4%a4%e0%a5%8b%e0%a4%a4%e0%a5%8d%e0%a4%b0%e0%a4%ae%e0%a5%8d/", f"{rm_p}/dAxiNAchAryAH/tirumaLHisai-aNNavappangAr/laxmI-stotram.md")
  dump_text(f"{BASE_URL}/%e0%a4%b6%e0%a5%8d%e0%a4%b0%e0%a5%80%e0%a4%ad%e0%a4%95%e0%a5%8d%e0%a4%a4%e0%a4%bf%e0%a4%b8%e0%a4%be%e0%a4%b0%e0%a5%8b%e0%a4%a6%e0%a4%af%e0%a4%ae%e0%a5%8d/", f"{rm_p}/dAxiNAchAryAH/tirumaLHisai-aNNavappangAr/bhaktisArodayam.md")
  # Varavaramuni stotras + Yatirājaviṁśati vyākhyās + Aṇṇā śatakam
  vv = f"{rm_d}/vara-vara-saumya-sundara-jAmAtR-muniH"
  dump_text(f"{BASE_URL}/%e0%a4%b6%e0%a5%8d%e0%a4%b0%e0%a5%80-%e0%a4%b5%e0%a4%b0%e0%a4%b5%e0%a4%b0%e0%a4%ae%e0%a5%81%e0%a4%a8%e0%a4%bf%e0%a4%ae%e0%a4%99%e0%a5%8d%e0%a4%97%e0%a4%b3%e0%a4%be%e0%a4%b6%e0%a4%be%e0%a4%b8%e0%a4%a8/", f"{vv}/stutiH/mangalAshAsanam.md")
  dump_text(f"{BASE_URL}/varavaramuni-astakam/", f"{vv}/stutiH/aShTakam.md", source_script=sanscript.TAMIL)
  dump_text(f"{BASE_URL}/%e0%a4%b6%e0%a5%8d%e0%a4%b0%e0%a5%80-%e0%a4%b5%e0%a4%b0%e0%a4%b5%e0%a4%b0%e0%a4%ae%e0%a5%81%e0%a4%a8%e0%a4%bf%e0%a4%aa%e0%a5%8d%e0%a4%b0%e0%a4%aa%e0%a4%a4%e0%a5%8d%e0%a4%a4%e0%a4%bf%e0%a4%83/", f"{vv}/stutiH/prapattiH.md")
  dump_text(f"{BASE_URL}/varavaramuni-kanninum-ciruttambu/", f"{vv}/stutiH/kaNNi-nuN-shiru-tAmbu.md", source_script=sanscript.TAMIL)
  dump_text(f"{BASE_URL}/paadaadi-kesha-maalai/", f"{vv}/stutiH/pAdAdi-kesha-mAlai.md", source_script=sanscript.TAMIL)
  dump_text(f"{BASE_URL}/sampradaaya-chandrikai/", f"{vv}/stutiH/sampradAya-chandrikai.md", source_script=sanscript.TAMIL)
  dump_text(f"{BASE_URL}/srimadvaravaramuni-astottarasatanamavazhi/", f"{vv}/stutiH/aShTottara-shata-nAmAvaliH.md")
  dump_text(f"{BASE_URL}/%e0%a4%af%e0%a4%a4%e0%a4%bf%e0%a4%b0%e0%a4%be%e0%a4%9c%e0%a4%b5%e0%a4%bf%e0%a4%ae%e0%a5%8d%e0%a4%b6%e0%a4%a4%e0%a4%bf%e0%a4%b5%e0%a5%8d%e0%a4%af%e0%a4%be%e0%a4%96%e0%a5%8d%e0%a4%af%e0%a4%be/", f"{vv}/yati-rAja-viMshatiH/aNNavappangAr.md")
  dump_text(f"{BASE_URL}/%e0%ae%b6%e0%af%8d%e0%ae%b0%e0%af%80-%e0%ae%a4%e0%af%8a%e0%ae%9f%e0%af%8d%e0%ae%9f%e0%ae%be%e0%ae%9a%e0%ae%be%e0%ae%b0%e0%af%8d%e0%ae%af%e0%ae%b0%e0%af%8d-01/", f"{vv}/yati-rAja-viMshatiH/doDDAchAryaH.md", source_script=sanscript.TAMIL)
  dump_text(f"{BASE_URL}/%e0%ae%aa%e0%af%8d%e0%ae%b0%e0%ae%ae%e0%ae%be%e0%ae%a3%e0%ae%a4%e0%af%8d-%e0%ae%a4%e0%ae%bf%e0%ae%b0%e0%ae%9f%e0%af%8d%e0%ae%9f%e0%af%81/", f"{vv}/yati-rAja-viMshatiH/piLLai-lokam-jIyar_pramANa-tiraTTu.md", source_script=sanscript.TAMIL)
  dump_text(f"{BASE_URL}/%e0%ae%aa%e0%ae%bf%e0%ae%b3%e0%af%8d%e0%ae%b3%e0%af%88-%e0%ae%b2%e0%af%8b%e0%ae%95%e0%ae%ae%e0%af%8d%e0%ae%9c%e0%af%80%e0%ae%af%e0%ae%b0%e0%af%8d/", f"{vv}/yati-rAja-viMshatiH/piLLai-lokam-jIyar.md", source_script=sanscript.TAMIL)
  dump_text(f"{BASE_URL}/%e0%a4%b5%e0%a4%b0%e0%a4%b5%e0%a4%b0%e0%a4%ae%e0%a5%81%e0%a4%a8%e0%a4%bf-%e0%a4%b6%e0%a4%a4%e0%a4%95%e0%a4%ae%e0%a5%8d-%e0%a4%85%e0%a4%a3%e0%a5%8d%e0%a4%a3%e0%a4%be/", f"{vv}/stutiH/shatakam_aNNA.md")


if __name__ == "__main__":
  logging.basicConfig(level=logging.INFO)
  pass
