//! Generate location/channel compatibility index pages under `janaH/xetrashaH/`.

use regex::Regex;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

#[derive(Debug, Clone)]
pub struct JanaEntry {
  pub rel_no_md: String,
  pub title: String,
  pub location: String,
  pub denomination: String,
  pub geni_id: String,
  pub status: String,
  pub compat_current: Option<u8>,
  pub compat_2018: Option<u8>,
  pub groups: Vec<String>,
  pub sources: Vec<String>,
  pub addresses: Vec<String>,
  pub family_unit: String,
  pub raw_fm: String,
  pub raw_body: String,
}

#[derive(Debug, Clone)]
pub struct XetraSpec {
  pub slug: &'static str,
  pub title: &'static str,
  pub description: &'static str,
}

pub const XETRAS: &[XetraSpec] = &[
  XetraSpec {
    slug: "vishvAsa-gRham",
    title: "विश्वास-गृहम् (सहकारनगर-परिसरः)",
    description: "Nuclear household, Sahakaranagar building/immediate neighbors, and home-schooling teachers.",
  },
  XetraSpec {
    slug: "bengaLUru-kalyANa-purI",
    title: "बॆङ्गळूरु-कल्याणपुरी",
    description: "Contacts in Bengaluru (Kalyāṇapurī) across Sahakaranagar, Malleshwaram, IISc, Girinagar, Basaveshwaranagar, Gavipuram, and nearby localities.",
  },
  XetraSpec {
    slug: "vRndAvanam",
    title: "वृन्दावनम् (सॊनीपत-दिल्ली-मथुरा-परिसरः)",
    description: "Contacts associated with Vrindavan, Sonipat Gurukula, Mathura, Noida, and Delhi-NCR.",
  },
  XetraSpec {
    slug: "maisUru-yadugiriH",
    title: "मैसूरु-यदुगिरिः",
    description: "Contacts in Mysuru, Melukote (Yadugiri), and coastal/southern Karnataka.",
  },
  XetraSpec {
    slug: "mattUru-grAmaH",
    title: "मत्तूरु-ग्रामः",
    description: "Matturu vaidikās and associated contacts.",
  },
  XetraSpec {
    slug: "chEnnai-kAnchIpuram",
    title: "चॆन्नै-काञ्चीपुरम् (द्रविडदेशः)",
    description: "Contacts in Chennai, Kanchipuram, Srirangam, Tirupati, and Tamil Nadu.",
  },
  XetraSpec {
    slug: "bhAgyanagaram",
    title: "भाग्यनगरम् (हैदराबाद्)",
    description: "Contacts in Hyderabad / Secunderabad.",
  },
  XetraSpec {
    slug: "amerikA-pashchima",
    title: "अमेरिका-पश्चिम-तटः (Bay Area / Seattle / San Diego)",
    description: "Contacts in the US West Coast (SF Bay Area, San Diego, Seattle).",
  },
  XetraSpec {
    slug: "amerikA-itarat",
    title: "अमेरिका-इतरत् (पूर्व-मध्य-देशाः)",
    description: "Contacts elsewhere in the United States.",
  },
  XetraSpec {
    slug: "videshaH",
    title: "विदेशाः (UK / UAE / SG / Europe / Canada / Nepal)",
    description: "Contacts outside India and the US.",
  },
  XetraSpec {
    slug: "whatsapp",
    title: "वाट्साप् (WhatsApp)",
    description: "Contacts interacted with over WhatsApp (`VDS`, `van-blog`, or 1:1 chats).",
  },
  XetraSpec {
    slug: "telegram",
    title: "टॆलॆग्राम् (Telegram)",
    description: "Contacts interacted with over Telegram (`1:1`, `VDS`, `@sanskrit_coders`, study groups).",
  },
  XetraSpec {
    slug: "gmail-samUhAH",
    title: "ई-पत्रम् / गूगल्-समूहाः / यूट्यूब् / X",
    description: "Contacts with logged email, Google Groups, YouTube, or X (Twitter) interactions.",
  },
  XetraSpec {
    slug: "hebbAr-shrIvaiShNavAH",
    title: "हॆब्बार्-श्रीवैष्णवाः (स्वजन-कुलम्)",
    description: "Hebbar Śrīvaiṣṇava (Iyengar) clansfolk matched via family lineage, Geni genealogy tree, or profile metadata.",
  },
  XetraSpec {
    slug: "shrIvaiShNavAH",
    title: "श्रीवैष्णवाः (सर्व-शाखाः)",
    description: "All Śrīvaiṣṇava contacts (Hebbar, Vaikhānasa, Parakāla Maṭha, Ahobila Maṭha, Āṇḍavan, Vaḍakalai, Teṅkalai, Mandyam).",
  },
  XetraSpec {
    slug: "mAdhvAH",
    title: "माध्वाः",
    description: "Mādhva sampradāya contacts.",
  },
  XetraSpec {
    slug: "smArtAH",
    title: "स्मार्ताः",
    description: "Smārta contacts (Sanketi, Havyaka, Iyer, Mahārāṣṭra, Karṇāṭaka, Kāśmīra, Nambūdiri).",
  },
];

