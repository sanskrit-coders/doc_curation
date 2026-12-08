#!/usr/bin/env python3
"""Verify doc_curation packaging and tests in a clean CI-like venv.

Builds a wheel, installs it into an isolated venv without editable sister-repo
checkouts or extras.txt packages, verifies wheel imports/assets from outside the
repository checkout, and runs pytest with only the CI test-only dependencies.
"""
from __future__ import annotations

import argparse
import json
import os
import pathlib
import re
import shutil
import subprocess
import sys
import tempfile
import urllib.request

REPO_ROOT = pathlib.Path(__file__).resolve().parent.parent
SISTER_PACKAGES = ("curation_utils", "md_curation", "indic_transliteration", "chandas")

WHEEL_VERIFY_SCRIPT = """
import importlib, pathlib, pkgutil, doc_curation
doc_curation.configuration = {}
pkg_dir = pathlib.Path(doc_curation.__file__).resolve().parent
assert "site-packages" in str(pkg_dir), f"Expected site-packages, got {pkg_dir}"
for rel in (
    "data/book_data/vedaH/vAjasaneyi/mAdhyandina/shatapatha.json",
    "data/book_data/vedaH/taittirIya/bhAShya/bhaTTa-bhAskara/saMhitA.json",
    "data/ocr_typos/sa/iast/manual.tsv",
    "ebook/epub_style.css",
    "ebook/pdf_book/data/template.tex",
    "llm/translation_matcher_prompt.md",
    "llm/configurer/data/opencode/skills/review/SKILL.md",
    "llm/proofreader/data/vocabulary/padas.trie",
):
    assert (pkg_dir / rel).is_file(), f"Missing wheel asset: {rel}"
skip = {
    "doc_curation.mail_stream.google_groups",
    "doc_curation.scraping.misc_sites.pandanus",
    "doc_curation.scraping.misc_sites.satsangadhaaraa",
    "doc_curation.scraping.wikisource.item_dumpers",
}
count = 0
for info in pkgutil.walk_packages(doc_curation.__path__, doc_curation.__name__ + "."):
    if ".contrib." in info.name or info.name in skip or info.name.endswith(".svg-objects-export"):
        continue
    importlib.import_module(info.name)
    count += 1
print(f"Verified bare wheel install ({count} modules) at {pkg_dir}")
"""


def _run(cmd: list[str], cwd: pathlib.Path = REPO_ROOT, env: dict[str, str] | None = None) -> None:
    print("+", " ".join(cmd), flush=True)
    subprocess.run(cmd, cwd=str(cwd), env=env, check=True)


def check_sister_repos() -> list[str]:
    """Warn about editable sister repos whose local checkout differs from PyPI."""
    warnings_out = []
    for pkg in SISTER_PACKAGES:
        try:
            mod = __import__(pkg)
            mod_path = pathlib.Path(mod.__file__).resolve()
        except Exception as exc:
            warnings_out.append(f"{pkg}: could not inspect active import ({exc})")
            continue
        if "site-packages" in mod_path.parts:
            continue
        repo_dir = mod_path.parent.parent
        setup_py = repo_dir / "setup.py"
        local_ver = None
        if setup_py.is_file():
            m = re.search(r"version\s*=\s*['\"]([^'\"]+)['\"]", setup_py.read_text(encoding="utf-8"))
            if m:
                local_ver = m.group(1)
        try:
            with urllib.request.urlopen(f"https://pypi.org/pypi/{pkg.replace('_', '-')}/json", timeout=5) as resp:
                pypi_ver = json.loads(resp.read())["info"]["version"]
        except Exception as exc:
            pypi_ver = f"<unreachable: {exc}>"
        git_dirty = ""
        if (repo_dir / ".git").exists():
            st = subprocess.run(
                ["git", "status", "-sb"],
                cwd=str(repo_dir),
                capture_output=True,
                text=True,
            )
            lines = [l for l in st.stdout.splitlines() if l.strip()]
            if len(lines) > 1 or (lines and "ahead" in lines[0]):
                git_dirty = f" (git: {'; '.join(lines[:3])})"
        if local_ver != pypi_ver or git_dirty:
            warnings_out.append(f"{pkg}: editable={repo_dir}, setup.py={local_ver}, PyPI={pypi_ver}{git_dirty}")
    return warnings_out


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--venv-dir", type=pathlib.Path, default=None,
                        help="Optional path to create/reuse an isolated venv (deleted if omitted).")
    parser.add_argument("--skip-sister-check", action="store_true",
                        help="Skip checking editable sister packages against PyPI.")
    parser.add_argument("--skip-full-pytest", action="store_true",
                        help="Only verify lint, wheel build, bare imports, and bare pytest subset.")
    parser.add_argument("--chandas-from-pypi", action="store_true",
                        help="Install chandas from PyPI instead of GitHub master.")
    args = parser.parse_args()

    ruff = shutil.which("ruff")
    if ruff:
        _run([ruff, "check", "--select", "E9,F63,F7,F82", "doc_curation", "tests"])
    else:
        print("Note: ruff not found on PATH; skipping lint step.")

    if not args.skip_sister_check:
        sister_warnings = check_sister_repos()
        for w in sister_warnings:
            print(f"WARNING [sister-repo]: {w}")

    clean_env = {k: v for k, v in os.environ.items() if k != "PYTHONPATH"}
    tmp_ctx = tempfile.TemporaryDirectory(prefix="doc_curation_ci_") if args.venv_dir is None else None
    try:
        work_dir = pathlib.Path(tmp_ctx.name) if tmp_ctx else args.venv_dir.resolve()
        work_dir.mkdir(parents=True, exist_ok=True)
        wheel_dir = work_dir / "wheels"
        wheel_dir.mkdir(exist_ok=True)
        venv_dir = work_dir / "venv"

        # Setuptools reuses build/lib across runs and can re-bundle deleted/moved files.
        shutil.rmtree(REPO_ROOT / "build", ignore_errors=True)
        _run([sys.executable, "-m", "pip", "wheel", "--no-deps", "--no-build-isolation", "-w", str(wheel_dir), "."], env=clean_env)
        wheel_path = next(wheel_dir.glob("doc_curation-*.whl"))

        if not (venv_dir / "bin" / "python").exists():
            _run([sys.executable, "-m", "venv", str(venv_dir)], env=clean_env)
        vpy = str(venv_dir / "bin" / "python")

        _run([vpy, "-m", "pip", "install", "--upgrade", "pip"], env=clean_env)
        _run([vpy, "-m", "pip", "install", str(wheel_path), "pytest"], env=clean_env)
        _run([vpy, "-c", WHEEL_VERIFY_SCRIPT], cwd=pathlib.Path("/tmp"), env=clean_env)
        _run([
            vpy, "-m", "pytest",
            "tests/text_data_test.py",
            "tests/gemini_rotator_test.py",
            "tests/optional_deps_test.py",
            "-k", "not pytest_collection",
        ], env=clean_env)

        if not args.skip_full_pytest:
            chandas_spec = "chandas" if args.chandas_from_pypi else "chandas @ git+https://github.com/sanskrit-coders/chandas.git"
            _run([vpy, "-m", "pip", "install", "lxml", "selenium", "google-genai", "scipy", chandas_spec], env=clean_env)
            _run([vpy, "-m", "pytest"], env=clean_env)
    finally:
        if tmp_ctx is not None:
            tmp_ctx.cleanup()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
