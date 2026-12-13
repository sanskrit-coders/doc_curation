"""Download an archive.org item (incl. borrowed/loaned books) as a PDF.

Loaned BookReader pages cannot be fetched as plain images: the
``BookReaderImages.php`` response for a restricted item is obfuscated and
only the BookReader JS in a real browser turn it back into a page image
(it renders as a ``blob:`` URL, ~1000px wide at ``scale=2``).  So this
module drives the actual reader with Playwright, jumps leaf by leaf via
``window.br.jumpToIndex(leaf)``, and harvests every loaded
``img.BRpageimage`` (tagged ``pagediv<leaf>`` on its container) by drawing
it to a canvas and exporting JPEG -- including pre-fetched neighbours, so
most leaves are already decoded when their turn comes.

Auth: a borrowed book needs the logged-in session that borrowed it.
Cookies come from (in order) ``--cookies-file`` (Netscape format),
``--chrome-profile`` (default ``Default``; archive.org cookies extracted
from the user's own Chrome via yt-dlp's extractor, lazily imported), or an
interactive ``--login`` in a persistent Playwright profile.  Public items
need no cookies at all.

Example (the cartoon guide to chemistry, into the granthasangrahaH library):

    ~/gitland/python_venv/bin/python -m doc_curation.scraping.misc_sites.archive \\
      https://archive.org/details/cartoonguidetoch00gonirich/page/12/mode/2up \\
      --dest-pdf /media/vvasuki/vData/text/granthasangrahaH/misc-science/gonick_cartoon-guide-to-chemistry.pdf

Playwright and img2pdf/pypdf are optional extras (see extras.txt) and are
imported lazily so importing this module (and test collection) works on a
bare install.
"""

import argparse
import base64
import json
import logging
import os
import shutil
import urllib.request
from pathlib import Path

log = logging.getLogger(__name__)

# Pure helpers ported to Rust (`doc_curation._core`); Python keeps glue/fallback.
try:
  from doc_curation._core import (
    archive_identifier_from_url as _identifier_from_url,
    archive_leaf_count as _leaf_count,
    archive_normalize_expires as _normalize_expires_rs,
    archive_leaf_path as _leaf_path,
    archive_is_jpeg_file as _is_jpeg_file,
    archive_cookies_from_netscape_file as _cookies_from_netscape_file,
  )
except Exception:
  _identifier_from_url = _leaf_count = _normalize_expires_rs = _leaf_path = _is_jpeg_file = _cookies_from_netscape_file = None


_USER_AGENT = ("Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 "
               "(KHTML, like Gecko) Chrome/131.0 Safari/537.36")

# Chrome cookie expiry is microseconds since 1601-01-01; Playwright wants
# unix seconds.  Values north of 1e12 are therefore Chrome-epoch based.
_CHROME_EPOCH_OFFSET_S = 11_644_473_600


def identifier_from_url(url_or_id):
  """``https://archive.org/details/<id>/page/12/mode/2up`` -> ``<id>``; bare ids pass through."""
  if _identifier_from_url is not None:
    return _identifier_from_url(url_or_id)
  s = (url_or_id or "").strip()
  if "archive.org/details/" in s:
    s = s.split("archive.org/details/", 1)[1]
  return s.strip("/").split("/")[0].split("?")[0].split("#")[0]


def fetch_metadata(item_id):
  """GET https://archive.org/metadata/<id> (no auth needed) -> dict."""
  req = urllib.request.Request(
      f"https://archive.org/metadata/{item_id}",
      headers={"User-Agent": _USER_AGENT})
  with urllib.request.urlopen(req, timeout=60) as resp:
    return json.loads(resp.read().decode("utf-8", "replace"))


def leaf_count(metadata):
  """Number of scanned leaves (``imagecount``), or None if unknown."""
  if _leaf_count is not None:
    return _leaf_count(metadata)
  try:
    return int(metadata.get("metadata", {}).get("imagecount"))
  except (TypeError, ValueError):
    return None


