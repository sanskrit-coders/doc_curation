"""Download PDFs shared via Google Drive "view-only" links.

For shares where the owner disabled downloading, the direct
``uc?export=download`` endpoint answers::

    Sorry, the owner hasn't given you permission to download this file.

but the in-browser preview still renders every page as an image. This module
replays the preview protocol with plain HTTP (no browser needed):

1. ``GET /file/d/<id>/view`` -- extract the ``viewer/upload?ds=...`` URL and title.
2. ``GET viewer/upload?ds=...`` -- JSON with per-session ``img``/``meta`` URL templates.
3. ``GET viewer/meta?id=<session>`` -- JSON with the page count.
4. ``GET viewer/img?id=<session>&page=N&w=<width>`` -- PNG of each page.
5. Assemble the page PNGs into one PDF (``img2pdf`` if installed, else Pillow).

If direct download is allowed, step 0 just saves the original PDF instead, so
the same function works for both kinds of shares.

Example:
    from doc_curation.pdf.drive_viewonly import download_drive_pdf

    download_drive_pdf(
        "https://drive.google.com/file/d/19S4hq_Qz_UqDbgmf2gN9IcE2pfIfrs2I/view",
        output_path="reply.pdf",
        width=1600,
    )
"""

import concurrent.futures
import io
import json
import logging
import re
import time
from pathlib import Path

import requests

VIEW_URL = "https://drive.google.com/file/d/{file_id}/view"
DIRECT_URL = "https://drive.google.com/uc?id={file_id}&export=download"
VIEWER_BASE = "https://drive.google.com/viewer/"

# In the view-page HTML the upload URL appears with \u003d escapes:
#   https://drive.google.com/viewer/upload?ds\u003dAPznz...%3D\u0026ck\u003d...
UPLOAD_RE = re.compile(
    r"https://drive\.google\.com/viewer/upload\?ds(?:\\u003d|=)"
    r"([A-Za-z0-9_\-%]+)"
)
TITLE_RE = re.compile(r'<meta property="og:title" content="([^"]+)"')
ID_IN_URL_RES = [
    re.compile(r"/file/d/([A-Za-z0-9_-]+)"),
    re.compile(r"[?&]id=([A-Za-z0-9_-]+)"),
]
BARE_ID_RE = re.compile(r"^[A-Za-z0-9_-]{10,}$")
JSON_PREFIX = ")]}'\n"
PNG_MAGIC = b"\x89PNG\r\n\x1a\n"

_TIMEOUT = (10, 60)


class DriveViewOnlyError(RuntimeError):
    """Raised when a view-only Drive PDF cannot be downloaded."""


def extract_file_id(share_url_or_id):
    """Return the Drive file id from a share URL or a bare id."""
    text = share_url_or_id.strip()
    for pattern in ID_IN_URL_RES:
        match = pattern.search(text)
        if match:
            return match.group(1)
    if BARE_ID_RE.match(text):
        return text
    raise DriveViewOnlyError(f"Could not find a Drive file id in: {share_url_or_id!r}")


def _strip_json_prefix(text, what):
    if not text.startswith(JSON_PREFIX):
        raise DriveViewOnlyError(f"Unexpected {what} response: {text[:120]!r}")
    return json.loads(text[len(JSON_PREFIX):])


def _new_session():
    session = requests.Session()
    session.headers.update({
        "User-Agent": "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 "
                      "(KHTML, like Gecko) Chrome/120.0 Safari/537.36",
    })
    return session


def _try_direct_download(session, file_id, output_path):
    """Save the original PDF when downloading is allowed, else return None."""
    response = session.get(DIRECT_URL.format(file_id=file_id), timeout=_TIMEOUT)
    content_type = response.headers.get("Content-Type", "")
    if "application/pdf" in content_type and response.content.startswith(b"%PDF"):
        disposition = response.headers.get("Content-Disposition", "")
        filename_match = re.search(r"filename\*=UTF-8''([^;]+)|filename=\"?([^;\"]+)\"?", disposition)
        if filename_match and output_path.name == f"{file_id}.pdf":
            output_path = output_path.with_name(filename_match.group(1) or filename_match.group(2))
        output_path.parent.mkdir(parents=True, exist_ok=True)
        output_path.write_bytes(response.content)
        logging.info("Direct download worked, saved original PDF (%d bytes).",
                     len(response.content))
        return output_path
    logging.info("Direct download blocked (%s), falling back to viewer images.",
                 content_type)
    return None


