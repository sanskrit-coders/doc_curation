//! Pure text cleaning, Telugu akṣara tokenization, banded DP alignment, and
//! accented Telugu/Devanāgarī rendering for `doc_curation.pdf.ocr.vedic_accent_cv`.

use fancy_regex::Regex as FRegex;
use regex::Regex;
use std::collections::BTreeMap;
use std::sync::OnceLock;

pub const SVARA_ANUDATTA: &str = "\u{0952}";
pub const SVARA_SVARITA: &str = "\u{0951}";
pub const SVARA_DIRGHA_SVARITA: &str = "\u{1CDA}";

fn is_telugu_consonant(ch: char) -> bool {
  ('\u{0C15}'..='\u{0C39}').contains(&ch) || ('\u{0C58}'..='\u{0C5A}').contains(&ch)
}

fn is_telugu_vowel(ch: char) -> bool {
  ('\u{0C05}'..='\u{0C14}').contains(&ch) || ch == '\u{0C60}' || ch == '\u{0C61}'
}

fn is_telugu_matra(ch: char) -> bool {
  ('\u{0C3E}'..='\u{0C4C}').contains(&ch)
    || matches!(ch, '\u{0C55}' | '\u{0C56}' | '\u{0C62}' | '\u{0C63}')
}

fn is_telugu_mod(ch: char) -> bool {
  matches!(ch, '\u{0C00}' | '\u{0C01}' | '\u{0C02}' | '\u{0C03}' | '\u{1CF6}')
}

fn is_telugu_digit(ch: char) -> bool {
  ('\u{0C66}'..='\u{0C6F}').contains(&ch)
}

const TELUGU_VIRAMA: char = '\u{0C4D}';
const TELUGU_AVAGRAHA: char = '\u{0C3D}';

fn suspect_text_re() -> &'static FRegex {
  static R: OnceLock<FRegex> = OnceLock::new();
  R.get_or_init(|| {
    FRegex::new(
      r"[A-Za-z]|(?<=[\u{0C05}-\u{0C4D}])\u{0C6F}(?=[\u{0C05}-\u{0C4D}])|\u{0C2B}[\u{0C41}\u{0C42}]|\u{0C1C}\u{0C4D}\u{0C15}|\u{0C2E}\u{0C38}\u{0C4D}\u{0C24}\u{0C4D}\u{0C30}|\u{0C25}\u{0C43}|\u{0C38}\u{0C4D}\u{0C26}\u{0C3F}|\u{0C30}\u{0C4D}\u{0C32}",
    )
    .unwrap()
  })
}

#[derive(Clone, Debug)]
pub struct Token {
  pub text: String,
  pub kind: String,
  pub space_before: bool,
  pub pred_w: f64,
  pub split_ok: bool,
}

#[derive(Clone, Debug)]
pub struct VisualUnit {
  pub line: usize,
  pub x0: f64,
  pub x1: f64,
  pub w: f64,
  pub gap_before: f64,
  pub space_before: bool,
  pub line_start: bool,
  pub is_d1: bool,
  pub is_d2: bool,
  pub accent_marks: Vec<String>,
}

pub fn clean_drive_markdown(raw: &str) -> String {
  let esc_re = Regex::new(r"\\([!*\|\[\]_~`#>-])").unwrap();
  let bold_re = Regex::new(r"\*\*([^*]+?)\*\*").unwrap();
  let speck_re = Regex::new(r"^[>\s|!1IlL24.,\-/\\]+$").unwrap();

  let mut s = esc_re.replace_all(raw, "$1").to_string();
  s = bold_re.replace_all(&s, "$1").to_string();
  s = s.replace("**", "");
  let mut lines = Vec::new();
  for ln in s.lines() {
    let st = ln.trim();
    if st.is_empty() {
      continue;
    }
    if speck_re.is_match(st) && !st.chars().any(|c| ('\u{0C00}'..='\u{0C7F}').contains(&c)) {
      continue;
    }
    lines.push(st.to_string());
  }
  lines.join("\n")
}

pub fn tokenize_telugu_aksaras(text: &str) -> Vec<Token> {
  let chars: Vec<char> = text.chars().collect();
  let n = chars.len();
  let mut tokens: Vec<Token> = Vec::new();
  let mut i = 0usize;
  let mut space_before = false;

  while i < n {
    let ch = chars[i];
    if ch.is_whitespace() {
      space_before = true;
      i += 1;
      continue;
    }
    if i + 1 < n {
      let pair = [ch, chars[i + 1]];
      if matches!(
        pair,
        ['|', '|'] | ['॥', _] if pair == ['|', '|']
      ) || pair == ['I', 'I']
        || pair == ['|', '।']
        || pair == ['।', '|']
      {
        tokens.push(Token {
          text: "॥".into(),
          kind: "d2".into(),
          space_before,
          pred_w: 20.0,
          split_ok: true,
        });
        space_before = false;
        i += 2;
        continue;
      }
      if ch == '॥' && chars[i + 1] == '॥' {
        tokens.push(Token {
          text: "॥".into(),
          kind: "d2".into(),
          space_before,
          pred_w: 20.0,
          split_ok: true,
        });
        space_before = false;
        i += 2;
        continue;
      }
    }
    if matches!(ch, '|' | '।' | '॥' | '!') {
      let kind = if ch == '॥' { "d2" } else { "d1" };
      tokens.push(Token {
        text: if kind == "d2" { "॥" } else { "।" }.into(),
        kind: kind.into(),
        space_before,
        pred_w: if kind == "d2" { 18.0 } else { 7.0 },
        split_ok: kind == "d2",
      });
      space_before = false;
      i += 1;
      continue;
    }
    if is_telugu_digit(ch) || ch.is_ascii_digit() {
      tokens.push(Token {
        text: ch.to_string(),
        kind: "num".into(),
        space_before,
        pred_w: 38.0,
        split_ok: false,
      });
      space_before = false;
      i += 1;
      continue;
    }
    if is_telugu_consonant(ch) || is_telugu_vowel(ch) {
      let mut j = i + 1;
      let mut has_ottu = false;
      if is_telugu_consonant(ch) {
        while j + 1 < n && chars[j] == TELUGU_VIRAMA && is_telugu_consonant(chars[j + 1]) {
          has_ottu = true;
          j += 2;
        }
        if j < n && chars[j] == TELUGU_VIRAMA {
          j += 1;
        }
      }
      while j < n && is_telugu_matra(chars[j]) {
        j += 1;
      }
      let mut has_mod = false;
      while j < n && is_telugu_mod(chars[j]) {
        has_mod = true;
        j += 1;
      }
      let tok: String = chars[i..j].iter().collect();
      let mut pw = 40.0;
      if has_ottu {
        pw += 16.0;
      }
      if tok
        .chars()
        .any(|c| matches!(c, '\u{0C3E}' | '\u{0C4A}' | '\u{0C4B}' | '\u{0C4C}'))
      {
        pw += 26.0;
      } else if tok
        .chars()
        .any(|c| matches!(c, '\u{0C46}' | '\u{0C47}' | '\u{0C48}'))
      {
        pw += 14.0;
      } else if tok.chars().any(|c| {
        matches!(c, '\u{0C3F}' | '\u{0C40}' | '\u{0C41}' | '\u{0C42}' | '\u{0C43}')
      }) {
        pw += 6.0;
      }
      if tok.contains('య') {
        pw += 28.0;
      } else if tok
        .chars()
        .any(|c| matches!(c, 'మ' | 'భ' | 'ష' | 'స' | 'వ' | 'హ'))
      {
        pw += 12.0;
      }
      if has_mod {
        pw += 20.0;
      }
      let split_ok = has_mod
        || tok.chars().any(|c| {
          matches!(
            c,
            '\u{0C3E}'
              | '\u{0C43}'
              | '\u{0C44}'
              | '\u{0C46}'
              | '\u{0C47}'
              | '\u{0C48}'
              | '\u{0C4A}'
              | '\u{0C4B}'
              | '\u{0C4C}'
          )
        })
        || ["్య", "్మ", "్న", "్వ", "్ర", "్స"]
          .iter()
          .any(|sub| tok.contains(sub));
      tokens.push(Token {
        text: tok,
        kind: "ak".into(),
        space_before,
        pred_w: pw,
        split_ok,
      });
      space_before = false;
      i = j;
      continue;
    }
    if is_telugu_mod(ch) || is_telugu_matra(ch) {
      if !tokens.is_empty() && !space_before {
        let last = tokens.last_mut().unwrap();
        last.text.push(ch);
        last.pred_w += 16.0;
        last.split_ok = true;
      } else {
        tokens.push(Token {
          text: ch.to_string(),
          kind: "other".into(),
          space_before,
          pred_w: 24.0,
          split_ok: false,
        });
      }
      space_before = false;
      i += 1;
      continue;
    }
    if ch == TELUGU_AVAGRAHA {
      tokens.push(Token {
        text: ch.to_string(),
        kind: "other".into(),
        space_before,
        pred_w: 30.0,
        split_ok: false,
      });
      space_before = false;
      i += 1;
      continue;
    }
    tokens.push(Token {
      text: ch.to_string(),
      kind: "other".into(),
      space_before,
      pred_w: 20.0,
      split_ok: false,
    });
    space_before = false;
    i += 1;
  }
  tokens
}

