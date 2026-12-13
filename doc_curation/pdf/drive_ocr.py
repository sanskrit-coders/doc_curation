import glob
import logging
import re
import shutil

import os
import time
from concurrent.futures import ProcessPoolExecutor, as_completed
from pathlib import Path
from typing import Callable, Dict, Optional, Sequence, Tuple, Union

from curation_utils import file_helper
from doc_curation import pdf
from doc_curation.pdf import compress_with_gs, detext_via_jpg, split_into_small_pdfs, _get_ocr_dir, \
  detext_with_pdfimages  # noqa: F401  # used in commented code
import argparse


def split_and_ocr_all(dir_path, small_pdf_pages=25, file_pattern=r".*\.pdf", detext=False, google_key='/home/vvasuki/gitland/vvasuki-git/sysconf/kunchikA/google/proofing/ocr_app_oauth.json'):
  """
  small_pdf_pages=1 works best for kannaDa - images uploaded, rather than pdf.
  
  :param dir_path: 
  :param small_pdf_pages: 
  :param file_pattern: Regex matched against filenames.
  :param detext: 
  :param google_key: 
  :return: 
  """
  if os.path.isfile(dir_path):
    logging.warning("Got a file actually. processing it!")
    file_paths = [dir_path]
  else:
    file_paths = sorted(
      path for path in Path(dir_path).iterdir()
      if path.is_file() and re.fullmatch(file_pattern, path.name)
    )
  file_paths = [f for f in file_paths if not (str(f).endswith("_detexted.pdf") or str(f).endswith("_tiny.pdf"))]
  for file_path in file_paths:
    if small_pdf_pages == 1:
      # Image ocrs are much superior to single page upload ocrs (202509 observation).
      split_to_images_and_ocr(pdf_path=str(file_path), google_key=google_key)
    else:
      split_and_ocr_on_drive(pdf_path=str(file_path), small_pdf_pages=small_pdf_pages, detext=detext, google_key=google_key)
  if dir_path.startswith("/media/vvasuki/vData/text/granthasangrahaH/"):
    clear_tmp_files(base_dir="/media/vvasuki/vData/text/granthasangrahaH/")

 
def split_and_ocr_on_drive(pdf_path,
                           google_key='/home/vvasuki/gitland/vvasuki-git/sysconf/kunchikA/google/proofing/ocr_app_oauth.json',
                           small_pdf_pages=25, start_page=1, end_page=None, pdf_compression_power=0, detext=None):
  """
  OCR some pdf with google drive. Automatically splits into 25 page bits and ocrs them individually.
  
  We compress the pdf provided (if compression_power>0) because:

   -  If drive API detects text in your pdf it won't OCR the image and will just return the text it found
   - If a PDF has layers, google drive ocr fails. Need to print into a pdf in such a case. 
   - One does not need insane resolution to OCR. I guessed that file size and/or resolution is a critical factor in determining if OCR via Drive API succeeds.

  However, pdf compression results in reduction in OCR accuracy. So, beware that tradeoff.

  Still, sometimes, the operation may time out, or you might get an Internal service error. In that case, try reducing small_pdf_pages or increasing the compression power.
  
  :param pdf_path:
  :param google_key: A json key which can be obtained from https://console.cloud.google.com/iam-admin/serviceaccounts (create a project, a service account, then generate a key via "Actions" column.). Then enable Drive API and perhaps Vision APIs for the project (In case of insufficient API permissions - You may be shown an error message pointing to the webpage where the permissions are to be enabled). PS: Google drive takes some time (few hours?) before you can use it for the first time in a project - till then you will get an error.
  :param small_pdf_pages: Number of pages per segment - an argument used for splitting the pdf into small bits for OCR-ing. 
  :return: 
  """
  final_ocr_path = pdf_path + ".txt"
  if os.path.exists(final_ocr_path):
    logging.warning("Skipping %s: %s exists", pdf_path, final_ocr_path)
    return

  altered_pdf_path = _prepare_pdf(detext,pdf_path)

  pdf_segments = split_into_small_pdfs(pdf_path=altered_pdf_path, small_pdf_pages=small_pdf_pages, start_page=start_page,
                        end_page=end_page)

  # Do the OCR
  ocr_segments = _ocr_pdf_segments(google_key, pdf_segments)

  # Combine the ocr segments
  file_helper.concatenate_files(input_path_list=ocr_segments, output_path=final_ocr_path)
  file_helper.clear_bad_chars_in_file(file_path=final_ocr_path)


