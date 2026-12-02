import os
import logging
import regex
from doc_curation.ebook import pdf_book
from tqdm import tqdm
import io




def get_page_separator_overlay(w, h, mid_width=True, mid_height=True, stitch_points=False):
  from pypdf import PdfReader
  from reportlab.pdfgen import canvas
  from reportlab.lib.units import cm

  packet = io.BytesIO()
  can = canvas.Canvas(packet, pagesize=(w, h))
  can.setStrokeColorRGB(0, 0, 0) # Black
  can.setLineWidth(0.5)

  # Draw crosshair
  if mid_width:
    can.line(w/2, 0, w/2, h)
  if mid_height:
    can.line(0, h/2, w, h/2)

  # Draw Stitch Points
  if stitch_points:
    # Radius of the hole (in points)
    radius = 2
    # X position is the middle width
    x = w / 2
    # Define 4 Y positions along the vertical spine
    # 1 cm offset from the center of each pair results in a 2 cm gap
    offset = 1.5 * cm

    # Calculate Y positions
    # Pair 1: centered at 25% (h * 0.25)
    # Pair 2: centered at 75% (h * 0.75)
    y_positions = [
      (h * 0.25) - offset, (h * 0.25) + offset,
      (h * 0.75) - offset, (h * 0.75) + offset
    ]
    for y in y_positions:
      # Draw an unfilled circle to represent a punch hole
      can.circle(x, y, radius, stroke=1, fill=0)

      # Add a small cross inside the circle for high-precision alignment
      can.line(x - radius, y, x + radius, y)
      can.line(x, y - radius, x, y + radius)

  can.save()
  packet.seek(0)
  return PdfReader(packet).pages[0]




def get_page_transform(page, target_w, target_h, offset_x=0, is_right_page=False, gutter=10):
  """
  Computes a transform matrix to scale and center the page to the MAXIMUM 
  possible size without clipping any content or overshooting boundaries.
  """
  # Use mediabox or cropbox for actual page dimensions
  box = page.cropbox or page.mediabox
  ll_x = float(box.lower_left[0])
  ll_y = float(box.lower_left[1])
  ur_x = float(box.upper_right[0])
  ur_y = float(box.upper_right[1])

  w = ur_x - ll_x
  h = ur_y - ll_y

  # Available width slot taking gutter into account
  slot_w = target_w - gutter
  slot_h = target_h

  # X starting position of the safe slot area
  slot_x = offset_x + gutter if is_right_page else offset_x

  # Compute maximum scale while preserving aspect ratio (0% content loss)
  scale = min(slot_w / w, slot_h / h)

  # Calculate offsets to center the scaled page perfectly in the safe slot
  scaled_w = w * scale
  scaled_h = h * scale

  tx = slot_x + (slot_w - scaled_w) / 2.0 - (ll_x * scale)
  ty = (slot_h - scaled_h) / 2.0 - (ll_y * scale)

  return [scale, 0, 0, scale, tx, ty]


def _set_viewer_preferences(writer, duplex=None):
  """Embed print intent so viewers/CUPS pre-select duplex and tray by size.

  :param duplex: one of None, "/Simplex", "/DuplexFlipShortEdge",
    "/DuplexFlipLongEdge".
  """
  if duplex is None:
    return
  from pypdf.generic import NameObject
  try:
    vp = writer.create_viewer_preferences()
    vp.duplex = NameObject(duplex)
    # Let the printer pick the tray matching the sheet MediaBox (A3 vs A4).
    vp.pick_tray_by_pdfsize = True
  except Exception as e:
    logging.warning(f"Could not set ViewerPreferences duplex={duplex}: {e}")