def _normalize_expires(expires):
  """Cookie expiry -> unix seconds for Playwright, or None (session cookie)."""
  if _normalize_expires_rs is not None:
    return _normalize_expires_rs(expires)
  try:
    e = int(expires)
  except (TypeError, ValueError):
    return None
  if e <= 0:
    return None
  if e > 10**12:  # Chrome: microseconds since 1601-01-01
    e = e // 10**6 - _CHROME_EPOCH_OFFSET_S
  if e <= 0 or e > 4_102_444_800:  # <= 0, or past 2100-01-01: drop the field
    return None
  return e


def _playwright_cookie(name, value, domain, path="/", expires=None, secure=False):
  cookie = {"name": name, "value": value, "domain": domain, "path": path or "/"}
  exp = _normalize_expires(expires)
  if exp is not None:
    cookie["expires"] = exp
  if secure:
    cookie["secure"] = True
  return cookie


def cookies_from_netscape_file(path):
  """Parse a Netscape cookies.txt into Playwright cookie dicts."""
  if _cookies_from_netscape_file is not None:
    return _cookies_from_netscape_file(str(path))
  cookies = []
  for line in Path(path).read_text(encoding="utf-8", errors="replace").splitlines():
    http_only = line.startswith("#HttpOnly_")
    if http_only:
      line = line[len("#HttpOnly_"):]
    elif line.startswith("#") or not line.strip():
      continue
    parts = line.split("\t")
    if len(parts) < 7:
      continue
    domain, _tailmatch, cpath, secure, expires, name, value = parts[:7]
    cookies.append(_playwright_cookie(
        name, value, domain, cpath, expires, secure=secure.upper() == "TRUE"))
  return cookies


def cookies_from_chrome_profile(profile="Default", domain_suffix="archive.org"):
  """Extract archive.org cookies from the user's own Chrome profile.

  Uses yt-dlp's Chrome cookie extractor (lazy import; reads a copy of the
  locked Cookies DB and unlocks the keyring, so ``secretstorage`` must be
  importable -- same machinery as ``audio_curation.scraping.youtube``).
  Returns Playwright cookie dicts.  Values never leave this process except
  into the Playwright context created by the caller.
  """
  from yt_dlp.cookies import extract_cookies_from_browser  # lazy: optional dep

  cookies = []
  seen = set()
  for c in extract_cookies_from_browser("chrome", profile):
    if domain_suffix not in (c.domain or ""):
      continue
    key = (c.name, c.domain, c.path or "/")
    if key in seen:
      continue
    seen.add(key)
    cookies.append(_playwright_cookie(
        c.name, c.value, c.domain, c.path, c.expires, secure=bool(c.secure)))
  return cookies


def get_cookies(cookies_file=None, chrome_profile="Default"):
  """Cookies-file wins; otherwise extract from the Chrome profile (best effort)."""
  if cookies_file:
    return cookies_from_netscape_file(cookies_file)
  if chrome_profile:
    try:
      return cookies_from_chrome_profile(chrome_profile)
    except Exception as e:  # yt-dlp/secretstorage/profile missing -> public items still work
      log.warning("Could not extract cookies from Chrome profile %r (%s); "
                  "continuing without them (borrowed books will fail)", chrome_profile, e)
  return []


def leaf_path(image_dir, leaf):
  if _leaf_path is not None:
    return Path(_leaf_path(str(image_dir), int(leaf)))
  return Path(image_dir) / f"{leaf:04d}.jpg"


def is_jpeg_file(path):
  if _is_jpeg_file is not None:
    return _is_jpeg_file(str(path))
  try:
    with open(path, "rb") as fh:
      return fh.read(2) == b"\xff\xd8"
  except OSError:
    return False


# Runs in the reader page: export every loaded page image via canvas.
# (The blob: URLs the reader creates are not fetch()-able from the page,
# but the decoded <img> pixels are canvas-readable.)
_HARVEST_JS = """(quality) => {
  const out = [];
  for (const im of document.images) {
    if (!im.classList.contains('BRpageimage') || !im.complete || im.naturalWidth <= 0) continue;
    const m = (im.parentElement?.className || '').match(/pagediv(\\d+)/);
    if (!m) continue;
    const cv = document.createElement('canvas');
    cv.width = im.naturalWidth; cv.height = im.naturalHeight;
    cv.getContext('2d').drawImage(im, 0, 0);
    out.push({leaf: parseInt(m[1], 10), data_url: cv.toDataURL('image/jpeg', quality)});
  }
  return out;
}"""