def _prepare_pdf(detext,  pdf_path):
  altered_pdf_path = pdf_path.replace(".pdf", "_tiny.pdf")
  dpi, _ = pdf.get_max_dpi(pdf_path=pdf_path)
  if dpi > 300 and not os.path.exists(altered_pdf_path):
      compress_with_gs(input_file_path=pdf_path, output_file_path=altered_pdf_path)
  else:
    altered_pdf_path = pdf_path

  if detext:
    logging.info("Detexting")
    altered_pdf_path = pdf_path.replace(".pdf", "_detexted.pdf")
    if not os.path.exists(altered_pdf_path):
      # detext_with_pdfimages(input_file_path=pdf_path, output_file_path=altered_pdf_path)
      detext_via_jpg(input_file_path=pdf_path, output_file_path=altered_pdf_path)
  return altered_pdf_path


def ocr_all(dir_path, file_name_filter=None, google_key='/home/vvasuki/gitland/vvasuki-git/sysconf/kunchikA/google/proofing/ocr_app_oauth.json'):
  from curation_utils.google import drive

  logging.info("Do the OCR")
  drive_client = drive.get_cached_client(google_key=google_key)
  for f in os.listdir(dir_path):
    if f.endswith(".txt"):
      continue
    if file_name_filter is None or file_name_filter(f):
      local_file_path = str(os.path.join(dir_path, f))
      if os.path.exists(local_file_path + ".txt"):
        logging.info("Skipping %s", str(local_file_path))
      else:
        drive_client.ocr_file(local_file_path=local_file_path)
        time.sleep(1)


def _ocr_pdf_segments(google_key, pdf_segments):
  from curation_utils.google import drive

  logging.info("Do the OCR")
  drive_client = drive.get_cached_client(google_key=google_key)
  ocr_segments = sorted([pdf_segment + ".txt" for pdf_segment in pdf_segments])
  for pdf_segment in sorted(pdf_segments):
    if os.path.exists(pdf_segment + ".txt"):
      logging.info("Skipping %s", str(pdf_segment))
    else:
      drive_client.ocr_file(local_file_path=str(pdf_segment))
      time.sleep(1)
    os.remove(pdf_segment)
  return ocr_segments


def split_to_images_and_ocr(pdf_path,
                            google_key='/home/vvasuki/gitland/vvasuki-git/sysconf/kunchikA/google/proofing/ocr_app_oauth.json'):
  final_ocr_path = pdf_path + ".txt"
  if os.path.exists(final_ocr_path):
    logging.warning("Skipping %s: %s exists", pdf_path, final_ocr_path)
    return
  image_directory = _get_ocr_dir(pdf_path, 1)
  if not os.path.exists(image_directory): 
    os.makedirs(image_directory, exist_ok=True)
    pdf.dump_images(pdf_path, image_directory)
  image_segments = [str(seg) for seg in Path(image_directory).glob("*.jpg")]
  ocr_segments = sorted([img + ".txt" for img in image_segments])
  from curation_utils.google import drive
  drive_client = drive.get_cached_client(google_key=google_key)
  for image_segment in sorted(image_segments):
    drive_client.ocr_file(local_file_path=str(image_segment))
    # os.remove(image_segment)
    time.sleep(1)

  # Combine the ocr segments
  file_helper.concatenate_files(input_path_list=ocr_segments, output_path=final_ocr_path)
  file_helper.clear_bad_chars_in_file(file_path=final_ocr_path)