def _finalize_and_write(writer, output_pdf_path, metadata=None, duplex=None):
  """Dedup shared objects, attach metadata + print intent, then write.

  Must be called just before writer.write(). Fixes pypdf merge artefacts
  (duplicated resource keys like /x21, circular references) seen when the
  same source page / overlay is merged into multiple sheets.
  """
  if metadata:
    try:
      pdf_meta = {}
      if metadata.get("title"):
        pdf_meta["/Title"] = str(metadata.get("title"))
      if metadata.get("author"):
        pdf_meta["/Author"] = str(metadata.get("author"))
      if pdf_meta:
        writer.add_metadata(pdf_meta)
    except Exception as e:
      logging.warning(f"Could not write PDF metadata {metadata}: {e}")
  _set_viewer_preferences(writer, duplex=duplex)
  try:
    # Merge identical indirect objects shared by booklet imposition.
    writer.compress_identical_objects(remove_duplicates=True, remove_unreferenced=True)
  except TypeError:
    try:
      # Older pypdf: no kwargs.
      writer.compress_identical_objects()
    except Exception as e:
      logging.warning(f"compress_identical_objects failed: {e}")
  except Exception as e:
    logging.warning(f"compress_identical_objects failed: {e}")
  os.makedirs(os.path.dirname(output_pdf_path) or '.', exist_ok=True)
  with open(output_pdf_path, "wb") as out_file:
    writer.write(out_file)


def to_booklet(input_pdf_path, output_pdf_path=None, sig_pages=None, signature_title=None, metadata=None, gutter=10, split_locus=None):
  """
  :param crop_ratio: Fraction of outer page margin to trim (e.g. 0.04 = 4%).
  :param gutter: Safety margin in points from the central fold line (e.g. 10pt = ~3.5mm).
  """
  if metadata is None:
    metadata = {}
  from pypdf import PageObject, PdfReader, PdfWriter, Transformation

  reader = PdfReader(input_pdf_path)
  writer = PdfWriter()

  first_page = reader.pages[0]
  orig_width = float(first_page.mediabox.width)
  orig_height = float(first_page.mediabox.height)
  sheet_width = orig_width * 2

  # 1. Pad the entire PDF to a multiple of 4 first
  pages_in = list(reader.pages)
  total_padded = len(pages_in)

  # Resolve split_locus into signature page counts. When a split point is
  # given, each signature starts at the page where the text first appears,
  # so the corresponding heading begins a new part. split_locus is always
  # treated as a list of strings.
  if isinstance(split_locus, str):
    split_locus = [split_locus]
  texts = list(split_locus) if split_locus is not None else []

  if texts:
    indices = []
    for t in texts:
      pattern = regex.escape(str(t))
      idx = pdf_book.get_page_index_with_pattern(pattern, input_pdf_path)
      if isinstance(idx, int) and idx > 0:
        indices.append(idx)
    indices = sorted(set(indices))
    if indices:
      bounds = [0] + indices + [total_padded]
      counts = [bounds[i + 1] - bounds[i] for i in range(len(bounds) - 1)]
      counts = [c for c in counts if c > 0]
      if counts:
        sig_pages = counts

  # Normalize sig_pages: allow string "91:160" or list.
  if isinstance(sig_pages, str):
    sig_pages = [int(x) for x in sig_pages.split(":") if str(x).strip() != ""]
  if isinstance(sig_pages, (list, tuple)):
    sig_pages = [int(x) for x in sig_pages]

  # 2. Determine pages per signature (copy: never mutate caller's list)
  sig_bounds = []
  if sig_pages is None:
    sig_pages = [total_padded]
  else:
    sig_pages = list(sig_pages)

  while sum(sig_pages) < total_padded:
    sig_pages.append(sig_pages[-1])

  sig_start = 0
  for num_pages in sig_pages:
    sig_end = min(sig_start + num_pages - 1, total_padded)
    sig_bounds.append((sig_start, sig_end))
    sig_start = sig_end + 1


  # 3. Process signatures
  sig_count = 1
  logging.info(f"Booklet sheet size: {sheet_width} x {orig_height} pts "
               f"(2x {orig_width} x {orig_height}). Load matching paper "
               f"(e.g. Ledger/A3) and print with fit-to-page.")
  # Wrap range in tqdm for a progress bar
  for (sig_start, sig_end) in tqdm(sig_bounds, desc="Signatures"):
    sig_slice = pages_in[sig_start:sig_end + 1]

    if sig_start != 0 and signature_title is not None:
      title_text = f"{metadata.get('title', '')}\n{metadata.get('author', '')}\n{signature_title} {sig_count}"
      sig_slice.insert(0, pdf_book.create_page(title_text, orig_width, orig_height))

    # Ensure current signature slice is a multiple of 4 (for the final chunk)
    while len(sig_slice) % 4 != 0:
      blank = PageObject.create_blank_page(width=orig_width, height=orig_height)
      sig_slice.append(blank)

    sig_len = len(sig_slice)
    num_sheets_in_sig = sig_len // 2 # 2 pages (logical) per side of sheet

    indices = list(range(num_sheets_in_sig))

    # Build separator overlays once per signature and reuse (read-only
    # sources). Previously one was rebuilt per sheet and merged twice on
    # first/last sheets, duplicating resources.
    overlay_outer = get_page_separator_overlay(w=sheet_width, h=orig_height, mid_width=True, mid_height=False, stitch_points=True)
    overlay_inner = get_page_separator_overlay(w=sheet_width, h=orig_height, mid_width=False, mid_height=False, stitch_points=True)

    for i in tqdm(indices, leave=False):
      if i % 2 == 0:
        left_idx = sig_len - 1 - i
        right_idx = i
      else:
        left_idx = i
        right_idx = sig_len - 1 - i

      left_page = sig_slice[left_idx]
      right_page = sig_slice[right_idx]

      new_page = PageObject.create_blank_page(width=sheet_width, height=orig_height)

      # Left page placement: stops before (orig_width - gutter)
      matrix_left = get_page_transform(
        left_page,
        target_w=orig_width,
        target_h=orig_height,
        offset_x=0,
        is_right_page=False,
        gutter=gutter
      )
      new_page.merge_transformed_page(left_page, matrix_left)

      # Right page placement: starts after (orig_width + gutter)
      matrix_right = get_page_transform(
        right_page,
        target_w=orig_width,
        target_h=orig_height,
        offset_x=orig_width,
        is_right_page=True,
        gutter=gutter
      )
      new_page.merge_transformed_page(right_page, matrix_right)

      overlay = overlay_outer if i in (indices[0], indices[-1]) else overlay_inner
      new_page.merge_page(overlay)
      writer.add_page(new_page)

    sig_count += 1

  if output_pdf_path is None:
    output_pdf_path = input_pdf_path.replace(".pdf", f"_LandShortEdge_{sig_count-1}P_booklet.pdf")

  _finalize_and_write(writer, output_pdf_path, metadata=metadata,
                      duplex="/DuplexFlipShortEdge")

  logging.info(f"Created booklet with {sig_count-1} signatures at: {output_pdf_path}")


