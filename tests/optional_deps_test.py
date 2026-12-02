"""Optional (extras-only) deps and packaging integrity checks.

CI installs ``pip install .`` plus a few test-only packages (see the pytest
step in pythonpackage.yml), so every library module under ``doc_curation`` must
import without the heavy PDF/scraping/LLM/CV packages below, and test
collection must succeed without local-only data or unguarded optional imports.
"""
import ast
import importlib.util
import subprocess
import sys
import warnings
from pathlib import Path

import pytest

# Extras-only and local-only packages (absent after a bare `pip install .`):
# importing any doc_curation module must not require them at module load time.
BLOCKED_TOP_LEVELS = [
  "pypdf",
  "scipy",
  "pymupdf",
  "fitz",
  "pikepdf",
  "img2pdf",
  "pdf2image",
  "rarfile",
  "fpdf",
  "reportlab",
  "feedparser",
  "trafilatura",
  "googleapiclient",
  "google_auth_oauthlib",
  "google.cloud",
  "google.genai",
  "kraken",
  "aksharamukha",
  "nltk",
  "translators",
  "anthropic",
  "metaai_api",
  "fontTools",
  "lxml",
  "chandas",
  "vidyut",
  "onnxruntime",
  "torch",
  "transformers",
  "cv2",
  "pymupdf4llm",
  "pyppeteer",
  "sanskrit_data",
  "curation_utils.google.drive",
  "curation_utils.google.gmail",
]

# Test-only deps explicitly installed in pythonpackage.yml's pytest step.
CI_TEST_ONLY_DEPS = {"lxml", "scipy", "chandas"}

# Legacy scraper scripts that open a Selenium browser at module import time
# (tested via factory mocks in mail_stream_dumper_test / google_groups_test).
LEGACY_BROWSER_LAUNCHERS = {
  "doc_curation.mail_stream.google_groups",
  "doc_curation.scraping.misc_sites.pandanus",
  "doc_curation.scraping.misc_sites.satsangadhaaraa",
  "doc_curation.scraping.wikisource.item_dumpers",
}

# Key modules historically prone to import-time regressions; guaranteed to be
# included in the full package discovery sweep below.
IMPORTS_MUST_WORK = [
  "doc_curation.remote_jobs",
  "doc_curation.pdf",
  "doc_curation.pdf.drive_ocr",
  "doc_curation.pdf.ocr.kaggle_common",
  "doc_curation.pdf.ocr.qwen_vl",
  "doc_curation.pdf.ocr.sansar_ocr",
  "doc_curation.ebook",
  "doc_curation.ebook.calibre_helper",
  "doc_curation.ebook.epub",
  "doc_curation.ebook.pdf_book",
  "doc_curation.ebook.pdf_book.pdf_maker",
  "doc_curation.ebook.pdf_book.booklet_maker",
  "doc_curation.blog",
  "doc_curation.blog.rss",
  "doc_curation.scraping.misc_sites.sambhashana_sandesha",
  "doc_curation.md.content_processor.commentary.sutra_aligner",
  "doc_curation.llm.gemini",
  "doc_curation.llm.claude",
  "doc_curation.llm.opencode",
  "doc_curation.mail_stream.reconciler",
  "doc_curation.sanskrit.hyphenator.token_map",
]

_BLOCKER_PREAMBLE = """
import sys

blocked = %r

class _Blocker:
  def find_spec(self, name, path=None, target=None):
    for b in blocked:
      if name == b or name.startswith(b + "."):
        raise ModuleNotFoundError("No module named %%r (blocked for test)" %% name)
    return None

sys.meta_path.insert(0, _Blocker())
"""


def _discover_doc_curation_modules(repo_root: Path) -> list[str]:
  modules = []
  for py in sorted((repo_root / "doc_curation").rglob("*.py")):
    if "contrib" in py.parts or py.name.startswith("svg-"):
      continue
    rel = py.relative_to(repo_root)
    parts = list(rel.with_suffix("").parts)
    if parts[-1] == "__init__":
      parts = parts[:-1]
    mod = ".".join(parts)
    if mod not in LEGACY_BROWSER_LAUNCHERS:
      modules.append(mod)
  return modules


def test_imports_work_without_optional_deps():
  repo_root = Path(__file__).resolve().parent.parent
  modules = _discover_doc_curation_modules(repo_root)
  missing_from_discovery = sorted(set(IMPORTS_MUST_WORK) - set(modules))
  assert not missing_from_discovery, f"Expected modules not discovered: {missing_from_discovery}"

  child_script = (
    _BLOCKER_PREAMBLE % (BLOCKED_TOP_LEVELS,)
    + """
import importlib
import doc_curation
doc_curation.configuration = {}
for mod in %r:
  importlib.import_module(mod)
leaked = sorted(m for m in sys.modules if any(m == b or m.startswith(b + ".") for b in blocked))
assert not leaked, "blocked modules got imported: %%s" %% leaked
print("imports ok without extras:", len(%r))
"""
    % (modules, modules)
  )
  proc = subprocess.run(
    [sys.executable, "-c", child_script],
    cwd=str(repo_root),
    capture_output=True,
    text=True,
    timeout=300,
  )
  assert proc.returncode == 0, "stdout:\n%s\nstderr:\n%s" % (proc.stdout, proc.stderr)
  assert "imports ok without extras" in proc.stdout