def main():
  """
  Invocation example: /usr/bin/python3 -m doc_curation.pdf.drive_ocr --input_path=/home/vvasuki/Documents/books/granthasangrahaH/Chandas/ --google_key=/home/vvasuki/gitland/vvasuki-git/sysconf/kunchikA/google/proofing/ocr_app_oauth.json
  
  :return: 
  """
  parser = argparse.ArgumentParser(description="OCR a PDF using google drive")
  parser.add_argument("--google_key", help="""
  A json key file which can be obtained from https://console.cloud.google.com/iam-admin/serviceaccounts (create a project, generate a key via "Actions" column, enable Drive API and perhaps Vision APIs.). PS: Google drive takes some time (few hours?) before you can use it for the first time in a project - till then you will get an error.""", required=True,
                      type=str)
  parser.add_argument("--input_path", help="input pdf file or directory to be OCRed", required=True,
                      type=str)
  parser.add_argument("--small_pdf_pages", help="input file or directory to be OCRed", required=False, default=10,
                      type=int)
  parser.add_argument("--detext", help="Text in input file can fool the OCR process.", required=False, default=False,
                      type=bool)
  args = parser.parse_args()
  split_and_ocr_all(dir_path=args.input_path, small_pdf_pages=args.small_pdf_pages, detext=args.detext, google_key=args.google_key)


def clear_tmp_files(base_dir):
  # Find directories
  files = glob.glob(os.path.join(base_dir, '**/*_splits'), recursive=True)
  for f in files:
    logging.info(f"Deleting {f}")
    shutil.rmtree(f)
  files = glob.glob(os.path.join(base_dir, '**/*_detexted.pdf'), recursive=True)
  for f in files:
    os.remove(f)
    logging.info(f"Deleting {f}")


_TAMIL_RUN_RE = re.compile(r"[\u0B80-\u0BFF]+(?:\s+[\u0B80-\u0BFF]+)*")
_TELUGU_RUN_RE = re.compile(r"[\u0C00-\u0C7F]+(?:\s+[\u0C00-\u0C7F]+)*")
_DATA_IMAGE_DEF_RE = re.compile(r"^\[image\d+\]:\s*<data:image/[^>]+>\s*$", re.M)
_DATA_IMAGE_REF_RE = re.compile(r"!\[[^\]]*\]\[image\d+\]")
_DATA_IMAGE_INLINE_RE = re.compile(r"!\[[^\]]*\]\(data:image/[^)]+\)")
_DRIVE_MD_ESCAPE_RE = re.compile(r"\\([\-.\[\]\(\)\*_\|`#&+!<>])")
_STRAY_HTML_TAG_RE = re.compile(r"</?(?!details|summary\b)[A-Za-z][^>\n]{0,40}>")


def clean_drive_ocr_markdown(
  text: str,
  *,
  transliterate_tamil: bool = False,
  transliterate_telugu: bool = False,
  watermark_substrings: Sequence[str] = (),
  strip_bold_italic: bool = True,
) -> str:
  """Clean Google Drive ``text/markdown`` OCR export into clean plain/Markdown text.

  Strips embedded base64 ``[imageN]: <data:image/...>`` definitions and inline image tags,
  removes spurious OCR bold/italic jitter (``**`` / ``__``) and backslash-escaped punctuation,
  strips stray non-``<details>`` HTML tags and watermark substrings, and optionally
  transliterates Tamil (via ``aksharamukha``) or Telugu (via ``indic_transliteration``) to
  Devanāgarī.
  """
  if not text:
    return ""
  # Pure cleanup delegated to Rust core (transliteration remains Python glue).
  try:
    from doc_curation._core import pdf_drive_ocr_clean_drive_ocr_markdown_pure
    text = pdf_drive_ocr_clean_drive_ocr_markdown_pure(text, list(watermark_substrings), strip_bold_italic)
  except Exception:
    text = _DATA_IMAGE_DEF_RE.sub("", text)
    text = _DATA_IMAGE_REF_RE.sub("", text)
    text = _DATA_IMAGE_INLINE_RE.sub("", text)
    if strip_bold_italic:
      text = text.replace("**", "").replace("__", "")
    text = _DRIVE_MD_ESCAPE_RE.sub(r"\1", text)
    text = _STRAY_HTML_TAG_RE.sub("", text)
    for wm in watermark_substrings:
      if wm:
        text = re.sub(re.escape(wm), "", text, flags=re.I)
    text = text.replace("\r\n", "\n").replace("\r", "\n").replace("\x0c", "\n\n")
    lines = [ln.rstrip() for ln in text.splitlines()]
    text = "\n".join(lines)
    text = re.sub(r"\n{3,}", "\n\n", text)
    text = text.strip()

  if transliterate_tamil and any("\u0b80" <= c <= "\u0bff" for c in text):
    from aksharamukha import transliterate as aksh_trans

    text = _TAMIL_RUN_RE.sub(
      lambda m: aksh_trans.process("Tamil", "Devanagari", m.group(0)).replace("\u200c", "").replace("\u200d", ""),
      text,
    )
  if transliterate_telugu and any("\u0c00" <= c <= "\u0c7f" for c in text):
    from indic_transliteration import sanscript

    text = _TELUGU_RUN_RE.sub(
      lambda m: sanscript.transliterate(m.group(0), sanscript.TELUGU, sanscript.DEVANAGARI),
      text,
    )

  lines = [ln.rstrip() for ln in text.splitlines()]
  text = "\n".join(lines)
  text = re.sub(r"\n{3,}", "\n\n", text)
  return text.strip()


