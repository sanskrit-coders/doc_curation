"""Source-to-site-page catalog tooling for vishvAsa Hugo sites."""

from doc_curation import _core

VV_PDFS_PREFIX = "vv-pdfs:"
UT_DHARMA_PREFIX = "ut-dharma:"
MUKTABODHA_PREFIX = "muktabodha:"
INDIKE_PREFIX = "indike:"
ADVAITA_SHARADA_PREFIX = "advaitasharada:"


def get_catalog_source_path(source_path):
  """Normalize a source location to its catalog `source_path` key (Rust-backed)."""
  return _core.catalog_get_source_path(source_path or "")


from . import tsv_store  # noqa: F401, E402
from . import appscript_client  # noqa: F401, E402
from . import vv_pdf_library  # noqa: F401, E402