fn extract_str_field(fm: &str, key: &str) -> Option<String> {
  let pat = format!(r#"(?m)^{}\s*=\s*"([^"]*)""#, regex::escape(key));
  Regex::new(&pat).ok()?.captures(fm).map(|c| c[1].to_string())
}

fn extract_u8_field(fm: &str, key: &str) -> Option<u8> {
  let pat = format!(r"(?m)^{}\s*=\s*(\d+)", regex::escape(key));
  Regex::new(&pat).ok()?.captures(fm).and_then(|c| c[1].parse().ok())
}

fn extract_list_field(fm: &str, key: &str) -> Vec<String> {
  let pat = format!(r"(?m)^{}\s*=\s*\[([^\]]*)\]", regex::escape(key));
  let Some(re) = Regex::new(&pat).ok() else {
    return vec![];
  };
  let Some(cap) = re.captures(fm) else {
    return vec![];
  };
  let item_re = Regex::new(r#""([^"]*)""#).unwrap();
  item_re.captures_iter(&cap[1]).map(|c| c[1].to_string()).collect()
}

pub fn parse_jana_file(janah_dir: &Path, path: &Path) -> Result<JanaEntry, String> {
  let content = fs::read_to_string(path).map_err(|e| format!("read {:?}: {}", path, e))?;
  let rel = path
    .strip_prefix(janah_dir)
    .map_err(|e| format!("strip_prefix {:?}: {}", path, e))?;
  let rel_str = rel.to_string_lossy().replace('\\', "/");
  let rel_no_md = rel_str.strip_suffix(".md").unwrap_or(&rel_str).to_string();

  let (raw_fm, raw_body) = if let Some(rest) = content.strip_prefix("+++") {
    if let Some(end) = rest.find("\n+++") {
      (rest[..end].to_string(), rest[end + 4..].to_string())
    } else {
      (String::new(), content.clone())
    }
  } else {
    (String::new(), content.clone())
  };

  let title = extract_str_field(&raw_fm, "title").unwrap_or_else(|| {
    path
      .file_stem()
      .map(|s| s.to_string_lossy().to_string())
      .unwrap_or_default()
  });
  let location = extract_str_field(&raw_fm, "location").unwrap_or_default();
  let denomination = extract_str_field(&raw_fm, "denomination").unwrap_or_default();
  let geni_id = extract_str_field(&raw_fm, "geni_id").unwrap_or_default();
  let status = extract_str_field(&raw_fm, "status").unwrap_or_else(|| "unset".to_string());
  let compat_current = extract_u8_field(&raw_fm, "compatibility_current");
  let compat_2018 = extract_u8_field(&raw_fm, "compatibility_2018");
  let groups = extract_list_field(&raw_fm, "groups");
  let sources = extract_list_field(&raw_fm, "sources");
  let addresses = extract_list_field(&raw_fm, "addresses");
  let family_unit = extract_str_field(&raw_fm, "family_unit").unwrap_or_default();

  Ok(JanaEntry {
    rel_no_md,
    title,
    location,
    denomination,
    geni_id,
    status,
    compat_current,
    compat_2018,
    groups,
    sources,
    addresses,
    family_unit,
    raw_fm,
    raw_body,
  })
}

pub fn classify_xetras(entry: &JanaEntry) -> BTreeSet<&'static str> {
  let mut out = BTreeSet::new();
  // Use authoritative `location` when present; fall back to `addresses` only if `location` is empty.
  // Never match geography against `raw_fm` (avoids `.md` filenames matching `MD` or phone/note strings).
  let geo = if !entry.location.trim().is_empty() {
    entry.location.clone()
  } else {
    entry.addresses.join(" ")
  };
  let full = format!("{}\n{}", entry.raw_fm, entry.raw_body);

  let re_home = Regex::new(
    r"(?i)sahak[aA]ranagar|Sahakar Nagar|bhATaka-ravi|grEgari-vikAsa|nRtyashixikAnUShA|paLaveri-laxmI|Agastya|agastya|Krishna Apartments",
  )
  .unwrap();
  if entry.rel_no_md.contains("vishvAsa-parivAraH/")
    || entry.rel_no_md.contains("vAsuki-parivAraH/")
    || entry.rel_no_md == "shrIkAntaH"
    || re_home.is_match(&full)
  {
    out.insert("vishvAsa-gRham");
  }

  let re_blr = Regex::new(
    r"\bBLR\b|(?i)Bengaluru|Bangalore|बॆङ्गळूरु|कल्याणपुरी|Sahakar|IISc|Girinagar|Gavipuram|Basaveshwara|Kengeri|Yelahanka|Jayanagar|Malleshwar",
  )
  .unwrap();
  if re_blr.is_match(&geo) {
    out.insert("bengaLUru-kalyANa-purI");
  }

  let re_vrnd = Regex::new(
    r"\bDEL\b|(?i)वृन्दावन|Vrindavan|Mathura|Sonipat|Sonepat|Bilbilan|Haryana|Noida|New Delhi|AIIMS Delhi|Datia",
  )
  .unwrap();
  if re_vrnd.is_match(&geo)
    || entry.rel_no_md.contains("mohita-parivAraH/")
    || entry.rel_no_md == "kamala-nayanaH"
    || entry.rel_no_md == "mALvankara-nikhilaH"
    || entry.rel_no_md == "rAjaputrojjvalaH"
    || Regex::new(r"(?i)2026-09-12_sonIpat-vRndAvana").unwrap().is_match(&entry.raw_body)
  {
    out.insert("vRndAvanam");
  }

  let re_mys = Regex::new(
    r"\bMYS\b|(?i)Mysuru|Mysore|मैसूरु|यदुगिरि|Melukote|Mangaluru|Mangalore|Sakleshpur|Kundapura|Udupi",
  )
  .unwrap();
  if re_mys.is_match(&geo) {
    out.insert("maisUru-yadugiriH");
  }

  if entry.rel_no_md.contains("maTTUru-vaidikAH/") || geo.contains("मत्तूरु") {
    out.insert("mattUru-grAmaH");
  }

  let re_tn = Regex::new(
    r"(?i)चॆन्नै|Chennai|Madras|Kanchipuram|Kāñcī|काञ्ची|Srirangam|श्रीरङ्ग|Coimbatore|Tiruppur|Tirupati|Chidambaram|Enathur",
  )
  .unwrap();
  if re_tn.is_match(&geo) {
    out.insert("chEnnai-kAnchIpuram");
  }

  let re_hyd = Regex::new(r"\bHYD\b|\bBITS\b|(?i)Hyderabad|Secunderabad|भाग्यनगर").unwrap();
  if re_hyd.is_match(&geo) {
    out.insert("bhAgyanagaram");
  }

  let re_us_west = Regex::new(
    r"\bSFO\b|\bSAN\b|\bSEA\b|(?i)Bay Area|San Ramon|San Jose|Milpitas|Los Altos|Berkeley|Seattle|Sunnyvale|Cupertino|California",
  )
  .unwrap();
  let re_us_other = Regex::new(
    r"\bUSA\b|\bUS\b|\bMD\b|\bGA\b|\bTX\b|\bMA\b|\bNY\b|\bIL\b|(?i)Dallas|Minneapolis|Rochester|Austin|Cambridge,\s*MA|Yale|Appalachia|MIT / CMU|United States",
  )
  .unwrap();
  if re_us_west.is_match(&geo) {
    out.insert("amerikA-pashchima");
  } else if re_us_other.is_match(&geo) {
    out.insert("amerikA-itarat");
  }

  let re_foreign = Regex::new(
    r"\bUAE\b|\bAUH\b|\bUK\b|\bSIN\b|\bSYD\b|(?i)Dubai|Cambridge,\s*UK|Zurich|Singapore|Canada|Alberta|Khatmandu|Nepal|Paraguay|Germany",
  )
  .unwrap();
  if re_foreign.is_match(&geo) {
    out.insert("videshaH");
  }

  let re_wa = Regex::new(r"(?i)\bWhatsApp\b|chat=\d+").unwrap();
  if re_wa.is_match(&full)
    || entry.groups.iter().any(|g| g == "VDS" || g == "van-blog")
    || entry.sources.iter().any(|s| s.eq_ignore_ascii_case("WhatsApp"))
  {
    out.insert("whatsapp");
  }

  let re_tg = Regex::new(r"(?i)\bTelegram\b").unwrap();
  if re_tg.is_match(&full)
    || entry.sources.iter().any(|s| s.eq_ignore_ascii_case("Telegram"))
  {
    out.insert("telegram");
  }

  let re_gmail_addr = Regex::new(r"(?i)@gmail\.[a-z.]+").unwrap();
  let body_no_gmail_addr = re_gmail_addr.replace_all(&entry.raw_body, "");
  let re_net = Regex::new(
    r"(?i)\b(Gmail|googlegroups|YouTube|Twitter)\b|youtu\.be|19200b50b|18597670d|@OurTemples|@dyugangaa|@anaghAstrah",
  )
  .unwrap();
  if re_net.is_match(&body_no_gmail_addr)
    || entry.sources.iter().any(|s| s.eq_ignore_ascii_case("Gmail"))
  {
    out.insert("gmail-samUhAH");
  }

  let denom = entry.denomination.trim();
  if !denom.is_empty() {
    if denom.starts_with("Hebbar") {
      out.insert("hebbAr-shrIvaiShNavAH");
    }
    if denom.contains("Śrīvaiṣṇava") {
      out.insert("shrIvaiShNavAH");
    } else if denom.starts_with("Mādhva") {
      out.insert("mAdhvAH");
    } else if denom.starts_with("Smārta") {
      out.insert("smArtAH");
    }
  }

  out
}

fn tier_heading(tier: u8) -> &'static str {
  match tier {
    5 => "## ५ / ५ — उच्च-साम्यम् (5/5)",
    4 => "## ४ / ५ — सामान्य-साम्यम् (4/5)",
    3 => "## ३ / ५ — मध्यम-साम्यम् (3/5)",
    2 => "## २ / ५ — न्यून-साम्यम् (2/5)",
    1 => "## १ / ५ — प्रतिकूल-वर्जनीयाः (1/5)",
    _ => "## अनिश्चितम् (Unrated)",
  }
}