def _batch_ocr_worker(
  args: Tuple[str, str, str, int, Optional[bool], str, bool],
) -> Tuple[str, str, int, Optional[str]]:
  """Top-level picklable worker running :func:`split_and_ocr_on_drive` in an isolated process."""
  key, pdf_src, out_dir, small_pdf_pages, detext, google_key, skip_existing = args
  for noisy in ("img2pdf", "googleapiclient", "googleapiclient.discovery", "urllib3", "PIL", "pikepdf"):
    logging.getLogger(noisy).setLevel(logging.WARNING)
  final_txt = os.path.join(out_dir, f"{key}.txt")
  if skip_existing and os.path.exists(final_txt) and os.path.getsize(final_txt) > 100:
    return key, "cached", os.path.getsize(final_txt), None

  work_dir = os.path.join(out_dir, f"_work_{key}")
  shutil.rmtree(work_dir, ignore_errors=True)
  os.makedirs(work_dir, exist_ok=True)
  dst = os.path.join(work_dir, f"{key}.pdf")
  shutil.copy2(pdf_src, dst)
  try:
    split_and_ocr_on_drive(
      dst,
      google_key=google_key,
      small_pdf_pages=small_pdf_pages,
      detext=detext,
    )
    out_txt = dst + ".txt"
    if not os.path.exists(out_txt):
      raise FileNotFoundError(f"Expected OCR output {out_txt} not created")
    shutil.copy2(out_txt, final_txt)
    return key, "ok", os.path.getsize(final_txt), None
  except Exception as exc:
    return key, "error", 0, f"{type(exc).__name__}: {exc}"
  finally:
    shutil.rmtree(work_dir, ignore_errors=True)