_LEAF_READY_JS = """(leaf) => {
  const im = document.querySelector('.BRpageimage');
  return [...document.images].some(i =>
    i.classList.contains('BRpageimage') && i.complete && i.naturalWidth > 0 &&
    (i.parentElement?.className || '').includes('pagediv' + leaf));
}"""


def _save_harvested(page, image_dir, leaves_wanted, quality):
  """Canvas-export all currently-loaded page images; save wanted leaves. Returns count saved."""
  saved = 0
  for item in page.evaluate(_HARVEST_JS, quality):
    leaf = item["leaf"]
    if leaf not in leaves_wanted:
      continue
    dest = leaf_path(image_dir, leaf)
    if is_jpeg_file(dest):
      continue
    data_url = item["data_url"]
    payload = base64.b64decode(data_url.split(",", 1)[1])
    if not payload.startswith(b"\xff\xd8"):
      log.warning("leaf %d: canvas export is not JPEG, skipping", leaf)
      continue
    tmp = dest.with_suffix(".tmp.jpg")
    tmp.write_bytes(payload)
    tmp.replace(dest)
    saved += 1
  return saved


def download_images(url_or_id, dest_dir, *, start_leaf=0, end_leaf=None, quality=0.85,
                    cookies=None, cookies_file=None, chrome_profile="Default",
                    headless=True, login=False, profile_dir=None,
                    viewport=(1600, 1100), timeout_ms=45_000):
  """Playwright-download leaves [start_leaf, end_leaf) of the item into dest_dir as %04d.jpg.

  Resumes: leaves already present as valid JPEGs are skipped.  Returns the
  list of leaf numbers still missing (empty on success).
  """
  from playwright.sync_api import sync_playwright  # lazy: optional dep

  item_id = identifier_from_url(url_or_id)
  metadata = fetch_metadata(item_id)
  total = leaf_count(metadata)
  if end_leaf is None:
    end_leaf = total
  if total is None or end_leaf is None:
    raise RuntimeError(f"Could not determine leaf count for {item_id} from metadata")
  dest_dir = Path(dest_dir)
  dest_dir.mkdir(parents=True, exist_ok=True)
  wanted = set(range(start_leaf, end_leaf))
  if cookies is None:
    cookies = [] if login else get_cookies(cookies_file, chrome_profile)
  log.info("%s: %d leaves (%d..%d), %d cookies, quality=%s", item_id, total,
           start_leaf, end_leaf - 1, len(cookies), quality)

  def missing():
    return sorted(leaf for leaf in wanted if not is_jpeg_file(leaf_path(dest_dir, leaf)))

  # The metadata imagecount counts every scanned leaf, but the reader book
  # can be shorter (e.g. trailing scan extras past the back cover are not
  # in br.data, and jumpToIndex() wraps around past the last leaf).
  # br.data is the array of spreads; flattening it gives the reader's
  # true leaf count, which clamps the default end_leaf below.

  with sync_playwright() as pw:
    if login:
      # Persistent profile the user logs into once (headed); reused afterwards.
      profile_dir = profile_dir or os.path.expanduser(
          "~/.local/share/doc_curation/archive.org-profile")
      context = pw.chromium.launch_persistent_context(
          profile_dir, headless=False,
          user_agent=_USER_AGENT, viewport={"width": viewport[0], "height": viewport[1]})
    else:
      browser = pw.chromium.launch(headless=headless, args=["--no-sandbox"])
      context = browser.new_context(
          user_agent=_USER_AGENT, viewport={"width": viewport[0], "height": viewport[1]})
      if cookies:
        context.add_cookies(cookies)
    try:
      page = context.new_page()
      if login:
        page.goto("https://archive.org/account/login", wait_until="domcontentloaded")
        input("Log in to archive.org in the opened window, then press Enter here...")
      page.goto(f"https://archive.org/details/{item_id}/page/0/mode/1up",
                wait_until="domcontentloaded", timeout=timeout_ms * 2)
      try:
        page.wait_for_function(
            "() => !!(window.br && window.br.jumpToIndex)", timeout=timeout_ms * 2)
        # jumpToIndex exists before the reader is actually usable; wait for
        # a decoded page image so the first jump lands on a live reader.
        page.wait_for_function(
            "() => [...document.images].some(i => i.classList.contains('BRpageimage')"
            " && i.complete && i.naturalWidth > 0)",
            timeout=timeout_ms * 2)
      except Exception as e:
        raise RuntimeError(
            f"BookReader did not initialise for {item_id} ({e}). For a borrowed "
            "book, re-export fresh cookies (--cookies-file / --chrome-profile) "
            "or use --login once; check the loan is still active.") from e

      # Clamp to the reader's own leaf count (see note at missing()):
      # jumpToIndex() wraps past the last leaf, so an imagecount-based
      # range would spin forever on leaves the reader does not have.
      reader_total = page.evaluate(
          "() => Array.isArray(window.br?.data)"
          " ? window.br.data.reduce((n, s) => n + s.length, 0) : null")
      if reader_total and end_leaf is not None and end_leaf > reader_total:
        log.warning("end_leaf=%d exceeds reader leaf count %d (metadata imagecount=%s); clamping",
                    end_leaf, reader_total, total)
        wanted.intersection_update(range(reader_total))
      elif reader_total and end_leaf is None:
        wanted.intersection_update(range(reader_total))

      def jump_to_leaf(leaf):
        for attempt in range(3):
          try:
            page.evaluate("(l) => window.br.jumpToIndex(l)", leaf)
            return
          except Exception as e:
            if attempt == 2:
              raise RuntimeError(f"jumpToIndex({leaf}) failed: {e}") from e
            log.warning("jumpToIndex(%d) attempt %d failed (%s); retrying", leaf, attempt + 1, e)
            page.wait_for_timeout(1000)

      for leaf in sorted(wanted):
        if is_jpeg_file(leaf_path(dest_dir, leaf)):
          continue
        jump_to_leaf(leaf)
        try:
          page.wait_for_function(_LEAF_READY_JS, arg=leaf, timeout=timeout_ms)
        except Exception:
          log.warning("leaf %d not ready after jump, retrying once", leaf)
          jump_to_leaf(leaf)
          try:
            page.wait_for_function(_LEAF_READY_JS, arg=leaf, timeout=timeout_ms)
          except Exception as e:
            # Don't abort a 260-leaf run for one leaf: it stays missing,
            # is reported at the end, and a rerun resumes around it.
            log.error("leaf %d still not ready (%s); continuing, will report missing", leaf, e)
            continue
        got = _save_harvested(page, dest_dir, wanted, quality)
        left = len(missing())
        if leaf % 10 == 0 or got:
          log.info("leaf %d: +%d harvested (incl. prefetch), %d still missing",
                   leaf, got, left)
      # Final sweep: jumps may have left neighbours loaded but unharvested.
      if missing():
        _save_harvested(page, dest_dir, wanted, quality)
    finally:
      context.close()

  left = missing()
  if left:
    log.warning("Finished with %d missing leaves: %s...", len(left), left[:20])
  return left