fn status_sort_rank(status: &str) -> u8 {
  if status == "outdated-baseline" {
    2
  } else if status == "unset" {
    3
  } else {
    0
  }
}

pub fn generate_xetrasha_indexes(
  janah_dir: &Path,
  today: &str,
  scribe: &str,
) -> Result<Vec<PathBuf>, String> {
  let out_dir = janah_dir.join("xetrashaH");
  fs::create_dir_all(&out_dir).map_err(|e| format!("mkdir {:?}: {}", out_dir, e))?;

  let mut entries = Vec::new();
  for dent in WalkDir::new(janah_dir).into_iter().filter_map(|r| r.ok()) {
    let p = dent.path();
    if !p.is_file() || p.extension().and_then(|s| s.to_str()) != Some("md") {
      continue;
    }
    if p.file_name().and_then(|s| s.to_str()) == Some("_index.md") {
      continue;
    }
    if p.strip_prefix(janah_dir).map(|r| r.starts_with("xetrashaH")).unwrap_or(false) {
      continue;
    }
    entries.push(parse_jana_file(janah_dir, p)?);
  }

  let mut by_xetra: BTreeMap<&'static str, Vec<&JanaEntry>> = BTreeMap::new();
  for spec in XETRAS {
    by_xetra.insert(spec.slug, Vec::new());
  }
  for e in &entries {
    for x in classify_xetras(e) {
      if let Some(vec) = by_xetra.get_mut(x) {
        vec.push(e);
      }
    }
  }

  let mut written = Vec::new();
  let mut index_rows = Vec::new();

  for spec in XETRAS {
    let list = by_xetra.get(spec.slug).map(|v| v.as_slice()).unwrap_or(&[]);
    let mut by_tier: BTreeMap<u8, Vec<&JanaEntry>> = BTreeMap::new();
    for e in list {
      let tier = e.compat_current.unwrap_or(0);
      by_tier.entry(tier).or_default().push(*e);
    }

    let mut md = format!(
      "+++\ntitle = \"{}\"\nunicode_script = \"devanagari\"\nlastmod = \"{}\"\nscribe = \"{}\"\n+++\n\n{}\n\n- **Total indexed:** `{}`\n\n",
      spec.title,
      today,
      scribe,
      spec.description,
      list.len()
    );

    let mut counts_summary = Vec::new();
    for tier in [5u8, 4, 3, 2, 1, 0] {
      let Some(mut items) = by_tier.remove(&tier) else {
        continue;
      };
      items.sort_by(|a, b| {
        status_sort_rank(&a.status)
          .cmp(&status_sort_rank(&b.status))
          .then_with(|| a.title.cmp(&b.title))
          .then_with(|| a.rel_no_md.cmp(&b.rel_no_md))
      });
      if tier > 0 {
        counts_summary.push(format!("{}/5: {}", tier, items.len()));
      } else {
        counts_summary.push(format!("unrated: {}", items.len()));
      }
      md.push_str(&format!("{} ({})\n\n", tier_heading(tier), items.len()));
      for it in items {
        let mut meta = vec![format!("`{}`", it.status)];
        if !it.denomination.is_empty() {
          meta.push(it.denomination.clone());
        }
        if !it.location.is_empty() {
          meta.push(it.location.clone());
        }
        if !it.geni_id.is_empty() {
          if it.geni_id == "6000000001408151471" {
            meta.push(format!(
              "[Geni](https://vishvasa.github.io/interests/private/genealogy/?id={})",
              it.geni_id
            ));
          } else {
            meta.push(format!(
              "[Geni](https://vishvasa.github.io/interests/private/genealogy/?id={}) ([kinship](https://vishvasa.github.io/interests/private/genealogy/?from=6000000001408151471&to={}))",
              it.geni_id, it.geni_id
            ));
          }
        }
        if !it.groups.is_empty() {
          meta.push(format!("groups: {}", it.groups.join(", ")));
        }
        if let Some(c18) = it.compat_2018 {
          if it.compat_current != Some(c18) {
            meta.push(format!("2018 baseline: `{}/5`", c18));
          }
        }
        md.push_str(&format!(
          "- [{}](../../{}/) — {}\n",
          it.title,
          it.rel_no_md,
          meta.join(" | ")
        ));
      }
      md.push('\n');
    }

    let out_file = out_dir.join(format!("{}.md", spec.slug));
    fs::write(&out_file, md).map_err(|e| format!("write {:?}: {}", out_file, e))?;
    written.push(out_file);
    index_rows.push(format!(
      "| [{}]({}/) | {} | {} |",
      spec.title,
      spec.slug,
      list.len(),
      if counts_summary.is_empty() {
        "—".to_string()
      } else {
        counts_summary.join(", ")
      }
    ));
  }

  let mut idx_md = format!(
    "+++\ntitle = \"+क्षेत्रशः जनाः (Locations & Channels)\"\nunicode_script = \"devanagari\"\nlastmod = \"{}\"\nscribe = \"{}\"\norder = \"alpha\"\n+++\n\nविभिन्नानां सङ्गति-क्षेत्राणां (स्थानानि तथा सम्पर्कमाध्यमानि) आधारेण `janaH/` पात्राणि साम्य-क्रमेण (५ → १) वर्गीकृतानि (`hugo-site janah-xetrasha`)।\n\n| क्षेत्रम् (Index) | सङ्ख्या | साम्य-विभागः |\n|---|---|---|\n",
    today, scribe
  );
  for row in index_rows {
    idx_md.push_str(&row);
    idx_md.push('\n');
  }
  let idx_path = out_dir.join("_index.md");
  fs::write(&idx_path, idx_md).map_err(|e| format!("write {:?}: {}", idx_path, e))?;
  written.push(idx_path);

  Ok(written)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn test_classify_and_generate_temp_janah() {
    let tmp = tempfile::tempdir().unwrap();
    let jdir = tmp.path();
    fs::write(
      jdir.join("vrndavana_ally.md"),
      "+++\ntitle = \"मोहितः\"\nlocation = \"Noida\"\ncompatibility_current = 5\nstatus = \"active-ally\"\ngroups = [\"VDS\"]\n+++\n\nWhatsApp & Vrindavan.\n",
    )
    .unwrap();
    fs::write(
      jdir.join("blr_hostile.md"),
      "+++\ntitle = \"विकासः\"\nlocation = \"BLR (Sahakaranagar, backside neighbor)\"\ncompatibility_current = 1\nstatus = \"estranged-hostile\"\n+++\n\nWhatsApp.\n",
    )
    .unwrap();
    let files = generate_xetrasha_indexes(jdir, "2026-12-28", "test-model").unwrap();
    assert!(!files.is_empty());
    let wa = fs::read_to_string(jdir.join("xetrashaH/whatsapp.md")).unwrap();
    assert!(wa.find("५ / ५").unwrap() < wa.find("१ / ५").unwrap());
    assert!(wa.contains("[मोहितः](../../vrndavana_ally/)"));
    assert!(wa.contains("[विकासः](../../blr_hostile/)"));
  }

  #[test]
  fn test_no_false_md_or_gmail_addr_or_stale_addr() {
    let e_uk = JanaEntry {
      rel_no_md: "sampat-kiraNaH".into(),
      title: "सम्पत्-किरणः".into(),
      location: "UK / Mysuru".into(),
      denomination: "Hebbar Śrīvaiṣṇava".into(),
      geni_id: String::new(),
      status: "active-ally".into(),
      compat_current: Some(5),
      compat_2018: None,
      groups: vec!["VDS".into()],
      sources: vec!["vyApAraH/log.md".into()],
      addresses: vec![],
      family_unit: "standalone".into(),
      raw_fm: "email = \"ksampat@gmail.com\"\nsources = [\"vyApAraH/log.md\"]".into(),
      raw_body: "- **Email(s):** ksampat@gmail.com\n- **2026** (WhatsApp)".into(),
    };
    let x_uk = classify_xetras(&e_uk);
    assert!(x_uk.contains("videshaH"));
    assert!(x_uk.contains("maisUru-yadugiriH"));
    assert!(!x_uk.contains("amerikA-itarat"));
    assert!(!x_uk.contains("gmail-samUhAH"));

    let e_sfo = JanaEntry {
      rel_no_md: "bRndApati-naTeshaH".into(),
      title: "नटेशः".into(),
      location: "SFO".into(),
      denomination: String::new(),
      geni_id: String::new(),
      status: "active-ally".into(),
      compat_current: Some(4),
      compat_2018: Some(4),
      groups: vec!["VDS".into()],
      sources: vec![],
      addresses: vec!["Madipakkam, Chennai 600091, US".into()],
      family_unit: "standalone".into(),
      raw_fm: String::new(),
      raw_body: String::new(),
    };
    let x_sfo = classify_xetras(&e_sfo);
    assert!(x_sfo.contains("amerikA-pashchima"));
    assert!(!x_sfo.contains("chEnnai-kAnchIpuram"));
    assert!(!x_sfo.contains("amerikA-itarat"));

    let e_bay_usa = JanaEntry {
      rel_no_md: "nIhAra".into(),
      title: "नीहारः".into(),
      location: "Bay Area, USA".into(),
      denomination: String::new(),
      geni_id: String::new(),
      status: "usable-with-guardrails".into(),
      compat_current: Some(3),
      compat_2018: None,
      groups: vec![],
      sources: vec![],
      addresses: vec![],
      family_unit: "standalone".into(),
      raw_fm: String::new(),
      raw_body: String::new(),
    };
    let x_bay = classify_xetras(&e_bay_usa);
    assert!(x_bay.contains("amerikA-pashchima"));
    assert!(!x_bay.contains("amerikA-itarat"));
  }
}
