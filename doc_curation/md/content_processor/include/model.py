class Include(object):
  def __init__(
    self,
    url,
    field_names=None,
    classes=None,
    title=None,
    h1_level=2,
    extra_attributes="",
    include_title=None,
    collapsed=False,
    unfilled=False,
    body=" ",
  ):
    self.url = url
    self.field_names = field_names
    self.classes = classes
    self.title = title
    self.h1_level = h1_level
    self.extra_attributes = extra_attributes
    self.include_title = include_title
    self.collapsed = collapsed
    self.unfilled = unfilled
    self.body = body

  def to_html_str(self):
    cls_tokens = ["js_include"]
    if self.classes:
      cls_tokens.extend(c for c in self.classes if c and c not in cls_tokens)
    if self.collapsed and "collapsed" not in cls_tokens:
      cls_tokens.append("collapsed")

    attrs = [f'class="{" ".join(cls_tokens)}"', f'url="{self.url}"']
    if self.h1_level is not None:
      attrs.append(f'newLevelForH1="{int(self.h1_level)}"' if isinstance(self.h1_level, int) else f'newLevelForH1="{self.h1_level}"')

    if self.title == "FILE_TITLE":
      attrs.append('includeTitle="true"')
    else:
      if self.include_title is not None:
        it_val = str(self.include_title).lower() if isinstance(self.include_title, bool) else str(self.include_title)
        attrs.append(f'includeTitle="{it_val}"')
      if self.title is not None:
        attrs.append(f'title="{self.title}"')

    if self.field_names is not None:
      attrs.append(f'fieldNames="{",".join(self.field_names)}"')
    if self.unfilled:
      attrs.append("unfilled")
    extra = (self.extra_attributes or "").strip()
    if extra:
      attrs.append(extra)

    body_str = " " if self.body is None else self.body
    return f'<div {" ".join(attrs)}>{body_str}</div>'
