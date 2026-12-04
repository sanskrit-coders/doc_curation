import regex
from indic_transliteration.sanscript.schemes.brahmic import accent

CSS_PATH = "/home/vvasuki/gitland/sanskrit-coders/doc_curation/doc_curation/ebook/epub_style.css"
OUT_PATH_BASE = "/home/vvasuki/gitland/sanskrit/raw_etexts/mixed/vv_ebook_pub/"
appendix_dg = "/home/vvasuki/gitland/sanskrit/sanskrit.github.io/content/groups/dyuganga/_index.md"


def add_dependent_svaras_linewise(text: str) -> str:
  """Add dependent svaras (default ॒ / ᳜) alongside existing US accents (᳓ / ᳙) line-by-line."""
  out_lines = []
  for line in text.splitlines(keepends=True):
    if "᳓" in line or "᳙" in line:
      parts = regex.split(r"(\+\+\+\(.+?\)\+\+\+|[→|\[\]])", line)
      new_parts = []
      for part in parts:
        if part in ("→", "|", "[", "]"):
          new_parts.append(part)
        elif part.startswith("+++(") and part.endswith(")+++"):
          new_parts.append(part)
        else:
          new_parts.append(accent.add_dependent_accents(part, pauses=r"[।॥\n,;]+"))
      line = "".join(new_parts)
    out_lines.append(line)
  return "".join(out_lines)