def test_pytest_collection_without_optional_deps():
  if importlib.util.find_spec("chandas") is None:
    pytest.skip("requires CI test-only deps (chandas) installed")
  repo_root = Path(__file__).resolve().parent.parent
  blocked_for_collection = [m for m in BLOCKED_TOP_LEVELS if m not in CI_TEST_ONLY_DEPS]
  child_script = (
    _BLOCKER_PREAMBLE % (blocked_for_collection,)
    + """
import pytest
raise SystemExit(pytest.main(["--collect-only", "-q"]))
"""
  )
  proc = subprocess.run(
    [sys.executable, "-c", child_script],
    cwd=str(repo_root),
    capture_output=True,
    text=True,
    timeout=120,
  )
  assert proc.returncode == 0, "stdout:\n%s\nstderr:\n%s" % (proc.stdout, proc.stderr)


def test_package_structure_and_syntax():
  repo_root = Path(__file__).resolve().parent.parent
  skip_dir_parts = {"contrib", "data", "tei_xsl", "__pycache__"}

  missing_inits = []
  for pkg_root_name in ("doc_curation", "doc_curation_projects"):
    pkg_root = repo_root / pkg_root_name
    for py in sorted(pkg_root.rglob("*.py")):
      rel_parts = py.relative_to(repo_root).parts
      if any(part in skip_dir_parts for part in rel_parts):
        continue
      cur = py.parent
      while cur != repo_root:
        if not (cur / "__init__.py").exists():
          missing_inits.append((str(py.relative_to(repo_root)), str(cur.relative_to(repo_root))))
          break
        cur = cur.parent
  assert not missing_inits, f"Directories missing __init__.py (excluded by find_packages): {missing_inits}"

  syntax_errors = []
  with warnings.catch_warnings():
    warnings.simplefilter("ignore", SyntaxWarning)
    for root_name in ("doc_curation", "tests"):
      for py in sorted((repo_root / root_name).rglob("*.py")):
        try:
          ast.parse(py.read_text(encoding="utf-8"), filename=str(py))
        except SyntaxError as exc:
          syntax_errors.append(f"{py.relative_to(repo_root)}: {exc}")
  assert not syntax_errors, "Syntax errors:\n" + "\n".join(syntax_errors)


def test_setup_package_data_covers_runtime_assets():
  repo_root = Path(__file__).resolve().parent.parent
  setup_text = (repo_root / "setup.py").read_text(encoding="utf-8")
  # Parse package_data dict literal from setup.py AST without executing setup().
  tree = ast.parse(setup_text, filename="setup.py")
  package_data = None
  for node in ast.walk(tree):
    if isinstance(node, ast.Call) and getattr(node.func, "id", None) == "setup":
      for kw in node.keywords:
        if kw.arg == "package_data":
          package_data = ast.literal_eval(kw.value)
  assert package_data is not None, "setup.py missing package_data"

  matched_files = set()
  for pkg_name, globs in package_data.items():
    pkg_dir = repo_root / pkg_name.replace(".", "/")
    assert pkg_dir.is_dir(), f"Missing package directory for package_data: {pkg_name}"
    for pattern in globs:
      hits = [p for p in pkg_dir.glob(pattern) if p.is_file()]
      assert hits, f"package_data glob matched no files: {pkg_name}: {pattern}"
      for hit in hits:
        matched_files.add(str(hit.relative_to(repo_root)))

  required_assets = [
    "doc_curation/data/book_data/vedaH/vAjasaneyi/mAdhyandina/shatapatha.json",
    "doc_curation/data/book_data/vedaH/taittirIya/bhAShya/bhaTTa-bhAskara/saMhitA.json",
    "doc_curation/data/ocr_typos/sa/iast/manual.tsv",
    "doc_curation/ebook/epub_style.css",
    "doc_curation/ebook/pdf_book/data/template.tex",
    "doc_curation/llm/translation_matcher_prompt.md",
    "doc_curation/llm/configurer/data/opencode/AGENTS.md",
    "doc_curation/llm/configurer/data/opencode/skills/review/SKILL.md",
    "doc_curation/llm/proofreader/data/vocabulary/padas.trie",
  ]
  missing = [a for a in required_assets if a not in matched_files]
  assert not missing, f"Runtime assets missing from setup.py package_data: {missing}"

  heavy = [f for f in matched_files if f.endswith((".safetensors", ".onnx"))]
  assert not heavy, f"Untracked local model weights must not be packaged: {heavy}"


def test_ci_installs_test_only_deps():
  # The mail_stream tests import selenium and lxml directly, ks_ms/paippalada
  # tests import chandas, and the sutra_aligner / vedic_accent_cv tests import
  # scipy, but those stay out of requirements.txt (extras only); the CI pytest
  # step must install them explicitly instead of relying on transitive deps.
  workflow = Path(__file__).resolve().parent.parent / ".github/workflows/pythonpackage.yml"
  text = workflow.read_text(encoding="utf-8")
  assert "ruff check" in text
  assert "working-directory: /tmp" in text
  test_step = text.split("Test with pytest", 1)[1]
  assert (
    "selenium" in test_step
    and "lxml" in test_step
    and "google-genai" in test_step
    and "scipy" in test_step
    and "chandas" in test_step
  )