def _get_viewer_session(session, file_id):
    """Return (title, img_url_template, page_count) for a view-only file."""
    html = session.get(VIEW_URL.format(file_id=file_id), timeout=_TIMEOUT).text
    match = UPLOAD_RE.search(html)
    if not match:
        if "ServiceLogin" in html or "signin" in html.lower() and "denied" in html.lower():
            raise DriveViewOnlyError("File is not shared publicly; sign-in required.")
        raise DriveViewOnlyError("No viewer session found; is the link a public file share?")
    upload_url = (f"{VIEWER_BASE}upload?ds={match.group(1)}"
                  f"&ck=drive&dsmi=texmex&p=proj")
    title_match = TITLE_RE.search(html)
    title = title_match.group(1) if title_match else f"{file_id}.pdf"

    response = session.get(upload_url, timeout=_TIMEOUT)
    if response.status_code != 200:
        raise DriveViewOnlyError(f"viewer/upload failed: HTTP {response.status_code}")
    endpoints = _strip_json_prefix(response.text, "viewer/upload")
    meta_url = VIEWER_BASE + endpoints["meta"]
    img_template = VIEWER_BASE + endpoints["img"]

    response = session.get(meta_url, timeout=_TIMEOUT)
    if response.status_code != 200:
        raise DriveViewOnlyError(f"viewer/meta failed: HTTP {response.status_code}")
    meta = _strip_json_prefix(response.text, "viewer/meta")
    pages = int(meta.get("pages", 0))
    if pages <= 0:
        raise DriveViewOnlyError(f"Unexpected page count in viewer/meta: {meta!r}")
    logging.info("Viewer session ready: %s (%d pages).", title, pages)
    return title, img_template, pages


def _fetch_page(session, img_template, page, width, max_retries):
    """Download one page PNG, retrying with backoff."""
    url = f"{img_template}&page={page}&skiphighlight=true&w={width}"
    last_error = None
    for attempt in range(1, max_retries + 1):
        try:
            response = session.get(url, timeout=_TIMEOUT)
            body = response.content
            if (response.status_code == 200
                    and "image/" in response.headers.get("Content-Type", "")
                    and body.startswith(PNG_MAGIC)):
                return body
            last_error = f"HTTP {response.status_code} {response.headers.get('Content-Type')}"
        except requests.RequestException as exc:
            last_error = repr(exc)
        logging.warning("Page %d attempt %d failed (%s), retrying.", page, attempt, last_error)
        time.sleep(2 ** attempt)
    raise DriveViewOnlyError(f"Page {page} failed after {max_retries} tries: {last_error}")


def _images_to_pdf(image_bytes_list, output_path):
    try:
        import img2pdf
    except ImportError:
        img2pdf = None
    if img2pdf is not None:
        with open(output_path, "wb") as handle:
            handle.write(img2pdf.convert(image_bytes_list))
        return
    from PIL import Image
    images = [Image.open(io.BytesIO(raw)).convert("RGB") for raw in image_bytes_list]
    images[0].save(output_path, save_all=True, append_images=images[1:])


def _resolve_output_path(output_path, title):
    if output_path is None:
        return Path.cwd() / title
    path = Path(output_path)
    if path.is_dir() or str(output_path).endswith("/"):
        return path / title
    return path