def make_pdf(image_dir, pdf_path, *, metadata=None, start_leaf=0, end_leaf=None):
  """Assemble %04d.jpg leaves into pdf_path with img2pdf (+ pypdf metadata if available)."""
  import img2pdf  # lazy: optional dep (extras.txt)

  image_dir = Path(image_dir)
  files = sorted(image_dir.glob("*.jpg"))
  if end_leaf is not None:
    files = [f for f in files if start_leaf <= int(f.stem) < end_leaf]
  if not files:
    raise RuntimeError(f"No page JPEGs in {image_dir}")
  leaves = [int(f.stem) for f in files]
  expected = list(range(leaves[0], leaves[-1] + 1))
  if leaves != expected:
    raise RuntimeError(f"Missing leaves in {image_dir}: "
                       f"{sorted(set(expected) - set(leaves))[:20]}")
  pdf_path = Path(pdf_path)
  pdf_path.parent.mkdir(parents=True, exist_ok=True)
  tmp = pdf_path.with_suffix(".tmp.pdf")
  with open(tmp, "wb") as out:
    out.write(img2pdf.convert([str(f) for f in files]))

  # Stamp title/author/subject when pypdf is available; else keep raw img2pdf output.
  try:
    from pypdf import PdfReader, PdfWriter  # lazy: optional dep
    md = (metadata or {}).get("metadata", {})
    creators = md.get("creator") or []
    if isinstance(creators, str):
      creators = [creators]
    info = {
        "/Title": md.get("title", pdf_path.stem),
        "/Author": "; ".join(creators),
        "/Subject": f"archive.org:{md.get('identifier', '')} covers:{md.get('description', '')}",
        "/Keywords": ", ".join(md.get("subject") or []),
    }
    writer = PdfWriter()
    writer.append(PdfReader(str(tmp)))
    writer.add_metadata(info)
    with open(pdf_path, "wb") as out:
      writer.write(out)
    tmp.unlink()
  except ImportError:
    tmp.replace(pdf_path)
  return pdf_path


