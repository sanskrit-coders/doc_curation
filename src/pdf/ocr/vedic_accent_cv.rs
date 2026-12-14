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