def cbr_to_booklet(cbr_path, output_pdf_path=None, **kwargs):
  """Wrapper function to handle CBR input directly."""
  temp_pdf = cbr_path.rsplit(".", 1)[0] + "_temp.pdf"
  try:
    pdf_book.cbr_to_temp_pdf(cbr_path, temp_pdf)
    to_booklet(input_pdf_path=temp_pdf, output_pdf_path=output_pdf_path, **kwargs)
  finally:
    if os.path.exists(temp_pdf):
      os.remove(temp_pdf)

def duplicated_booklet(input_pdf_path, output_pdf_path=None):
  # Speed - 23 min for 400 pg A3.
  from pypdf import PageObject, PdfReader, PdfWriter

  reader = PdfReader(input_pdf_path)
  writer = PdfWriter()

  # 1. Get original dimensions and page count
  num_pages = len(reader.pages)
  first_page = reader.pages[0]
  orig_width = float(first_page.mediabox.width)
  orig_height = float(first_page.mediabox.height)

  # 2. Pad PDF to a multiple of 4
  padded_pages = list(reader.pages)
  while len(padded_pages) % 4 != 0:
    blank = PageObject.create_blank_page(width=orig_width, height=orig_height)
    padded_pages.append(blank)

  total_padded = len(padded_pages)

  # 3. Create the duplicated booklet sheets
  # We iterate through sheets (each sheet represents one duplex pass)
  for i in tqdm(range(total_padded // 2)):
    # Determine Left and Right page indices for the booklet spread
    if i % 2 == 0:
      left_idx = total_padded - 1 - i
      right_idx = i
    else:
      left_idx = i
      right_idx = total_padded - 1 - i

    left_page = padded_pages[left_idx]
    right_page = padded_pages[right_idx]

    # Create a blank sheet twice as wide and twice as high (2x2 grid)
    new_page = PageObject.create_blank_page(
      width=orig_width * 2,
      height=orig_height * 2
    )

    # --- TOP ROW (Row 1) ---
    # Place left_page at (0, orig_height)
    new_page.merge_transformed_page(
      left_page, [1, 0, 0, 1, 0, orig_height]
    )
    # Place right_page at (orig_width, orig_height)
    new_page.merge_transformed_page(
      right_page, [1, 0, 0, 1, orig_width, orig_height]
    )

    # --- BOTTOM ROW (Row 2 - Duplicated) ---
    # Place left_page at (0, 0)
    new_page.merge_transformed_page(
      left_page, [1, 0, 0, 1, 0, 0]
    )
    # Place right_page at (orig_width, 0)
    new_page.merge_transformed_page(
      right_page, [1, 0, 0, 1, orig_width, 0]
    )

    writer.add_page(new_page)

  # 4. Save the result
  if output_pdf_path is None:
    output_pdf_path = input_pdf_path.replace(".pdf", "_dup_PortLongEdge_booklet.pdf")
  logging.info(f"Duplicated booklet sheet size: {orig_width * 2} x {orig_height * 2} pts. "
               f"Load matching paper and print with fit-to-page.")
  _finalize_and_write(writer, output_pdf_path, metadata=None,
                      duplex="/DuplexFlipLongEdge")
  logging.info(f"Duplicated booklet created: {output_pdf_path}")

# Example Usage:
# duplicated_booklet("my_document.pdf", "double_copy_booklet.pdf")


def two_column_page_booklet(input_pdf_path, output_pdf_path=None):
  from pypdf import PageObject, PdfReader, PdfWriter, Transformation

  reader = PdfReader(input_pdf_path)
  writer = PdfWriter()

  num_pages = len(reader.pages)
  if num_pages == 0:
    return

  first_page = reader.pages[0]
  orig_width = float(first_page.mediabox.width)
  orig_height = float(first_page.mediabox.height)

  # 1. Pad PDF to a multiple of 8 (each 2-sided sheet holds 8 pages)
  padded_pages = list(reader.pages)
  while len(padded_pages) % 8 != 0:
    blank = PageObject.create_blank_page(width=orig_width, height=orig_height)
    padded_pages.append(blank)

  total_padded = len(padded_pages)
  num_sheets = total_padded // 8

  # Dimensions for the A3-style landscape sheet
  # 1. Transpose Sheet Dimensions to Portrait
  sheet_w = orig_width * 2
  sheet_h = orig_height * 2

  for i in tqdm(range(num_sheets), desc="Generating Booklet"):
    # --- FRONT SIDE (Odd Output Page) ---
    front_page = writer.add_blank_page(width=sheet_w, height=sheet_h)

    # Indices
    idx_tl_f = total_padded - 2 - 4*i
    idx_tr_f = total_padded - 1 - 4*i
    idx_bl_f = 4*i
    idx_br_f = 4*i + 1

    # Front Rotation: 0 degrees (Facing Up)
    # TL: x=0, y=orig_height | BL: x=0, y=0 | TR: x=orig_width, y=orig_height | BR: x=orig_width, y=0
    front_page.merge_transformed_page(padded_pages[idx_tl_f], Transformation().translate(tx=0, ty=orig_height))
    front_page.merge_transformed_page(padded_pages[idx_bl_f], Transformation().translate(tx=0, ty=0))
    front_page.merge_transformed_page(padded_pages[idx_tr_f], Transformation().translate(tx=orig_width, ty=orig_height))
    front_page.merge_transformed_page(padded_pages[idx_br_f], Transformation().translate(tx=orig_width, ty=0))



    # --- BACK SIDE (Even Output Page) ---
    back_page = writer.add_blank_page(width=sheet_w, height=sheet_h)

    # Indices 
    idx_tl_b = total_padded - 3 - 4*i
    idx_tr_b = total_padded - 4 - 4*i
    idx_bl_b = 4*i + 3
    idx_br_b = 4*i + 2

    # Back Rotation: 180 degrees (Opposite direction to 0)
    # Note: rotate(180) moves coords to (-x, -y). We translate back into the positive slots.
    # Slot TL: tx=orig_width, ty=sheet_h
    back_page.merge_transformed_page(padded_pages[idx_tl_b], Transformation().rotate(180).translate(tx=orig_width, ty=sheet_h))
    # Slot BL: tx=orig_width, ty=orig_height
    back_page.merge_transformed_page(padded_pages[idx_bl_b], Transformation().rotate(180).translate(tx=orig_width, ty=orig_height))
    # Slot TR: tx=sheet_w, ty=sheet_h
    back_page.merge_transformed_page(padded_pages[idx_tr_b], Transformation().rotate(180).translate(tx=sheet_w, ty=sheet_h))
    # Slot BR: tx=sheet_w, ty=orig_height
    back_page.merge_transformed_page(padded_pages[idx_br_b], Transformation().rotate(180).translate(tx=sheet_w, ty=orig_height))

    # Add lines (separate overlay objects for front/back: never merge the
    # same source overlay twice into one page, and avoid sharing one
    # overlay object across pages where possible).
    overlay_front = get_page_separator_overlay(sheet_w, sheet_h, mid_width=True, mid_height=True)
    front_page.merge_page(overlay_front)
    overlay_back = get_page_separator_overlay(sheet_w, sheet_h, mid_width=True, mid_height=True)
    back_page.merge_page(overlay_back)


  if output_pdf_path is None:
    output_pdf_path = input_pdf_path.replace(".pdf", "_2col_PortLongEdge_booklet.pdf")
  logging.info(f"2-col booklet sheet size: {sheet_w} x {sheet_h} pts. "
               f"Load matching paper and print with fit-to-page.")
  _finalize_and_write(writer, output_pdf_path, metadata=None,
                      duplex="/DuplexFlipLongEdge")
  logging.info(f"Booklet created: {output_pdf_path}")


if __name__ == '__main__':
  pass
  # to_booklet(input_pdf_path="/media/vvasuki/vData/text/granthasangrahaH/kAvyam/asterix/12- Asterix at the Olympic Games.pdf", output_pdf_path="/media/vvasuki/vData/text/granthasangrahaH/kAvyam/asterix/12-olympics-booklet.pdf", sig_pages=[427], signature_title="P ", metadata={"title": "अयोध्या-काण्डम् १", "author": "वाल्मीकिः"})
  # cbr_to_booklet(cbr_path="/media/vvasuki/vData/text/granthasangrahaH/kAvyam/asterix/13- Asterix and the Laurel Wreath - (CC).cbr", output_pdf_path="/media/vvasuki/vData/text/granthasangrahaH/kAvyam/asterix/13-laurel-booklet.pdf", sig_pages=[427], signature_title="P ")
  to_booklet(input_pdf_path="/media/vvasuki/vData/text/granthasangrahaH/kAvyam/asterix/(Asterix Comic) Rene Goscinny, Albert Uderzo - Operation Getafix_ The Book of the Film -Hodder Children's Books (1997).pdf", output_pdf_path="/media/vvasuki/vData/text/granthasangrahaH/kAvyam/asterix/37-op-getafix-booklet.pdf", sig_pages=[427], signature_title="P ")

  # two_column_page_booklet(input_pdf_path="/media/vvasuki/vData/text/granthasangrahaH/kAvyam/asterix/12- Asterix at the Olympic Games.pdf", output_pdf_path="/media/vvasuki/vData/text/granthasangrahaH/kAvyam/asterix/12-olympics-booklet.pdf")