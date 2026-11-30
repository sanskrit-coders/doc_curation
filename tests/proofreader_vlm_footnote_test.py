"""Tests for Kaggle VLM footnote-audit staging, rule detection, and deterministic diff application."""
import json
from pathlib import Path

import numpy as np

from doc_curation.llm.proofreader.kaggle_jobs.infer_vlm_footnotes import parse_vlm_json
from doc_curation.llm.proofreader.kaggle_jobs.vlm_footnote_auditor import (
  AuditTarget,
  apply_vlm_footnote_diffs,
  build_audit_manifest,
  detect_footnote_rule_y,
  parse_markdown_footnotes,
  stage_and_push_vlm_kernel,
)


def test_detect_footnote_rule_y_tilted_and_faint():
  # White/aged background (~210) with tilted faint gray rule (~165) around y=180..186
  img = np.full((300, 400), 210, dtype=np.uint8)
  for x in range(60, 320):
    y = 180 + int((x - 60) * 6 / 260)
    img[y : y + 2, x] = 165
  ry, score = detect_footnote_rule_y(img)
  assert ry is not None
  assert 170 <= ry <= 196
  assert score > 12.0


def test_parse_and_apply_preserves_prose_and_styles(tmp_path):
  hist = tmp_path / "history"
  md_dir = hist / "v3" / "1_rAjadharma"
  md_dir.mkdir(parents=True)
  md_fp = md_dir / "sample.md"
  orig = (
    "+++\ntitle = \"Sample\"\n+++\n\n"
    "[[P132]] Prose [[wrd|word]] untouched.[^175]\n\n"
    "[^175]:\n"
    "    आ ब्रह्मन् राष्ट्राद्भवन्ति [[तषमपि|तेषाम् अपि]]।\n\n"
    "[[P133]] More prose.[^176]\n\n"
    "[^176]: [[P133]] No wait, [[bad|good]] print typo here.\n"
  )
  # Ensure [^176] doesn't carry [[P133]] inside body; test clean body
  orig = orig.replace("[^176]: [[P133]] No wait, ", "[^176]: ")
  md_fp.write_text(orig, encoding="utf-8")

  defs, refs = parse_markdown_footnotes(orig)
  assert defs["175"]["style"] == "indented"
  assert defs["176"]["style"] == "inline"
  assert [(r["fn_id"], r["p_at_ref"]) for r in refs] == [("175", 132), ("176", 133)]

  # Prepare dummy staged crop map
  st = tmp_path / "stage"
  (st / "crops_800dpi" / "v3").mkdir(parents=True)
  (st / "crops_400dpi" / "v3").mkdir(parents=True)
  crop_map = {}
  for p in (132, 133):
    p4 = st / "crops_400dpi" / "v3" / f"P{p:03d}_pdf{p+49:04d}.jpg"
    p8 = st / "crops_800dpi" / "v3" / f"P{p:03d}_pdf{p+49:04d}.jpg"
    p4.write_bytes(b"jpg4")
    p8.write_bytes(b"jpg8")
    crop_map[p] = {"c400": str(p4), "c800": str(p8)}

  tasks = build_audit_manifest(
    hist,
    [AuditTarget("v3", "1_rAjadharma/sample.md", 132, 133)],
    {"v3": crop_map},
    st,
  )
  assert len(tasks) == 2
  assert tasks[0]["footnotes"][0]["fn_id"] == "175"

  diffs = tmp_path / "footnote_diffs.jsonl"
  diffs.write_text(
    "\n".join(
      [
        json.dumps(
          {
            "task_id": "v3/1_rAjadharma/sample.md#P132",
            "md_rel": "v3/1_rAjadharma/sample.md",
            "page": 132,
            "results": [
              {
                "fn_id": "175",
                "status": "patch",
                "patches": [
                  {"old": "राष्ट्राद्भवन्ति", "new": "राष्ट्राद्भवति"},
                  {"old": "[[तषमपि|तेषाम् अपि]]", "new": "तेषाम् अपि"},
                ],
                "full_text": None,
                "note": "",
              }
            ],
          },
          ensure_ascii=False,
        ),
        json.dumps(
          {
            "task_id": "v3/1_rAjadharma/sample.md#P133",
            "md_rel": "v3/1_rAjadharma/sample.md",
            "page": 133,
            "results": [
              {
                "fn_id": "176",
                "status": "print_typo",
                "patches": [],
                "full_text": None,
                "note": "genuine print typo in scan",
              }
            ],
          },
          ensure_ascii=False,
        ),
      ]
    ),
    encoding="utf-8",
  )

  rep = apply_vlm_footnote_diffs(hist, diffs)
  assert rep["applied_count"] == 1
  updated = md_fp.read_text(encoding="utf-8")
  # Prose wrapper outside footnotes MUST remain untouched:
  assert "Prose [[wrd|word]] untouched.[^175]" in updated
  # Indented footnote fixed and clean wrapper unwrapped:
  assert "[^175]:\n    आ ब्रह्मन् राष्ट्राद्भवति तेषाम् अपि।" in updated
  # Verified genuine print typo preserved:
  assert "[^176]: [[bad|good]] print typo here." in updated


def test_parse_vlm_json_and_kernel_stage(tmp_path):
  parsed = parse_vlm_json("<think>hmm</think>\n```json\n{\"results\": [{\"fn_id\": \"1\", \"status\": \"ok\"}]}\n```")
  assert parsed["results"][0]["fn_id"] == "1"

  kd = stage_and_push_vlm_kernel(tmp_path / "kstage", push=False)
  meta = json.loads((kd / "kernel-metadata.json").read_text(encoding="utf-8"))
  assert meta["id"] == "vishvasvasuki/kane-vlm-footnote-audit"
  assert (kd / meta["code_file"]).is_file()

  # Guard non-dict patches, skip no-op patches, and reject mid-ellipsis severe truncation
  hist2 = tmp_path / "hist2" / "v3"
  hist2.mkdir(parents=True)
  long_body = ("Śloka text ... middle ellipsis " * 12).strip()
  (hist2 / "f.md").write_text(f"[[P1]] Text[^1] and[^2]\n\n[^1]: Sample footnote.\n\n[^2]: {long_body}\n", encoding="utf-8")
  diffs2 = tmp_path / "d2.jsonl"
  diffs2.write_text(
    "\n".join(
      [
        json.dumps({"md_rel": "v3/f.md", "page": 1, "results": [{"fn_id": "1", "status": "patch", "patches": ["bad", {"old": "Sample", "new": "Sample"}]}]}),
        json.dumps({"md_rel": "v3/f.md", "page": 1, "results": [{"fn_id": "2", "status": "replace", "full_text": "Truncated text"}]}),
      ]
    ),
    encoding="utf-8",
  )
  rep2 = apply_vlm_footnote_diffs(tmp_path / "hist2", diffs2)
  reasons = sorted(x["reason"] for x in rep2["failed_patches"])
  assert reasons == ["non_dict_patch", "suspicious_truncation"]
