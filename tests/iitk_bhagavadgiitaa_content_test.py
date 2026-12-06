"""Unit tests for :mod:`doc_curation_projects.sites.iitk.bhagavadgiitaa.content`."""

import os
import re

from doc_curation.md.content_processor import include as include_helper
from doc_curation.md.file import MdFile
from doc_curation_projects.sites.iitk.bhagavadgiitaa import content as gita_content


def test_make_content_files_includes_gaudiya_and_anyah_after_vallabha(tmp_path, monkeypatch):
  base_dir = tmp_path / "sarva-prastutiH"
  ch_dir = base_dir / "01"
  ch_dir.mkdir(parents=True)
  md_path = ch_dir / "01.md"
  md_path.write_text('+++\ntitle = "01"\n+++\n', encoding="utf-8")

  md_obj = MdFile(file_path=str(md_path))
  monkeypatch.setattr(
    gita_content.doc_curation.md.library,
    "get_md_files_from_path",
    lambda dir_path, file_pattern="**/*.md": [md_obj],
  )
  monkeypatch.setattr(os.path, "exists", lambda _p: True)
  monkeypatch.setattr(include_helper, "prefill_includes", lambda dir_path: None)

  gita_content.make_content_files(base_dir=str(base_dir))
  result = md_path.read_text(encoding="utf-8")
  titles = re.findall(r'title="([^"]+)"', result)
  assert titles == [
    "विश्वास-प्रस्तुतिः",
    "मूलम्",
    "रामानुजः",
    "शङ्करः",
    "मध्वः",
    "अभिनव-गुप्तः",
    "वल्लभः",
    "गौडीयम्",
    "अन्याः टीकाः",
    "English",
    "हिन्दी",
  ]
  assert "/saMskRtam/gauDIyam/01/01.md" in result
  assert "/saMskRtam/anyAH_TIkAH/01/01.md" in result
  assert "shrIdhara-svAmI" not in result