def get_pdf(url_or_id, dest_path, *, keep_images=False, **download_kwargs):
  """Download the item and assemble dest_path (PDF). Images live in <stem>_images/ beside it."""
  dest_path = Path(dest_path)
  image_dir = dest_path.parent / f"{dest_path.stem}_images"
  item_id = identifier_from_url(url_or_id)
  metadata = fetch_metadata(item_id)
  # No end_leaf default here: download_images clamps to the reader's own
  # leaf count, which can be less than the metadata imagecount.
  missing = download_images(url_or_id, image_dir, **download_kwargs)
  if missing:
    raise RuntimeError(f"{len(missing)} leaves missing for {item_id}; "
                       f"images kept in {image_dir} for resume")
  pdf = make_pdf(image_dir, dest_path, metadata=metadata,
                 start_leaf=download_kwargs.get("start_leaf", 0),
                 end_leaf=download_kwargs.get("end_leaf"))
  if not keep_images:
    shutil.rmtree(image_dir, ignore_errors=True)
  log.info("Wrote %s (%s)", pdf, f"{pdf.stat().st_size / 1e6:.1f} MB")
  return pdf


def main(argv=None):
  parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
  parser.add_argument("url_or_id", help="archive.org details URL or bare identifier")
  parser.add_argument("--dest-pdf", required=True,
                      help="output PDF path (e.g. under .../granthasangrahaH/...)")
  parser.add_argument("--start-leaf", type=int, default=0)
  parser.add_argument("--end-leaf", type=int, default=None, help="exclusive; default: all leaves")
  parser.add_argument("--quality", type=float, default=0.85, help="canvas JPEG quality 0..1")
  parser.add_argument("--cookies-file", help="Netscape cookies.txt for archive.org")
  parser.add_argument("--chrome-profile", default="Default",
                      help="Chrome profile to extract cookies from ('' to disable)")
  parser.add_argument("--headed", action="store_true", help="show the browser window")
  parser.add_argument("--login", action="store_true",
                      help="headed persistent-profile login (for borrowed books)")
  parser.add_argument("--keep-images", action="store_true",
                      help="keep the per-leaf JPEGs next to the PDF")
  parser.add_argument("--dry-run", action="store_true", help="print metadata/plan and exit")
  args = parser.parse_args(argv)

  logging.basicConfig(level=logging.INFO,
                      format="%(levelname)s:%(asctime)s:%(module)s:%(lineno)d %(message)s")
  item_id = identifier_from_url(args.url_or_id)
  metadata = fetch_metadata(item_id)
  md = metadata.get("metadata", {})
  print(f"{item_id}: {md.get('title')} by {md.get('creator')} "
        f"({md.get('date')}), leaves={leaf_count(metadata)}, "
        f"access-restricted={md.get('access-restricted-item')}")
  if args.dry_run:
    return 0
  get_pdf(args.url_or_id, args.dest_pdf, keep_images=args.keep_images,
          start_leaf=args.start_leaf, end_leaf=args.end_leaf, quality=args.quality,
          cookies_file=args.cookies_file, chrome_profile=args.chrome_profile or None,
          headless=not (args.headed or args.login), login=args.login)
  return 0


if __name__ == "__main__":
  raise SystemExit(main())