pub fn align_tokens_to_units(
  tokens: &[Token],
  units: &[VisualUnit],
) -> Result<(f64, Vec<(usize, usize, usize, usize, String)>), String> {
  let n = tokens.len();
  let m = units.len();
  if n == 0 && m == 0 {
    return Ok((0.0, Vec::new()));
  }
  let inf = 1e12f64;
  let mut dp = vec![vec![inf; m + 1]; n + 1];
  let mut bp: Vec<Vec<Option<(usize, usize, &'static str)>>> = vec![vec![None; m + 1]; n + 1];
  dp[0][0] = 0.0;

  let kind_id = |k: &str| -> u8 {
    match k {
      "ak" => 0,
      "num" => 1,
      "d1" => 2,
      "d2" => 3,
      _ => 4,
    }
  };
  let t_kind: Vec<u8> = tokens.iter().map(|t| kind_id(&t.kind)).collect();
  let t_pw: Vec<f64> = tokens.iter().map(|t| t.pred_w).collect();
  let t_sb: Vec<bool> = tokens.iter().map(|t| t.space_before).collect();
  let t_sok: Vec<bool> = tokens.iter().map(|t| t.split_ok).collect();
  let t_skip_c: Vec<f64> = t_kind
    .iter()
    .map(|&k| if matches!(k, 0 | 1 | 3) { 22.0 } else { 6.0 })
    .collect();
  let pair_pw: Vec<f64> = (0..n.saturating_sub(1)).map(|i| t_pw[i] + t_pw[i + 1]).collect();
  let pair_has_d: Vec<bool> = (0..n.saturating_sub(1))
    .map(|i| matches!(t_kind[i], 2 | 3) || matches!(t_kind[i + 1], 2 | 3))
    .collect();

  let u_skip_c: Vec<f64> = units
    .iter()
    .map(|u| {
      if !u.accent_marks.is_empty() {
        44.0
      } else if u.w <= 14.0 {
        6.0
      } else {
        26.0
      }
    })
    .collect();

  #[derive(Clone, Copy)]
  struct SegDesc {
    ku: usize,
    vis_w: f64,
    sb_j: bool,
    s_pen: f64,
    is_v_d1: bool,
    is_v_d2: bool,
    pen_no_sok: f64,
    pen_sok: f64,
  }
  let mut u_segs: Vec<Vec<SegDesc>> = vec![Vec::new(); m];
  for j in 0..m {
    let s_pen = if units[j].space_before && !units[j].line_start && units[j].gap_before >= 20.0 {
      5.0
    } else {
      0.0
    };
    let sb_j = units[j].space_before || units[j].line_start;
    let d1_j = units[j].is_d1;
    let d2_j = units[j].is_d2;
    u_segs[j].push(SegDesc {
      ku: 1,
      vis_w: units[j].x1 - units[j].x0,
      sb_j,
      s_pen,
      is_v_d1: d1_j,
      is_v_d2: d2_j,
      pen_no_sok: 0.0,
      pen_sok: 0.0,
    });
    if j + 1 < m && units[j + 1].line == units[j].line && units[j + 1].gap_before <= 25.0 {
      let is_v_d2 = d1_j && units[j + 1].is_d1;
      let gap_p2 = if is_v_d2 {
        0.0
      } else {
        (units[j + 1].gap_before - 7.0).max(0.0) * 0.6
      };
      let base_p2 = if is_v_d2 { 0.0 } else { 7.5 };
      let sok_p2 = if is_v_d2 { 0.0 } else { 1.0 };
      u_segs[j].push(SegDesc {
        ku: 2,
        vis_w: units[j + 1].x1 - units[j].x0,
        sb_j,
        s_pen,
        is_v_d1: false,
        is_v_d2,
        pen_no_sok: base_p2 + gap_p2,
        pen_sok: sok_p2 + gap_p2,
      });
      if j + 2 < m && units[j + 2].line == units[j].line && units[j + 2].gap_before <= 25.0 {
        let mg = units[j + 1].gap_before.max(units[j + 2].gap_before);
        let gp3 = (mg - 5.0).max(0.0) * 0.8;
        u_segs[j].push(SegDesc {
          ku: 3,
          vis_w: units[j + 2].x1 - units[j].x0,
          sb_j,
          s_pen,
          is_v_d1: false,
          is_v_d2: false,
          pen_no_sok: 12.0 + gp3,
          pen_sok: 5.0 + gp3,
        });
      }
    }
  }

  let band = 45usize.max((0.28 * (n.max(m) as f64)) as usize);
  let ratio = (m as f64) / (n.max(1) as f64);
  for i in 0..=n {
    let j_center = ((i as f64) * ratio) as usize;
    let j_lo = j_center.saturating_sub(band);
    let j_hi = m.min(j_center + band);
    let has_next1 = i < n;
    let has_next2 = i + 2 <= n;
    for j in j_lo..=j_hi {
      let cur = dp[i][j];
      if cur >= inf {
        continue;
      }
      if has_next1 {
        let nc = cur + t_skip_c[i];
        if nc < dp[i + 1][j] {
          dp[i + 1][j] = nc;
          bp[i + 1][j] = Some((i, j, "skip_t"));
        }
      }
      if j < m {
        let nc = cur + u_skip_c[j];
        if nc < dp[i][j + 1] {
          dp[i][j + 1] = nc;
          bp[i][j + 1] = Some((i, j, "skip_u"));
        }
      }
      if has_next1 && j < m {
        let tk = t_kind[i];
        let tpw = t_pw[i];
        let tsb = t_sb[i];
        let tsok = t_sok[i];
        for seg in &u_segs[j] {
          let dw = (seg.vis_w - tpw).abs();
          let dw_c = dw.min(42.0);
          let mut cost = dw * 0.05 + (dw_c * dw_c) * 0.0025;
          if tsb {
            if !seg.sb_j {
              cost += 5.0;
            }
          } else {
            cost += seg.s_pen;
          }
          if tk == 3 {
            cost += if seg.is_v_d2 {
              -20.0
            } else if seg.is_v_d1 {
              12.0
            } else {
              45.0
            };
          } else if tk == 2 {
            cost += if seg.is_v_d1 {
              -16.0
            } else if seg.is_v_d2 {
              14.0
            } else {
              35.0
            };
          } else if tk <= 1 {
            if seg.is_v_d1 || seg.is_v_d2 {
              cost += 45.0;
            }
          } else if seg.is_v_d1 || seg.is_v_d2 {
            cost += 8.0;
          } else if seg.vis_w > 45.0 {
            cost += 12.0;
          }
          if seg.ku > 1 {
            cost += if tsok { seg.pen_sok } else { seg.pen_no_sok };
          }
          let nc = cur + cost;
          if nc < dp[i + 1][j + seg.ku] {
            dp[i + 1][j + seg.ku] = nc;
            let op_name = match seg.ku {
              1 => "m_1_1",
              2 => "m_1_2",
              _ => "m_1_3",
            };
            bp[i + 1][j + seg.ku] = Some((i, j, op_name));
          }
        }
      }
      if has_next2 && j < m {
        let seg = u_segs[j][0];
        if !(seg.is_v_d1 || seg.is_v_d2) {
          let dw = (seg.vis_w - pair_pw[i]).abs();
          let dw_c = dw.min(42.0);
          let mut cost = dw * 0.05 + (dw_c * dw_c) * 0.0025 + 6.0;
          if t_sb[i] {
            if !seg.sb_j {
              cost += 5.0;
            }
          } else {
            cost += seg.s_pen;
          }
          if pair_has_d[i] {
            cost += 25.0;
          }
          if seg.vis_w < 58.0 {
            cost += 10.0;
          }
          let nc = cur + cost;
          if nc < dp[i + 2][j + 1] {
            dp[i + 2][j + 1] = nc;
            bp[i + 2][j + 1] = Some((i, j, "m_2_1"));
          }
        }
      }
    }
  }

  let mut ops = Vec::new();
  let mut i = n;
  let mut j = m;
  while i > 0 || j > 0 {
    let Some((pi, pj, op)) = bp[i][j] else {
      return Err(format!(
        "DP alignment failed to reach (0, 0) from ({i}, {j}) with n={n}, m={m}"
      ));
    };
    ops.push((pi, i, pj, j, op.to_string()));
    i = pi;
    j = pj;
  }
  ops.reverse();
  Ok((dp[n][m], ops))
}

fn attach_accent_to_token(tok_text: &str, mark: &str) -> String {
  if mark.is_empty()
    || !tok_text
      .chars()
      .any(|c| is_telugu_consonant(c) || is_telugu_vowel(c))
  {
    return tok_text.to_string();
  }
  format!("{tok_text}{mark}")
}

#[derive(Clone, Debug)]
pub struct RenderedOutput {
  pub out_lines: Vec<(usize, String, String)>,
  pub skipped_token_indices: Vec<usize>,
  pub skipped_unit_indices: Vec<usize>,
  pub flags: Vec<(usize, Vec<String>)>,
}

pub fn render_accented_lines(
  tokens: &[Token],
  units: &[VisualUnit],
  ops: &[(usize, usize, usize, usize, String)],
  n_lines: usize,
  replace_dirgha_svarita: bool,
) -> RenderedOutput {
  let mut line_items: Vec<Vec<String>> = vec![Vec::new(); n_lines];
  let mut skipped_token_indices = Vec::new();
  let mut skipped_unit_indices = Vec::new();
  let mut suspect_lines: BTreeMap<usize, Vec<String>> = BTreeMap::new();

  let mut flag_line = |line_num: usize, reason: String| {
    let entry = suspect_lines.entry(line_num).or_default();
    if !entry.contains(&reason) {
      entry.push(reason);
    }
  };

  for (t0, t1, u0, u1, op) in ops {
    if op == "skip_t" {
      skipped_token_indices.push(*t0);
      if tokens[*t0].kind == "ak" {
        let near_line = if units.is_empty() {
          1
        } else {
          units[(*u0).min(units.len() - 1)].line + 1
        };
        flag_line(near_line, format!("skipped_token:{}", tokens[*t0].text));
      }
      continue;
    }
    if op == "skip_u" {
      let u = &units[*u0];
      if !u.accent_marks.is_empty() || u.w > 15.0 {
        skipped_unit_indices.push(*u0);
        flag_line(
          u.line + 1,
          format!("skipped_unit:w={},acc={}", u.w, u.accent_marks.len()),
        );
      }
      continue;
    }
    let li = units[*u0].line;
    let marks: Vec<&str> = units[*u0..*u1]
      .iter()
      .flat_map(|u| u.accent_marks.iter().map(|s| s.as_str()))
      .collect();
    let mark = if marks.is_empty() {
      ""
    } else if marks.contains(&"||") {
      SVARA_DIRGHA_SVARITA
    } else if marks.contains(&"|") {
      SVARA_SVARITA
    } else {
      SVARA_ANUDATTA
    };
    let ts = &tokens[*t0..*t1];
    if ts.len() == 1 {
      if ts[0].space_before && !line_items[li].is_empty() {
        line_items[li].push(" ".to_string());
      }
      line_items[li].push(attach_accent_to_token(&ts[0].text, mark));
    } else {
      if ts[0].space_before && !line_items[li].is_empty() {
        line_items[li].push(" ".to_string());
      }
      line_items[li].push(attach_accent_to_token(&ts[0].text, mark));
      if ts[1].space_before {
        line_items[li].push(" ".to_string());
      }
      line_items[li].push(ts[1].text.clone());
    }
  }

  let mut out_lines = Vec::with_capacity(n_lines);
  for li in 0..n_lines {
    let te = line_items[li].concat().trim().to_string();
    let mut deva = sanscript::transliterate_named(&te, "telugu", "devanagari")
      .unwrap_or_else(|| te.clone());
    if replace_dirgha_svarita {
      deva = deva.replace(SVARA_DIRGHA_SVARITA, SVARA_SVARITA);
    }
    if let Ok(Some(m)) = suspect_text_re().find(&te) {
      flag_line(li + 1, format!("suspect_text:{}", m.as_str()));
    }
    out_lines.push((li + 1, te, deva));
  }

  let flags = suspect_lines.into_iter().collect();
  RenderedOutput {
    out_lines,
    skipped_token_indices,
    skipped_unit_indices,
    flags,
  }
}

#[derive(Clone, Debug)]
pub struct AccentBox {
  pub x: usize,
  pub y: usize,
  pub w: usize,
  pub h: usize,
  pub cx: f64,
  pub cy: f64,
  pub area: usize,
}

#[derive(Clone, Debug)]
pub struct LineAccents {
  pub py: usize,
  pub bars: Vec<AccentBox>,
  pub dbars: Vec<AccentBox>,
  pub unders: Vec<AccentBox>,
}

#[derive(Clone, Debug)]
pub struct PageAccentResult {
  pub angle: f64,
  pub peaks: Vec<usize>,
  pub lines: Vec<LineAccents>,
  pub n_bars: usize,
  pub n_dbars: usize,
  pub n_unders: usize,
  pub rule_ys: Vec<usize>,
  pub has_center_divider: bool,
  pub gray_rot: image::GrayImage,
  pub clean_bw: image::GrayImage,
}

#[derive(Clone, Debug)]
struct CcStat {
  x0: usize,
  y0: usize,
  x1: usize,
  y1: usize,
  area: usize,
  sum_x: f64,
  sum_y: f64,
}

fn compute_cc_stats(labels: &image::ImageBuffer<image::Luma<u32>, Vec<u32>>) -> Vec<CcStat> {
  let (w, h) = (labels.width() as usize, labels.height() as usize);
  let mut max_lbl = 0u32;
  for &v in labels.as_raw() {
    if v > max_lbl {
      max_lbl = v;
    }
  }
  let mut stats = vec![
    CcStat {
      x0: usize::MAX,
      y0: usize::MAX,
      x1: 0,
      y1: 0,
      area: 0,
      sum_x: 0.0,
      sum_y: 0.0,
    };
    max_lbl as usize + 1
  ];
  for y in 0..h {
    for x in 0..w {
      let cid = labels.get_pixel(x as u32, y as u32)[0] as usize;
      if cid == 0 {
        continue;
      }
      let s = &mut stats[cid];
      if x < s.x0 { s.x0 = x; }
      if x + 1 > s.x1 { s.x1 = x + 1; }
      if y < s.y0 { s.y0 = y; }
      if y + 1 > s.y1 { s.y1 = y + 1; }
      s.area += 1;
      s.sum_x += x as f64;
      s.sum_y += y as f64;
    }
  }
  stats
}

pub fn deskew_and_clean(
  gray: &image::GrayImage,
  threshold_floor: u8,
) -> (image::GrayImage, image::GrayImage, f64, Vec<usize>, bool) {
  use image::imageops::{resize, FilterType};
  use image::{GrayImage, Luma};
  use imageproc::contrast::otsu_level;
  use imageproc::geometric_transformations::{rotate_about_center, Interpolation};
  use imageproc::region_labelling::{connected_components, Connectivity};

  let (w, h) = (gray.width() as usize, gray.height() as usize);
  let otsu = otsu_level(gray);
  let cut = otsu.max(threshold_floor);

  let mut bw0 = GrayImage::new(w as u32, h as u32);
  for (i, &px) in gray.as_raw().iter().enumerate() {
    bw0.as_mut()[i] = if px < cut { 255 } else { 0 };
  }

  let sw = (w / 3).max(1) as u32;
  let sh = (h / 3).max(1) as u32;
  let small = resize(&bw0, sw, sh, FilterType::Nearest);
  let mut best_angle = 0.0f64;
  let mut best_score = -1.0f64;
  let mut ang = -2.5f64;
  while ang <= 2.51 {
    // OpenCV getRotationMatrix2D(+ang) is CCW, whereas imageproc::rotate_about_center(+theta) is CW.
    let rot = rotate_about_center(
      &small,
      (-ang).to_radians() as f32,
      Interpolation::Nearest,
      Luma([0u8]),
    );
    let mut score = 0.0f64;
    for y in 0..sh {
      let mut row_sum = 0i64;
      for x in 0..sw {
        if rot.get_pixel(x, y)[0] > 0 {
          row_sum += 1;
        }
      }
      score += (row_sum * row_sum) as f64;
    }
    if score > best_score {
      best_score = score;
      best_angle = ang;
    }
    ang += 0.15;
  }

  let gray_rot = rotate_about_center(
    gray,
    (-best_angle).to_radians() as f32,
    Interpolation::Bilinear,
    Luma([255u8]),
  );
  let mut bw = GrayImage::new(w as u32, h as u32);
  for (i, &px) in gray_rot.as_raw().iter().enumerate() {
    bw.as_mut()[i] = if px < cut { 255 } else { 0 };
  }

  let labels = connected_components(&bw, Connectivity::Eight, Luma([0u8]));
  let stats = compute_cc_stats(&labels);
  let mut rule_ys = Vec::new();
  let mut has_center_divider = false;
  let mut keep = vec![true; stats.len()];
  keep[0] = false;

  for (cid, s) in stats.iter().enumerate().skip(1) {
    if s.area == 0 {
      keep[cid] = false;
      continue;
    }
    let cw = s.x1 - s.x0;
    let ch = s.y1 - s.y0;
    if (cw as f64) > 0.25 * (w as f64)
      && ch <= 24
      && (s.y0 as f64) > 0.18 * (h as f64)
      && (s.y0 as f64) < 0.95 * (h as f64)
    {
      rule_ys.push(s.y0 + ch / 2);
    }
    if (ch as f64) > 0.25 * (h as f64)
      && cw <= 25
      && (s.x0 as f64) >= 0.42 * (w as f64)
      && (s.x0 as f64) <= 0.58 * (w as f64)
    {
      has_center_divider = true;
    }
    let margin_crease = cw <= 12
      && (ch as f64) > 0.04 * (h as f64)
      && ((s.x0 as f64) < 0.14 * (w as f64) || (s.x1 as f64) > 0.89 * (w as f64));
    let bad = s.area < 8
      || (ch as f64) > 0.08 * (h as f64)
      || (cw as f64) > 0.25 * (w as f64)
      || (s.x0 as f64) < 0.09 * (w as f64)
      || (s.x1 as f64) > 0.945 * (w as f64)
      || margin_crease;
    if bad {
      keep[cid] = false;
    }
  }

  let mut clean_bw = GrayImage::new(w as u32, h as u32);
  for (i, &lbl) in labels.as_raw().iter().enumerate() {
    if lbl > 0 && keep[lbl as usize] {
      clean_bw.as_mut()[i] = 1;
    }
  }
  (gray_rot, clean_bw, best_angle, rule_ys, has_center_divider)
}

fn is_bimodal_double_bar(
  labels: &image::ImageBuffer<image::Luma<u32>, Vec<u32>>,
  cid: u32,
  x0: usize,
  y0: usize,
  cw: usize,
  ch: usize,
) -> bool {
  if cw < 11 || cw > 26 || (ch as f64 / cw as f64) < 1.32 {
    return false;
  }
  let mut col_sums = vec![0usize; cw];
  for dy in 0..ch {
    for dx in 0..cw {
      if labels.get_pixel((x0 + dx) as u32, (y0 + dy) as u32)[0] == cid {
        col_sums[dx] += 1;
      }
    }
  }
  for k in 2..cw.saturating_sub(2) {
    let lp = *col_sums[..k].iter().max().unwrap_or(&0);
    let rp = *col_sums[k + 1..].iter().max().unwrap_or(&0);
    let min_peak = lp.min(rp);
    if (min_peak as f64) < 0.55 * (ch as f64) {
      continue;
    }
    if (col_sums[k] as f64) <= 0.60 * (min_peak as f64) {
      return true;
    }
  }
  false
}

fn merge_vertical_bar_fragments(mut frags: Vec<AccentBox>) -> Vec<AccentBox> {
  if frags.len() <= 1 {
    return frags;
  }
  frags.sort_by(|a, b| a.y.cmp(&b.y).then(a.cx.partial_cmp(&b.cx).unwrap()));
  let mut used = vec![false; frags.len()];
  let mut merged = Vec::new();
  for i in 0..frags.len() {
    if used[i] {
      continue;
    }
    let mut cur = frags[i].clone();
    used[i] = true;
    loop {
      let mut changed = false;
      for j in 0..frags.len() {
        if used[j] {
          continue;
        }
        let b = &frags[j];
        let gap = b.y as isize - (cur.y + cur.h) as isize;
        if (-2..=6).contains(&gap) && (b.cx - cur.cx).abs() <= 2.5 && cur.w.max(b.w) <= 8 {
          let x0 = cur.x.min(b.x);
          let y0 = cur.y.min(b.y);
          let x1 = (cur.x + cur.w).max(b.x + b.w);
          let y1 = (cur.y + cur.h).max(b.y + b.h);
          cur = AccentBox {
            x: x0,
            y: y0,
            w: x1 - x0,
            h: y1 - y0,
            cx: (x0 + x1) as f64 / 2.0,
            cy: (y0 + y1) as f64 / 2.0,
            area: cur.area + b.area,
          };
          used[j] = true;
          changed = true;
        }
      }
      if !changed {
        break;
      }
    }
    merged.push(cur);
  }
  merged
}

fn merge_horizontal_unders(mut unders: Vec<AccentBox>) -> Vec<AccentBox> {
  if unders.len() <= 1 {
    return unders;
  }
  unders.sort_by_key(|u| u.x);
  let mut merged: Vec<AccentBox> = Vec::new();
  for u in unders {
    if let Some(prev) = merged.last_mut() {
      let gap = u.x as isize - (prev.x + prev.w) as isize;
      let tot_w = (u.x + u.w) - prev.x;
      if (-2..=6).contains(&gap) && (u.cy - prev.cy).abs() <= 4.0 && tot_w <= 52 {
        let x0 = prev.x.min(u.x);
        let y0 = prev.y.min(u.y);
        let x1 = (prev.x + prev.w).max(u.x + u.w);
        let y1 = (prev.y + prev.h).max(u.y + u.h);
        *prev = AccentBox {
          x: x0,
          y: y0,
          w: x1 - x0,
          h: y1 - y0,
          cx: (x0 + x1) as f64 / 2.0,
          cy: (y0 + y1) as f64 / 2.0,
          area: prev.area + u.area,
        };
        continue;
      }
    }
    merged.push(u);
  }
  merged
}

fn find_body_lines(bw: &image::GrayImage, stats: &[CcStat]) -> Vec<usize> {
  let (w, h) = (bw.width() as usize, bw.height() as usize);
  let mut proj = vec![0.0f64; h];
  for y in 0..h {
    let mut s = 0usize;
    for x in 0..w {
      if bw.get_pixel(x as u32, y as u32)[0] > 0 {
        s += 1;
      }
    }
    proj[y] = s as f64;
  }
  let sigma = 7.0f64;
  let rad = 21isize;
  let kernel: Vec<f64> = (-rad..=rad)
    .map(|k| (-((k as f64) * (k as f64)) / (2.0 * sigma * sigma)).exp())
    .collect();
  let ksum: f64 = kernel.iter().sum();
  let mut s_proj = vec![0.0f64; h];
  for y in 0..h {
    let mut acc = 0.0f64;
    for (ki, &kv) in kernel.iter().enumerate() {
      let yy = (y as isize + ki as isize - rad).clamp(0, h as isize - 1) as usize;
      acc += proj[yy] * kv;
    }
    s_proj[y] = acc / ksum;
  }
  let max_s = s_proj.iter().copied().fold(0.0, f64::max);
  if max_s == 0.0 {
    return Vec::new();
  }
  let min_prom = max_s * 0.10;
  let mut cand = Vec::new();
  for y in 1..h.saturating_sub(1) {
    if s_proj[y] > s_proj[y - 1] && s_proj[y] >= s_proj[y + 1] && s_proj[y] >= min_prom {
      cand.push(y);
    }
  }
  cand.sort_by(|&a, &b| s_proj[b].partial_cmp(&s_proj[a]).unwrap());
  let mut kept: Vec<usize> = Vec::new();
  for p in cand {
    if kept.iter().all(|&q| p.abs_diff(q) >= 95) {
      kept.push(p);
    }
  }
  kept.sort_unstable();
  let mut peaks: Vec<usize> = kept
    .into_iter()
    .filter(|&p| p >= 165 && p + 60 <= h)
    .collect();
  while peaks.len() >= 2 && peaks[0] < 440 && (peaks[1] - peaks[0]) > 168 {
    peaks.remove(0);
  }
  if peaks.is_empty() {
    return Vec::new();
  }
  let mut p_vals: Vec<f64> = peaks.iter().map(|&p| s_proj[p]).collect();
  p_vals.sort_by(|a, b| a.partial_cmp(b).unwrap());
  let med_s = p_vals[p_vals.len() / 2];

  let mut body_peaks = Vec::new();
  for p in peaks {
    if s_proj[p] < 0.22 * med_s {
      continue;
    }
    let cross = stats
      .iter()
      .skip(1)
      .filter(|s| {
        s.area >= 45
          && s.y0 <= p + 14
          && s.y1 + 14 >= p
          && (s.y1 - s.y0) <= 95
          && ((s.x1 - s.x0) >= 10 || (s.y1 - s.y0) >= 16)
      })
      .count();
    if cross >= 2 {
      body_peaks.push(p);
    }
  }
  body_peaks
}

pub fn detect_page_accents(gray: &image::GrayImage) -> PageAccentResult {
  use image::Luma;
  use imageproc::region_labelling::{connected_components, Connectivity};

  let (gray_rot, clean_bw, angle, rule_ys, has_center_divider) = deskew_and_clean(gray, 140);
  let mut bw_nz = clean_bw.clone();
  for px in bw_nz.as_mut() {
    *px = if *px > 0 { 255 } else { 0 };
  }
  let labels = connected_components(&bw_nz, Connectivity::Eight, Luma([0u8]));
  let stats = compute_cc_stats(&labels);
  let peaks = find_body_lines(&clean_bw, &stats);

  let glyph_cids: Vec<usize> = stats
    .iter()
    .enumerate()
    .skip(1)
    .filter(|(_, s)| {
      let cw = s.x1.saturating_sub(s.x0);
      let ch = s.y1.saturating_sub(s.y0);
      s.area >= 85 && cw >= 10 && (10..=95).contains(&ch)
    })
    .map(|(cid, _)| cid)
    .collect();

  let mut lines_out = Vec::new();
  let mut tot_bars = 0usize;
  let mut tot_dbars = 0usize;
  let mut tot_unders = 0usize;

  for (li, &py) in peaks.iter().enumerate() {
    let next_py = peaks.get(li + 1).copied().unwrap_or(99999);
    let line_glyphs: Vec<usize> = glyph_cids
      .iter()
      .copied()
      .filter(|&cid| {
        let s = &stats[cid];
        s.y0 <= py + 26 && s.y1 + 20 >= py
      })
      .collect();
    let has_core_support = |x0: usize, x1: usize| -> bool {
      let sum_area: usize = line_glyphs
        .iter()
        .filter(|&&cid| {
          let s = &stats[cid];
          s.x1 + 12 >= x0 && s.x0 <= x1 + 12
        })
        .map(|&cid| stats[cid].area)
        .sum();
      sum_area >= 150
    };

    let mut bar_frags = Vec::new();
    let mut bars = Vec::new();
    let mut dbars = Vec::new();
    let mut unders = Vec::new();

    let y_lo = py.saturating_sub(84);
    let y_hi = (py + 90).min(next_py.saturating_sub(22));
    for (cid, s) in stats.iter().enumerate().skip(1) {
      if s.area == 0 || s.y0 < y_lo || s.y0 > y_hi {
        continue;
      }
      let cw = s.x1 - s.x0;
      let ch = s.y1 - s.y0;
      let fill = s.area as f64 / (cw * ch).max(1) as f64;
      let cx = s.sum_x / s.area as f64;
      let cy = s.sum_y / s.area as f64;
      let ab = AccentBox {
        x: s.x0,
        y: s.y0,
        w: cw,
        h: ch,
        cx,
        cy,
        area: s.area,
      };

      if s.y0 + 84 >= py && s.y0 + 20 <= py && s.y1 + 14 <= py {
        if (1..=8).contains(&cw) && (6..=54).contains(&ch) && fill >= 0.35 {
          if has_core_support(s.x0, s.x1) {
            bar_frags.push(ab);
          }
          continue;
        }
        if (15..=54).contains(&ch) && cw <= 26 && (ch as f64 / cw as f64) >= 1.32 && fill >= 0.40 {
          if is_bimodal_double_bar(&labels, cid as u32, s.x0, s.y0, cw, ch) {
            if has_core_support(s.x0, s.x1) {
              dbars.push(ab);
            }
            continue;
          }
          if (9..=12).contains(&cw) && (ch as f64 / cw as f64) >= 2.0 && s.y0 + 24 <= py {
            if has_core_support(s.x0, s.x1) {
              bars.push(ab);
            }
            continue;
          }
        }
      }

      if s.y0 >= py + 18 && cy >= (py + 24) as f64 && cy <= (py + 90) as f64 && s.y1 + 18 <= next_py {
        if rule_ys.iter().any(|&ry| (cy - ry as f64).abs() <= 8.0) {
          continue;
        }
        if (14..=58).contains(&cw) && (2..=12).contains(&ch) && (cw as f64 / ch as f64) >= 2.1 && fill >= 0.45 {
          let t = cw / 3;
          if t >= 3 {
            let mut cs = vec![0usize; cw];
            for dy in 0..ch {
              for dx in 0..cw {
                if labels.get_pixel((s.x0 + dx) as u32, (s.y0 + dy) as u32)[0] == cid as u32 {
                  cs[dx] += 1;
                }
              }
            }
            let left_m = cs[..t].iter().sum::<usize>() as f64 / t as f64;
            let mid_m = cs[t..2 * t].iter().sum::<usize>() as f64 / t as f64;
            let right_m = cs[2 * t..].iter().sum::<usize>() as f64 / (cw - 2 * t) as f64;
            let mn = left_m.min(mid_m).min(right_m);
            let mx = left_m.max(mid_m).max(right_m);
            if mn > 0.0 && (mx / mn) <= 2.2 && has_core_support(s.x0, s.x1) {
              unders.push(ab);
            }
          }
        }
      }
    }

    for mb in merge_vertical_bar_fragments(bar_frags) {
      if (15..=54).contains(&mb.h) && (1..=12).contains(&mb.w) && (mb.h as f64 / mb.w as f64) >= 2.0 && mb.y + 24 <= py {
        bars.push(mb);
      }
    }
    bars.sort_by(|a, b| a.cx.partial_cmp(&b.cx).unwrap());
    let mut paired_dbars = dbars;
    let mut single_bars = Vec::new();
    let mut i = 0;
    while i < bars.len() {
      if i + 1 < bars.len() {
        let (a, b) = (&bars[i], &bars[i + 1]);
        if (b.cx - a.cx) <= 22.0 && (a.cy - b.cy).abs() <= 14.0 && a.h.max(b.h) >= 18 {
          let x0 = a.x.min(b.x);
          let y0 = a.y.min(b.y);
          let x1 = (a.x + a.w).max(b.x + b.w);
          let y1 = (a.y + a.h).max(b.y + b.h);
          paired_dbars.push(AccentBox {
            x: x0,
            y: y0,
            w: x1 - x0,
            h: y1 - y0,
            cx: (a.cx + b.cx) / 2.0,
            cy: (a.cy + b.cy) / 2.0,
            area: a.area + b.area,
          });
          i += 2;
          continue;
        }
      }
      single_bars.push(bars[i].clone());
      i += 1;
    }
    paired_dbars.sort_by(|a, b| a.cx.partial_cmp(&b.cx).unwrap());
    let unders = merge_horizontal_unders(unders);
    tot_bars += single_bars.len();
    tot_dbars += paired_dbars.len();
    tot_unders += unders.len();
    lines_out.push(LineAccents {
      py,
      bars: single_bars,
      dbars: paired_dbars,
      unders,
    });
  }

  PageAccentResult {
    angle,
    peaks,
    lines: lines_out,
    n_bars: tot_bars,
    n_dbars: tot_dbars,
    n_unders: tot_unders,
    rule_ys,
    has_center_divider,
    gray_rot,
    clean_bw,
  }
}

pub fn build_clean_line_canvases(
  page_res: &PageAccentResult,
  line_gap: usize,
  max_lines_per_canvas: usize,
) -> Vec<image::GrayImage> {
  use image::{GrayImage, Luma};
  let mut g = page_res.gray_rot.clone();
  let (w, h) = (g.width() as usize, g.height() as usize);
  for y in 0..h {
    for x in 0..(0.09 * w as f64) as usize {
      g.put_pixel(x as u32, y as u32, Luma([255]));
    }
    for x in (0.945 * w as f64) as usize..w {
      g.put_pixel(x as u32, y as u32, Luma([255]));
    }
  }
  for &ry in &page_res.rule_ys {
    for y in ry.saturating_sub(8)..(ry + 8).min(h) {
      for x in 0..w {
        g.put_pixel(x as u32, y as u32, Luma([255]));
      }
    }
  }
  for ld in &page_res.lines {
    for m in ld.bars.iter().chain(&ld.dbars).chain(&ld.unders) {
      for y in m.y.saturating_sub(2)..(m.y + m.h + 2).min(h) {
        for x in m.x.saturating_sub(2)..(m.x + m.w + 2).min(w) {
          g.put_pixel(x as u32, y as u32, Luma([255]));
        }
      }
    }
  }
  let x_l = (0.09 * w as f64) as usize;
  let x_r = (0.945 * w as f64) as usize;
  let cw = x_r.saturating_sub(x_l).max(1);
  let mut canvases = Vec::new();
  for chunk in page_res.lines.chunks(max_lines_per_canvas.max(1)) {
    let mut strips: Vec<GrayImage> = Vec::new();
    for (idx_in_page, ld) in chunk.iter().enumerate() {
      let i = page_res
        .peaks
        .iter()
        .position(|&p| p == ld.py)
        .unwrap_or(idx_in_page);
      let y0 = ld
        .py
        .saturating_sub(30)
        .max(if i > 0 { page_res.peaks[i - 1] + 55 } else { 0 });
      let y1 = (ld.py + 60)
        .min(h)
        .min(if i + 1 < page_res.peaks.len() {
          page_res.peaks[i + 1].saturating_sub(28)
        } else {
          h
        });
      if y1 <= y0 {
        continue;
      }
      let strip = image::imageops::crop_imm(&g, x_l as u32, y0 as u32, cw as u32, (y1 - y0) as u32).to_image();
      strips.push(strip);
    }
    if strips.is_empty() {
      continue;
    }
    let total_h = 60 + strips.iter().map(|s| s.height() as usize + line_gap).sum::<usize>();
    let mut canvas = GrayImage::from_pixel(cw as u32, total_h as u32, Luma([255]));
    let mut cy = 60u32;
    for s in strips {
      image::imageops::overlay(&mut canvas, &s, 0, cy as i64);
      cy += s.height() + line_gap as u32;
    }
    canvases.push(canvas);
  }
  canvases
}

pub fn extract_visual_units(page_res: &PageAccentResult) -> (Vec<Vec<VisualUnit>>, Vec<VisualUnit>) {
  let mut bw = page_res.clean_bw.clone();
  let (w, h) = (bw.width() as usize, bw.height() as usize);
  for &ry in &page_res.rule_ys {
    for y in ry.saturating_sub(8)..(ry + 8).min(h) {
      for x in 0..w {
        bw.put_pixel(x as u32, y as u32, image::Luma([0]));
      }
    }
  }
  for ld in &page_res.lines {
    for m in ld.bars.iter().chain(&ld.dbars).chain(&ld.unders) {
      for y in m.y.saturating_sub(1)..(m.y + m.h + 1).min(h) {
        for x in m.x.saturating_sub(1)..(m.x + m.w + 1).min(w) {
          bw.put_pixel(x as u32, y as u32, image::Luma([0]));
        }
      }
    }
  }

  let mut lines_units = Vec::new();
  let mut flat_units = Vec::new();
  for (li, ld) in page_res.lines.iter().enumerate() {
    let py = ld.py;
    let y0 = py.saturating_sub(20);
    let y1 = (py + 26).min(h);
    let mut raw = Vec::new();
    let mut in_run = false;
    let mut s = 0usize;
    for x in 0..w {
      let has_ink = (y0..y1).any(|y| bw.get_pixel(x as u32, y as u32)[0] > 0);
      if has_ink && !in_run {
        in_run = true;
        s = x;
      } else if !has_ink && in_run {
        in_run = false;
        raw.push((s, x));
      }
    }
    if in_run {
      raw.push((s, w));
    }

    #[derive(Clone)]
    struct Seg {
      x0: usize,
      x1: usize,
      w: usize,
      mass: usize,
      is_d1: bool,
      is_d2: bool,
    }
    let mut segs: Vec<Seg> = Vec::new();
    for (a, b) in raw {
      let seg_w = b - a;
      let mut mass = 0usize;
      let mut min_r = usize::MAX;
      let mut max_r = 0usize;
      for y in y0..y1 {
        let mut r_ink = 0usize;
        for x in a..b {
          if bw.get_pixel(x as u32, y as u32)[0] > 0 {
            r_ink += 1;
          }
        }
        if r_ink > 0 {
          mass += r_ink;
          if y < min_r { min_r = y; }
          if y > max_r { max_r = y; }
        }
      }
      let core_h = if max_r >= min_r && min_r != usize::MAX {
        max_r - min_r + 1
      } else {
        0
      };
      if mass < 20 && seg_w < 10 && core_h < 22 {
        continue;
      }
      let fill = mass as f64 / (seg_w * core_h).max(1) as f64;
      let is_d1 = (2..=11).contains(&seg_w) && core_h >= 24 && fill >= 0.45;
      segs.push(Seg {
        x0: a,
        x1: b,
        w: seg_w,
        mass,
        is_d1,
        is_d2: false,
      });
    }
    while segs.len() >= 2 && segs[0].w <= 38 && segs[0].mass < 280 && segs[1].x0.saturating_sub(segs[0].x1) >= 55 {
      segs.remove(0);
    }
    while segs.len() >= 2
      && segs.last().unwrap().w <= 38
      && segs.last().unwrap().mass < 280
      && segs[segs.len() - 1].x0.saturating_sub(segs[segs.len() - 2].x1) >= 55
    {
      segs.pop();
    }

    let mut merged = Vec::new();
    let mut i = 0usize;
    while i < segs.len() {
      let mut u = segs[i].clone();
      if i + 1 < segs.len() && u.is_d1 && segs[i + 1].is_d1 && segs[i + 1].x0.saturating_sub(u.x1) <= 12 {
        let nxt = &segs[i + 1];
        u = Seg {
          x0: u.x0,
          x1: nxt.x1,
          w: nxt.x1 - u.x0,
          mass: u.mass + nxt.mass,
          is_d1: false,
          is_d2: true,
        };
        i += 2;
      } else {
        i += 1;
      }
      merged.push(u);
    }

    let mut line_units: Vec<VisualUnit> = merged
      .iter()
      .enumerate()
      .map(|(ui, u)| {
        let gap_before = if ui == 0 {
          999.0
        } else {
          (u.x0 as f64) - (merged[ui - 1].x1 as f64)
        };
        VisualUnit {
          line: li,
          x0: u.x0 as f64,
          x1: u.x1 as f64,
          w: u.w as f64,
          gap_before,
          space_before: ui == 0 || gap_before >= 14.0,
          line_start: ui == 0,
          is_d1: u.is_d1,
          is_d2: u.is_d2,
          accent_marks: Vec::new(),
        }
      })
      .collect();

    let all_marks: Vec<(&str, &AccentBox)> = ld
      .dbars
      .iter()
      .map(|m| ("||", m))
      .chain(ld.bars.iter().map(|m| ("|", m)))
      .chain(ld.unders.iter().map(|m| ("_", m)))
      .collect();
    let glyph_indices: Vec<usize> = line_units
      .iter()
      .enumerate()
      .filter(|(_, u)| !u.is_d1 && !u.is_d2)
      .map(|(idx, _)| idx)
      .collect();
    if !glyph_indices.is_empty() {
      for (mtype, m) in all_marks {
        let mx0 = m.x as f64;
        let mx1 = (m.x + m.w) as f64;
        let mcx = m.cx;
        let mut best_idx = None;
        let mut best_score = 1e9f64;
        for &ui in &glyph_indices {
          let u = &line_units[ui];
          let ov = (mx1.min(u.x1) - mx0.max(u.x0)).max(0.0);
          let dist = if ov > 0.0 {
            0.0
          } else {
            (mcx - u.x0).abs().min((mcx - u.x1).abs())
          };
          let center_d = (mcx - (u.x0 + u.x1) / 2.0).abs();
          let sc = dist * 10.0 + center_d - ov * 5.0 - if u.w >= 22.0 { 12.0 } else { 0.0 };
          if sc < best_score {
            best_score = sc;
            best_idx = Some(ui);
          }
        }
        if let Some(ui) = best_idx {
          if best_score < 600.0 {
            line_units[ui].accent_marks.push(mtype.to_string());
          }
        }
      }
    }
    flat_units.extend(line_units.clone());
    lines_units.push(line_units);
  }
  (lines_units, flat_units)
}

pub fn process_page_with_text(
  gray: &image::GrayImage,
  ocr_text: &str,
  replace_dirgha_svarita: bool,
) -> Result<serde_json::Value, String> {
  let page_res = detect_page_accents(gray);
  let (lines_units, flat_units) = extract_visual_units(&page_res);
  let cleaned = clean_drive_markdown(ocr_text);
  let tokens = tokenize_telugu_aksaras(&cleaned);
  let (dp_cost, ops) = align_tokens_to_units(&tokens, &flat_units)?;
  let rendered = render_accented_lines(&tokens, &flat_units, &ops, lines_units.len(), replace_dirgha_svarita);
  Ok(serde_json::json!({
    "angle": page_res.angle,
    "peaks": page_res.peaks,
    "n_bars": page_res.n_bars,
    "n_dbars": page_res.n_dbars,
    "n_unders": page_res.n_unders,
    "rule_ys": page_res.rule_ys,
    "has_center_divider": page_res.has_center_divider,
    "dp_cost": dp_cost,
    "tokens_count": tokens.len(),
    "units_count": flat_units.len(),
    "skipped_tokens_count": rendered.skipped_token_indices.len(),
    "skipped_units_count": rendered.skipped_unit_indices.len(),
    "flags": rendered.flags,
    "lines": rendered.out_lines,
  }))
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn test_clean_and_tokenize() {
    let raw = "1\n> >\n**మా** న్తరిక్షే\\! యో\\*ఽహమస్మి \\| స్వాహా\\|\\| ౧౮౬\\|\\|";
    let cleaned = clean_drive_markdown(raw);
    assert!(!cleaned.contains("**"));
    let toks = tokenize_telugu_aksaras("యోఽహమస్మి । స్వాహా॥ ౧౮౬॥");
    let texts: Vec<&str> = toks.iter().map(|t| t.text.as_str()).collect();
    assert_eq!(
      texts,
      vec!["యో", "ఽ", "హ", "మ", "స్మి", "।", "స్వా", "హా", "॥", "౧", "౮", "౬", "॥"]
    );
  }
}
