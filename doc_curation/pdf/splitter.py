"""
Split PDFs whose pages contain two photographed book pages into single-page PDFs.
"""
import logging
import math
import os
import shutil

from doc_curation.pdf import detector

logger = logging.getLogger(__name__)

BACKUP_SUFFIX = "-double"


def split_double_page_pdf(pdf_path, backup_suffix=BACKUP_SUFFIX,
                          min_double_fraction=0.5, dpi=detector.RENDER_DPI,
                          overwrite_backup=True):
  """
  Move `pdf_path` to `<name><backup_suffix>.pdf` and write a single-page-per-image
  PDF back to `pdf_path`.

  Pages that are already single-page images (e.g. the cover) are copied unchanged.
  Returns the output path, or None if the PDF does not look like a double-page scan.
  """
  pdf_path = os.path.abspath(os.path.expanduser(pdf_path))
  if not detector.is_double_page_pdf(pdf_path,
                                     min_double_fraction=min_double_fraction,
                                     dpi=dpi):
    logger.info("Not a double-page scan, leaving unchanged: %s", pdf_path)
    return None

  backup_path = f"{os.path.splitext(pdf_path)[0]}{backup_suffix}.pdf"
  if os.path.exists(backup_path) and not overwrite_backup:
    raise FileExistsError(f"Backup already exists: {backup_path}")

  temp_path = f"{pdf_path}.single.tmp.pdf"
  if os.path.exists(temp_path):
    os.remove(temp_path)

  try:
    import pymupdf

    with pymupdf.open(pdf_path) as source, pymupdf.open() as output:
      for page in source:
        image = detector.render_page_gray(page, dpi=dpi)
        layout = detector.detect_double_page_layout(image)
        if not layout.is_double_page:
          output.insert_pdf(source, from_page=page.number, to_page=page.number)
          continue

        for left_half in (True, False):
          output.insert_pdf(source, from_page=page.number, to_page=page.number)
          new_page = output[-1]
          new_page.set_rotation((page.rotation + layout.rotation) % 360)
          rect = new_page.rect
          split_x = rect.x0 + rect.width * layout.gutter
          if left_half:
            crop = pymupdf.Rect(rect.x0, rect.y0, split_x, rect.y1)
          else:
            crop = pymupdf.Rect(split_x, rect.y0, rect.x1, rect.y1)
          crop = crop * new_page.derotation_matrix
          crop = pymupdf.Rect(
            crop.x0 + new_page.cropbox.x0, crop.y0 + new_page.cropbox.y0,
            crop.x1 + new_page.cropbox.x0, crop.y1 + new_page.cropbox.y0,
          )
          # PyMuPDF's set_cropbox flips Y around mediabox.y1 and checks
          # [mediabox.x0, mediabox.x1] x [mediabox.y0, mediabox.y1] (where
          # y_pdf = mb.y1 - crop.y1). Expand X if needed, and clamp Y into
          # [0, mb.y1 - mb.y0] with a float32-safe upper bound so pre-cropped
          # PDFs with non-zero mediabox origins never fail by 1 ULP.
          mb = new_page.mediabox
          if crop.x0 < mb.x0 or crop.x1 > mb.x1:
            mb = pymupdf.Rect(min(mb.x0, crop.x0), mb.y0, max(mb.x1, crop.x1), mb.y1)
            new_page.set_mediabox(mb)
            mb = new_page.mediabox
          max_y = mb.y1 - mb.y0
          while mb.y1 - max_y < mb.y0:
            max_y = math.nextafter(max_y, -math.inf)
          crop = pymupdf.Rect(
            max(mb.x0, min(mb.x1, crop.x0)),
            max(0.0, min(max_y, crop.y0)),
            max(mb.x0, min(mb.x1, crop.x1)),
            max(0.0, min(max_y, crop.y1)),
          )
          new_page.set_cropbox(crop)

      output.set_metadata(source.metadata)
      output.save(temp_path, garbage=1, deflate=True)

    shutil.move(pdf_path, backup_path)
    os.replace(temp_path, pdf_path)
  finally:
    if os.path.exists(temp_path):
      os.remove(temp_path)

  logger.info("Split %s into single pages; original saved as %s",
               pdf_path, backup_path)
  return pdf_path


def split_all_double_page_pdfs(dir_path, backup_suffix=BACKUP_SUFFIX,
                               recursive=True, min_double_fraction=0.5,
                               dpi=detector.RENDER_DPI,
                               overwrite_backup=False):
  """
  Detect and split all double-page PDFs under `dir_path`.

  Files already named with `backup_suffix` are skipped so that originals are not
  re-split. Returns the paths of PDFs that were split.
  """
  dir_path = os.path.abspath(os.path.expanduser(dir_path))
  split_paths = []
  for root, dir_names, file_names in os.walk(dir_path):
    if not recursive:
      dir_names[:] = []
    else:
      dir_names.sort()

    for file_name in sorted(file_names):
      stem, extension = os.path.splitext(file_name)
      if extension.lower() != ".pdf":
        continue
      if (backup_suffix and stem.endswith(backup_suffix)) or \
          file_name.endswith(".single.tmp.pdf"):
        continue

      pdf_path = os.path.join(root, file_name)
      try:
        output_path = split_double_page_pdf(
          pdf_path,
          backup_suffix=backup_suffix,
          min_double_fraction=min_double_fraction,
          dpi=dpi,
          overwrite_backup=overwrite_backup,
        )
      except FileExistsError as error:
        logger.warning("%s; skipping", error)
        continue
      except Exception:
        logger.exception("Failed to split %s", pdf_path)
        continue
      if output_path:
        split_paths.append(output_path)

  logger.info("Split %d double-page PDFs under %s", len(split_paths), dir_path)
  return split_paths