def batch_ocr_pdfs(
  pdf_map: Union[Dict[str, str], Sequence[str]],
  out_dir: str,
  *,
  small_pdf_pages: int = 10,
  detext: Optional[bool] = True,
  max_workers: int = 3,
  google_key: str = '/home/vvasuki/gitland/vvasuki-git/sysconf/kunchikA/google/proofing/ocr_app_oauth.json',
  skip_existing: bool = True,
  worker_fn: Optional[Callable] = None,
) -> Dict[str, Dict[str, object]]:
  """OCR a batch of PDFs via Google Drive using isolated worker processes.

  Uses :class:`concurrent.futures.ProcessPoolExecutor` rather than threads because
  ``googleapiclient`` / ``httplib2`` / OpenSSL clients are not thread-safe. Copies each
  PDF into an isolated temporary workspace under ``out_dir`` and deletes intermediate
  split/detext files immediately upon completion so source libraries stay clean.

  :param pdf_map: Mapping of ``output_stem -> pdf_path`` or a sequence of PDF paths.
  :param out_dir: Directory where ``<stem>.txt`` outputs are written.
  :param small_pdf_pages: Pages per Drive OCR segment (default ``10``).
  :param detext: Strip existing embedded text layer before OCR (default ``True``).
  :param max_workers: Number of parallel worker processes (default ``3``).
  :param skip_existing: Skip PDFs whose ``<out_dir>/<stem>.txt`` already exists.
  :param worker_fn: Optional override for testing.
  :return: Mapping of ``stem -> {"status", "bytes", "output_path", "error"}``.
  """
  os.makedirs(out_dir, exist_ok=True)
  if isinstance(pdf_map, dict):
    items = list(pdf_map.items())
  else:
    items = [(Path(p).stem, str(p)) for p in pdf_map]
  tasks = [
    (key, str(src), str(out_dir), small_pdf_pages, detext, google_key, skip_existing)
    for key, src in items
  ]
  fn = worker_fn or _batch_ocr_worker
  results: Dict[str, Dict[str, object]] = {}
  if max_workers <= 1 or worker_fn is not None:
    for t in tasks:
      key, st, sz, err = fn(t)
      results[key] = {
        "status": st,
        "bytes": sz,
        "output_path": os.path.join(out_dir, f"{key}.txt"),
        "error": err,
      }
    return results

  with ProcessPoolExecutor(max_workers=max_workers) as ex:
    futs = [ex.submit(fn, t) for t in tasks]
    for fut in as_completed(futs):
      key, st, sz, err = fut.result()
      results[key] = {
        "status": st,
        "bytes": sz,
        "output_path": os.path.join(out_dir, f"{key}.txt"),
        "error": err,
      }
  return results


def _ocr_detexted_chunk(
  pdf_path: str,
  start_page: int,
  end_page: int,
  chunk_dir: str,
  google_key: str,
  *,
  dpi: int = 200,
  jpg_quality: int = 85,
  clean_markdown: bool = True,
  skip_existing: bool = True,
  max_retries: int = 4,
  retry_delay: float = 5.0,
) -> Tuple[int, int, str, int, Optional[str]]:
  """Render pages ``[start_page, end_page]`` (1-based) to a JPEG-in-PDF chunk and OCR via Drive."""
  for noisy in ("googleapiclient", "googleapiclient.discovery", "urllib3", "PIL", "pikepdf", "curation_utils.google.drive"):
    logging.getLogger(noisy).setLevel(logging.WARNING)

  out_dir = Path(chunk_dir)
  out_dir.mkdir(parents=True, exist_ok=True)
  txt_path = out_dir / f"seg_{start_page:04d}_{end_page:04d}.txt"
  if skip_existing and txt_path.exists() and txt_path.stat().st_size > 0:
    return (start_page, end_page, "cached", txt_path.stat().st_size, None)

  import pymupdf
  from curation_utils.google import drive

  tmp_pdf = out_dir / f"seg_{start_page:04d}_{end_page:04d}.pdf"
  tmp_raw = Path(str(tmp_pdf) + ".txt")

  doc = pymupdf.open(str(pdf_path))
  out = pymupdf.open()
  try:
    for pno in range(start_page, end_page + 1):
      pix = doc[pno - 1].get_pixmap(dpi=dpi)
      img_bytes = pix.tobytes("jpeg", jpg_quality=jpg_quality)
      img_doc = pymupdf.open("jpeg", img_bytes)
      try:
        img_pdf = pymupdf.open("pdf", img_doc.convert_to_pdf())
        try:
          out.insert_pdf(img_pdf)
        finally:
          img_pdf.close()
      finally:
        img_doc.close()
    out.save(str(tmp_pdf))
  finally:
    out.close()
    doc.close()

  last_err: Optional[str] = None
  try:
    client = drive.get_cached_client(google_key=google_key)
    for attempt in range(1, max_retries + 1):
      try:
        if tmp_raw.exists():
          tmp_raw.unlink()
        client.ocr_file(local_file_path=str(tmp_pdf))
        raw = tmp_raw.read_text(encoding="utf-8")
        cleaned = clean_drive_ocr_markdown(raw) if clean_markdown else raw
        txt_path.write_text(cleaned, encoding="utf-8")
        return (start_page, end_page, "ok", len(cleaned), None)
      except Exception as exc:
        last_err = f"{type(exc).__name__}: {exc}"
        if attempt < max_retries and retry_delay > 0:
          time.sleep(retry_delay * attempt)
    return (start_page, end_page, "error", 0, last_err)
  finally:
    if tmp_pdf.exists():
      tmp_pdf.unlink()
    if tmp_raw.exists():
      tmp_raw.unlink()