def download_drive_pdf(share_url_or_id, output_path=None, width=1600, max_workers=4,
                       max_retries=3, start_page=0, end_page=None, session=None,
                       keep_images=False, image_dir=None):
    """Download a Drive-shared PDF, even when the owner disabled downloading.

    Args:
        share_url_or_id: ``.../file/d/<id>/view`` URL, ``open?id=<id>`` URL, or bare id.
        output_path: Destination PDF file, directory, or None (uses the Drive
            title in the current directory).
        width: Page-image width in pixels (viewer max is 3200; 1600 ~= 190 dpi).
        max_workers: Parallel page fetches.
        max_retries: Retries per page with exponential backoff.
        start_page: First 0-based page to fetch (inclusive).
        end_page: Last 0-based page to fetch (inclusive) or None for the last page.
        session: Optional ``requests.Session`` to reuse.
        keep_images: Keep the per-page PNGs next to the PDF.
        image_dir: Directory for page PNGs (default: alongside the PDF).

    Returns:
        ``pathlib.Path`` of the saved PDF.
    """
    file_id = extract_file_id(share_url_or_id)
    own_session = session is None
    session = session or _new_session()
    try:
        # Fast path: original PDF when downloading is allowed.
        probe_path = _resolve_output_path(output_path, f"{file_id}.pdf")
        direct = _try_direct_download(session, file_id, probe_path)
        if direct is not None:
            return direct

        title, img_template, num_pages = _get_viewer_session(session, file_id)
        if not title.lower().endswith(".pdf"):
            title += ".pdf"
        pdf_path = _resolve_output_path(output_path, title)
        pdf_path.parent.mkdir(parents=True, exist_ok=True)

        last = num_pages - 1 if end_page is None else min(end_page, num_pages - 1)
        if start_page < 0 or start_page > last:
            raise DriveViewOnlyError(f"Invalid page range {start_page}-{last} of {num_pages}.")
        wanted = list(range(start_page, last + 1))
        width = min(int(width), 3200)

        img_dir = Path(image_dir) if image_dir else pdf_path.parent / f"{pdf_path.stem}_pages"
        img_dir.mkdir(parents=True, exist_ok=True)
        logging.info("Fetching %d page(s) at w=%d with %d worker(s).",
                     len(wanted), width, max_workers)

        results = {}
        with concurrent.futures.ThreadPoolExecutor(max_workers=max_workers) as pool:
            future_to_page = {
                pool.submit(_fetch_page, session, img_template, page, width, max_retries): page
                for page in wanted
            }
            for future in concurrent.futures.as_completed(future_to_page):
                page = future_to_page[future]
                results[page] = future.result()  # raises on persistent failure
                if len(results) % 10 == 0 or len(results) == len(wanted):
                    logging.info("Fetched %d/%d pages.", len(results), len(wanted))

        ordered = [results[page] for page in wanted]
        for page, raw in zip(wanted, ordered):
            (img_dir / f"page_{page:04d}.png").write_bytes(raw)
        _images_to_pdf(ordered, pdf_path)
        logging.info("Saved %s (%d pages, %.1f MB).",
                     pdf_path, len(ordered), pdf_path.stat().st_size / 1e6)

        if not keep_images:
            for page in wanted:
                (img_dir / f"page_{page:04d}.png").unlink(missing_ok=True)
            try:
                img_dir.rmdir()
            except OSError:
                pass
        return pdf_path
    finally:
        if own_session:
            session.close()


def main(argv=None):
    import argparse
    parser = argparse.ArgumentParser(description="Download a Drive-shared PDF (even view-only).")
    parser.add_argument("share", help="Drive share URL or file id.")
    parser.add_argument("-o", "--output", default=None, help="Output PDF file or directory.")
    parser.add_argument("--width", type=int, default=1600, help="Page image width (max 3200).")
    parser.add_argument("--workers", type=int, default=4, help="Parallel page fetches.")
    parser.add_argument("--start", type=int, default=0, help="First 0-based page.")
    parser.add_argument("--end", type=int, default=None, help="Last 0-based page (inclusive).")
    parser.add_argument("--keep-images", action="store_true", help="Keep per-page PNGs.")
    args = parser.parse_args(argv)
    path = download_drive_pdf(
        args.share, output_path=args.output, width=args.width,
        max_workers=args.workers, start_page=args.start, end_page=args.end,
        keep_images=args.keep_images,
    )
    print(path)


if __name__ == "__main__":
    main()
