"""Utilities for vishvAsa Hugo sites.

Subpackages:
- :mod:`catalog` – source-to-site-page catalog key normalization, Apps Script /
  Sheets client (:mod:`appscript_client`), sheet inspector (:mod:`check_sheet`),
  and local PDF library matcher (:mod:`vv_pdf_library`).
"""

import os

from doc_curation._core import md_to_site_path as _md_to_site_path

VISHVASA_DIR = os.path.expanduser("~/gitland/vishvAsa")
SITE_BASE = "https://vishvasa.github.io/"


def md_to_site_path(md_path, site_base=SITE_BASE):
  """Convert a vishvAsa MD path (relative to ~/gitland/vishvAsa/) to a Hugo site URL.

  Example:
      AgamaH_vaiShNavaH/content/vaikhAnasaH/AgamaH/atri-saMhitA/samUrtArchanAdhikaraNam.md
      -> https://vishvasa.github.io/AgamaH_vaiShNavaH/vaikhAnasaH/AgamaH/atri-saMhitA/samUrtArchanAdhikaraNam/
  _index.md / index.md -> directory URL.
  """
  return _md_to_site_path(md_path or "", site_base)


from . import catalog  # noqa: F401, E402