def ocr_pdf_detexted_parallel(
  pdf_path: Union[str, Path],
  cache_dir: Union[str, Path],
  google_key: str = '/home/vvasuki/gitland/vvasuki-git/sysconf/kunchikA/google/proofing/ocr_app_oauth.json',
  chunk_pages: int = 10,
  dpi: int = 200,
  jpg_quality: int = 85,
  max_workers: int = 4,
  clean_markdown: bool = True,
  skip_existing: bool = True,
) -> Dict[str, object]:
  """Resumably OCR a PDF via Google Drive in detexted JPEG-in-PDF page chunks.

  Each chunk ``[start_page, end_page]`` is rasterized via ``pymupdf`` into a
  fresh JPEG-only PDF (stripping corrupt embedded text/``GlyphLessFont`` OCR
  layers), OCR'd via Google Drive with retries across isolated worker
  processes, and cached under ``<cache_dir>/<stem>/seg_SSSS_EEEE.txt``. Once
  all chunks succeed, they are concatenated with ``<!-- SEG SSSS-EEEE -->``
  markers into ``<cache_dir>/<stem>.txt``.
  """
  if chunk_pages < 1:
    raise ValueError(f"chunk_pages must be >= 1, got {chunk_pages!r}")

  import pymupdf

  pdf_p = Path(pdf_path)
  cache_p = Path(cache_dir)
  cache_p.mkdir(parents=True, exist_ok=True)
  stem = pdf_p.stem
  chunk_dir = cache_p / stem
  chunk_dir.mkdir(parents=True, exist_ok=True)

  doc = pymupdf.open(str(pdf_p))
  try:
    total_pages = len(doc)
  finally:
    doc.close()

  tasks = [
    (s, min(total_pages, s + chunk_pages - 1))
    for s in range(1, total_pages + 1, chunk_pages)
  ]

  chunk_results = []
  if max_workers <= 1 or len(tasks) <= 1:
    for s, e in tasks:
      chunk_results.append(
        _ocr_detexted_chunk(
          str(pdf_p),
          s,
          e,
          str(chunk_dir),
          google_key,
          dpi=dpi,
          jpg_quality=jpg_quality,
          clean_markdown=clean_markdown,
          skip_existing=skip_existing,
        )
      )
  else:
    with ProcessPoolExecutor(max_workers=max_workers) as ex:
      futs = [
        ex.submit(
          _ocr_detexted_chunk,
          str(pdf_p),
          s,
          e,
          str(chunk_dir),
          google_key,
          dpi=dpi,
          jpg_quality=jpg_quality,
          clean_markdown=clean_markdown,
          skip_existing=skip_existing,
        )
        for s, e in tasks
      ]
      for fut in as_completed(futs):
        chunk_results.append(fut.result())

  chunk_results.sort(key=lambda r: (r[0], r[1]))
  errs = [r for r in chunk_results if r[2] == "error"]
  if errs:
    raise RuntimeError(
      f"Detexted Drive OCR failed for {len(errs)} chunk(s) of {pdf_p.name}: {errs}"
    )

  parts = []
  for s, e in tasks:
    seg_path = chunk_dir / f"seg_{s:04d}_{e:04d}.txt"
    seg_text = seg_path.read_text(encoding="utf-8").strip()
    parts.append(f"<!-- SEG {s:04d}-{e:04d} -->\n\n{seg_text}")

  out_txt = cache_p / f"{stem}.txt"
  out_txt.write_text(("\n\n".join(parts) + "\n") if parts else "", encoding="utf-8")

  return {
    "output_path": str(out_txt),
    "chunk_dir": str(chunk_dir),
    "total_pages": total_pages,
    "chunks": [
      {
        "start_page": s,
        "end_page": e,
        "status": st,
        "bytes": sz,
        "error": err,
      }
      for s, e, st, sz, err in chunk_results
    ],
  }


if __name__ == '__main__':
  main()
