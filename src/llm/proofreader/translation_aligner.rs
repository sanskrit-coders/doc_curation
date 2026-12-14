use fancy_regex::Regex as FRegex;
use regex::Regex;
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;
use toml::Value;

use super::interleave_aligner::clean_sanskrit_surface;

fn rules() -> &'static Value {
    static R: OnceLock<Value> = OnceLock::new();
    R.get_or_init(|| {
        let s = include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/doc_curation/llm/proofreader/data/translation_rules.toml"
        ));
        s.parse::<Value>().expect("translation_rules.toml")
    })
}

fn re_f(p:&str)->FRegex{FRegex::new(p).unwrap()}
fn re_r(p:&str)->Regex{Regex::new(p).unwrap()}

fn skip_res() -> &'static Vec<FRegex> {
    static V: OnceLock<Vec<FRegex>> = OnceLock::new();
    V.get_or_init(|| {
        rules().get("skip_regexes").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(|s| re_f(s))).collect()).unwrap_or_default()
    })
}

fn opening_pivots() -> &'static Vec<(String, Vec<String>)> {
    static V: OnceLock<Vec<(String, Vec<String>)>> = OnceLock::new();
    V.get_or_init(|| {
        rules().get("opening_pivots").and_then(|v| v.as_array()).map(|a| {
            a.iter().filter_map(|item| {
                let arr = item.as_array()?;
                let skt = arr.get(0)?.as_str()?.to_string();
                let ens = arr.get(1)?.as_array()?.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect();
                Some((skt, ens))
            }).collect()
        }).unwrap_or_default()
    })
}

fn lexicon() -> &'static HashMap<String, Vec<String>> {
    static V: OnceLock<HashMap<String, Vec<String>>> = OnceLock::new();
    V.get_or_init(|| {
        rules().get("lexicon").and_then(|v| v.as_table()).map(|t| {
            t.iter().map(|(k,v)| (k.clone(), v.as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect()).unwrap_or_default())).collect()
        }).unwrap_or_default()
    })
}

fn en_common_stop() -> &'static HashSet<&'static str> {
    static V: OnceLock<HashSet<&'static str>> = OnceLock::new();
    V.get_or_init(|| {
        ["the","this","that","these","those","there","here","where","when","which","what","who","whom","whose","from","with","into","unto","have","has","had","been","being","were","will","shall","should","would","could","also","only","other","such","some","many","more","most","very","same","each","every","both","either","neither"].into_iter().collect()
    })
}

pub fn is_skippable_core(core_text: &str) -> bool {
    let cleaned = re_f(r"^[>\s*]+").replace(core_text.trim(), "").to_string();
    if skip_res().iter().any(|r| r.is_match(&cleaned).unwrap_or(false)) { return true; }
    let words: Vec<String> = re_f(r"[ऀ-ॿ]+").find_iter(&cleaned).filter_map(|m| m.ok().map(|m| m.as_str().to_string())).collect();
    if words.len() <= 2 && cleaned.ends_with('?') { return true; }
    if words.len() <= 8 && cleaned.contains("इति यावत्") { return true; }
    false
}

#[derive(Clone, Debug)]
pub struct AnchorInfo {
    pub opening_hits: Vec<usize>,
    pub opening_set: HashSet<usize>,
    pub hard_num_set: HashSet<usize>,
    pub word_hits: Vec<(usize,String,f64)>,
    pub has_quote: bool,
    pub is_sruti_citation: bool,
    pub skt_chars: usize,
    pub skippable: bool,
}

pub fn candidate_word_starts(en_words: &[String]) -> HashMap<usize, f64> {
    let n = en_words.len();
    let mut cands: HashMap<usize,f64> = HashMap::new();
    cands.insert(0, 3.0);
    cands.insert(n, 2.5);
    let conj_starts: HashSet<&str> = ["or","and","nor","but","yet","for","so","where","when","which","who","that","as"].into_iter().collect();
    for i in 1..n {
        let prev = &en_words[i-1];
        let cur = &en_words[i];
        let cur_low = cur.trim_start_matches(|c| c=='('||c=='\''||c=='"'||c=='“'||c=='‘'||c=='-'||c=='–'||c=='—').to_lowercase();
        let prev_low = prev.to_lowercase();
        if cur.starts_with("--") || cur.starts_with('—') || cur.starts_with('–') { cands.insert(i, 3.2); }
        else if prev.ends_with('.') || prev.ends_with('?') || prev.ends_with('!') || prev.ends_with(".\"") || prev.ends_with(".'") || prev.ends_with("'.") || prev.ends_with("\".") || prev.ends_with(").") || prev.ends_with("?\"") || prev.ends_with("?'" ) || prev.ends_with("'?") || prev.ends_with("\"?") { cands.insert(i, 2.6); }
        else if prev.ends_with(';') || prev.ends_with(':') || prev.ends_with(";'" ) || prev.ends_with(":'" ) || prev.ends_with("';") || prev.ends_with("\";") || prev.ends_with("':") || prev.ends_with("\":") { cands.insert(i, 1.8); }
        else if prev_low == "&c." || prev_low == "etc." || prev_low == "&c.," { cands.insert(i, 2.0); }
        else if prev.ends_with(',') || prev.ends_with(",'") || prev.ends_with(",\"") || prev.ends_with("',") || prev.ends_with("\",") || prev.ends_with("),") || cur.starts_with('\'') || cur.starts_with('"') || cur.starts_with('‘') || cur.starts_with('“') || cur.starts_with('(') { cands.insert(i, 0.8); }
        else if conj_starts.contains(cur_low.as_str()) { cands.insert(i, 0.6); }
    }
    cands
}

pub fn iast_slp1_tokens(en_words: &[String]) -> Vec<(usize,String)> {
    let mut out = Vec::new();
    for (idx, w) in en_words.iter().enumerate() {
        let clean = w.trim_matches(|c: char| ".,;:!?()[]'\"“”‘’—–-".contains(c)).to_string();
        if clean.chars().count() < 4 || en_common_stop().contains(clean.to_lowercase().as_str()) { continue; }
        let has_diacritic = clean.chars().any(|c| (c as u32) > 127);
        let is_mid_cap = idx>0 && clean.chars().next().map(|c| c.is_uppercase()).unwrap_or(false) && !en_words[idx-1].ends_with('.') && !en_words[idx-1].ends_with('?') && !en_words[idx-1].ends_with('!') && !en_words[idx-1].ends_with(".\"") && !en_words[idx-1].ends_with(".')");
        if has_diacritic || is_mid_cap {
            let mut norm_iast = clean.replace("ḥ","h").replace("cḥ","ch").replace("Cḥ","Ch").to_lowercase();
            norm_iast = norm_iast.replace("sh","ṣ").replace("ch","c").replace("ṛi","ṛ");
            let slp = sanscript::transliterate(&norm_iast, sanscript::Scheme::Iast, sanscript::Scheme::HarvardKyoto);
            let slp: String = slp.chars().filter(|c| c.is_ascii_alphabetic()).collect();
            if slp.chars().count() >= 4 { out.push((idx, slp.chars().take(6).collect())); }
        }
    }
    out
}

pub fn find_core_anchor_hits(core_text: &str, en_words: &[String], iast_stems: Option<&[(usize,String)]>) -> AnchorInfo {
    let surf = clean_sanskrit_surface(core_text);
    let head_skt: String = surf.chars().take(45).collect();
    let n = en_words.len();
    let mut en_joined_at: Vec<String> = Vec::new();
    for i in 0..n {
        let mut parts: Vec<String> = Vec::new();
        for j in i..std::cmp::min(n, i+4) { parts.push(en_words[j].trim_start_matches(|c| c=='('||c=='\''||c=='"'||c=='“'||c=='‘').to_lowercase()); }
        en_joined_at.push(parts.join(" "));
    }

    let mut opening_hits: Vec<usize> = Vec::new();
    let mut hard_num_hits: Vec<usize> = Vec::new();
    let dev_to_ascii = |s:&str| -> String { s.chars().map(|c| match c { '०'..='९' => char::from_digit((c as u32)-('०' as u32),10).unwrap(), _=>c }).collect() };
    let lead_m = re_f(r"^\s*[>*\s]*([०-९0-9]{1,3})\.").captures(core_text).ok().flatten();
    let danda_m = re_f(r"॥\s*(?:[०-९0-9]+[-.]){1,3}([०-९0-9]{1,3})\s*॥").captures(core_text).ok().flatten();
    let mut target_nums: HashSet<String> = HashSet::new();
    if let Some(cap)=lead_m { target_nums.insert(dev_to_ascii(cap.get(1).unwrap().as_str())); }
    if let Some(cap)=danda_m { target_nums.insert(dev_to_ascii(cap.get(1).unwrap().as_str())); }
    if !target_nums.is_empty() {
        let mut expanded = target_nums.clone();
        for tn in &target_nums { if let Ok(nv)=tn.parse::<i64>() { if nv>1 { expanded.insert((nv-1).to_string()); } } }
        for (i,w) in en_words.iter().enumerate() {
            let w_num = w.trim_matches(|c| c=='('||c==')'||c=='['||c==']').trim_end_matches('.').to_string();
            if w.ends_with('.') && expanded.contains(&w_num) && (i==0 || en_words[i-1].ends_with('.') || en_words[i-1].ends_with('?') || en_words[i-1].ends_with('!') || en_words[i-1].ends_with(".\"") || en_words[i-1].ends_with(".\"")) {
                hard_num_hits.push(i); opening_hits.push(i);
            }
        }
    }

    for (skt_cue, en_prefixes) in opening_pivots() {
        if head_skt.contains(skt_cue.as_str()) || core_text.chars().take(45).collect::<String>().contains(skt_cue.as_str()) {
            for (i, phrase) in en_joined_at.iter().enumerate() {
                let raw_i = en_words[i].to_lowercase();
                if en_prefixes.iter().any(|ep| phrase.starts_with(ep.as_str()) || raw_i.starts_with(ep.as_str())) { opening_hits.push(i); }
            }
        }
    }

    let mut word_hits: Vec<(usize,String,f64)> = Vec::new();
    let mut seen_pos: HashSet<usize> = HashSet::new();
    for (skt_stem, en_terms) in lexicon() {
        if surf.contains(skt_stem.as_str()) || core_text.contains(skt_stem.as_str()) {
            for (i, phrase) in en_joined_at.iter().enumerate() {
                if !seen_pos.contains(&i) && en_terms.iter().any(|t| phrase.starts_with(t.as_str())) {
                    seen_pos.insert(i);
                    word_hits.push((i, en_words[i].clone(), if skt_stem.chars().count()>=4 { 2.4 } else { 1.5 }));
                }
            }
        }
    }

    let core_slp = sanscript::transliterate(&surf, sanscript::Scheme::Devanagari, sanscript::Scheme::HarvardKyoto);
    let stems_owned: Vec<(usize,String)>;
    let stems_ref: &[(usize,String)] = if let Some(s)=iast_stems { s } else { stems_owned = iast_slp1_tokens(en_words); &stems_owned };
    for (idx, slp_pref) in stems_ref {
        if !seen_pos.contains(idx) && core_slp.contains(&slp_pref.chars().take(4).collect::<String>()) {
            seen_pos.insert(*idx);
            word_hits.push((*idx, en_words[*idx].clone(), 3.0));
        }
    }

    opening_hits.sort(); opening_hits.dedup();
    let opening_set: HashSet<usize> = opening_hits.iter().cloned().collect();
    let hard_num_set: HashSet<usize> = hard_num_hits.iter().cloned().collect();
    word_hits.sort_by_key(|x| x.0);
    let is_sruti_citation = re_f(r#"^\s*>|\([^)\n]*[०-९0-9]+\.[०-९0-9]+"#).is_match(core_text).unwrap_or(false);
    let has_quote = is_sruti_citation || core_text.contains("इति");
    let skt_chars = std::cmp::max(6, re_f(r"\s+").replace_all(&surf, "").chars().count());
    AnchorInfo { opening_hits, opening_set, hard_num_set, word_hits, has_quote, is_sruti_citation, skt_chars, skippable: is_skippable_core(core_text) }
}

fn score_span_for_core(info:&AnchorInfo, s:usize, e:usize, cand_bonuses:&HashMap<usize,f64>, prefix_chars:&[usize], hit_pref:&[f64], quote_pref:&[usize], etc_at:&HashSet<usize>) -> f64 {
    if e == s {
        if info.skippable { return 3.5; }
        if info.is_sruti_citation && (etc_at.contains(&s) || (s>0 && etc_at.contains(&(s-1)))) { return 1.8; }
        return -9.5;
    }
    let mut score = *cand_bonuses.get(&s).unwrap_or(&-3.5);
    if info.hard_num_set.contains(&s) { score += 22.0; }
    else if info.opening_set.contains(&s) || info.opening_set.contains(&(s+1)) { score += 9.5; }
    score += (11.0f64).min(hit_pref[e] - hit_pref[s]);
    if info.has_quote && (quote_pref[e] - quote_pref[s]) > 0 { score += 1.6; }
    let en_chars = prefix_chars[e] - prefix_chars[s];
    let expected = 2.35 * (info.skt_chars as f64) + 14.0;
    let ratio_pen = 3.1 * (((en_chars as f64) + 14.0) / expected).ln().abs();
    score - ratio_pen
}

fn solve_monotone_span_dp(infos:&[AnchorInfo], cand_bonuses:&HashMap<usize,f64>, en_words:&[String], n_primary: Option<usize>, require_full_end: bool, upcoming_start_idx: Option<usize>) -> Vec<usize> {
    let wlen = en_words.len();
    let mut pos_list: Vec<usize> = cand_bonuses.keys().cloned().collect();
    pos_list.sort(); pos_list.dedup();
    let n_pos = pos_list.len();
    let mut prefix_chars = vec![0usize; wlen+1];
    let mut quote_pref = vec![0usize; wlen+1];
    let mut etc_at: HashSet<usize> = HashSet::new();
    for k in 0..wlen { let w=&en_words[k]; prefix_chars[k+1]=prefix_chars[k]+w.chars().count()+1; quote_pref[k+1]=quote_pref[k] + if w.starts_with('\'')||w.starts_with('"')||w.starts_with('‘')||w.starts_with('“') {1} else {0}; let wl=w.to_lowercase(); if wl.starts_with("&c")||wl.starts_with("etc") { etc_at.insert(k+1); } }
    let total_k = infos.len();
    let up_from = upcoming_start_idx.unwrap_or(total_k);
    let out_k = n_primary.unwrap_or(total_k);
    let neg_inf = -1e9f64;
    let mut dp = vec![vec![neg_inf; n_pos]; total_k+1];
    let mut back = vec![vec![0usize; n_pos]; total_k+1];
    dp[0][0]=0.0;
    for (k, inf) in infos.iter().enumerate() {
        let is_up = k >= up_from;
        let max_span_chars = if require_full_end { Some(std::cmp::max(900usize, 12*inf.skt_chars)) } else { None };
        let mut hit_pref = vec![0.0f64; wlen+1];
        let mut h_map: HashMap<usize,f64> = HashMap::new();
        for (pos,_,wt) in &inf.word_hits { h_map.insert(*pos,*wt); }
        for idx_w in 0..wlen { hit_pref[idx_w+1]=hit_pref[idx_w] + *h_map.get(&idx_w).unwrap_or(&0.0); }
        for j_idx in 0..n_pos {
            let e = pos_list[j_idx];
            let mut best_v = neg_inf; let mut best_i = 0usize;
            let i_iter: Vec<usize> = if max_span_chars.is_some() { (0..=j_idx).rev().collect() } else { (0..=j_idx).collect() };
            for &i_idx in &i_iter {
                let s = pos_list[i_idx];
                if let Some(msc) = max_span_chars { if prefix_chars[e]-prefix_chars[s] > msc && best_v > neg_inf/2.0 { break; } }
                let prev_v = dp[k][i_idx];
                if prev_v <= neg_inf/2.0 { continue; }
                let sp_score = if is_up && e==s { if s==wlen {1.5} else {-0.5} } else { score_span_for_core(inf,s,e,cand_bonuses,&prefix_chars,&hit_pref,&quote_pref,&etc_at) };
                let cand_v = prev_v + sp_score;
                if cand_v > best_v { best_v=cand_v; best_i=i_idx; }
            }
            dp[k+1][j_idx]=best_v; back[k+1][j_idx]=best_i;
        }
    }
    let best_end_j = if require_full_end { n_pos-1 } else {
        let mut bj=0usize; let mut bv=neg_inf;
        for j in 0..n_pos { let mut v = dp[total_k][j]; if up_from==total_k { v -= 0.04 * ((wlen as f64) - (pos_list[j] as f64)); } if v>bv { bv=v; bj=j; } }
        bj
    };
    let mut bounds_idx = vec![0usize; total_k+1];
    bounds_idx[total_k]=best_end_j;
    for k in (1..=total_k).rev() { bounds_idx[k-1]=back[k][bounds_idx[k]]; }
    let mut bounds: Vec<usize> = (0..=out_k).map(|i| pos_list[bounds_idx[i]]).collect();
    if !bounds.is_empty() { bounds[0]=0; }
    if require_full_end && !bounds.is_empty() { let last = bounds.len()-1; bounds[last]=wlen; }
    bounds
}

pub fn tokenize_with_offsets(en_text:&str) -> (Vec<String>, Vec<(usize,usize)>, HashSet<usize>) {
    let mut words: Vec<String> = Vec::new();
    let mut spans: Vec<(usize,usize)> = Vec::new();
    let mut nl_starts: HashSet<usize> = HashSet::new();
    let mut prev_end = 0usize;
    for cap in re_f(r"\S+").find_iter(en_text) {
        if let Ok(m)=cap {
            let gap = &en_text[prev_end..m.start()];
            let idx = words.len();
            if idx>0 && gap.contains('\n') { nl_starts.insert(idx); }
            words.push(m.as_str().to_string());
            spans.push((m.start(), m.end()));
            prev_end = m.end();
        }
    }
    (words, spans, nl_starts)
}

pub fn align_cores_to_formatted_translation(cores: &[String], en_text: &str) -> Vec<String> {
    if cores.is_empty() { return vec![]; }
    if cores.len()==1 { return vec![en_text.trim().to_string()]; }
    let (words, spans, nl_starts) = tokenize_with_offsets(en_text);
    if words.is_empty() { return cores.iter().map(|_| String::new()).collect(); }
    let mut cand_bonuses = candidate_word_starts(&words);
    for ni in &nl_starts { let e = cand_bonuses.entry(*ni).or_insert(0.0); if *e < 4.0 { *e = 4.0; } }
    if cand_bonuses.len() < cores.len()+4 {
        for wi in 0..words.len().saturating_sub(1) { let w=&words[wi]; if w.ends_with(';') || w.ends_with(':') { cand_bonuses.entry(wi+1).or_insert(1.5); } }
    }
    if cand_bonuses.len() < cores.len()+2 {
        for wi in 0..words.len().saturating_sub(1) { let w=&words[wi]; if w.ends_with(',') || w.ends_with('—') || w.ends_with('–') || w.ends_with('"') || w.ends_with('”') || w.ends_with('’') { cand_bonuses.entry(wi+1).or_insert(-0.3); } }
    }
    if cand_bonuses.len() < cores.len()+1 {
        let step = std::cmp::max(1, words.len() / std::cmp::max(1, cores.len()*2));
        let mut wi=1usize; while wi < words.len() { cand_bonuses.entry(wi).or_insert(-1.8); wi+=step; }
    }
    let iast_stems = iast_slp1_tokens(&words);
    let infos: Vec<AnchorInfo> = cores.iter().map(|c| find_core_anchor_hits(c, &words, Some(&iast_stems))).collect();
    for inf in &infos { for &oh in &inf.opening_hits { if oh <= words.len() { cand_bonuses.entry(oh).or_insert(1.5); } } }
    let word_bounds = solve_monotone_span_dp(&infos, &cand_bonuses, &words, Some(cores.len()), true, None);
    let mut results: Vec<String> = Vec::new();
    for k in 0..cores.len() {
        let ws = word_bounds[k]; let we = word_bounds[k+1];
        if we <= ws { results.push(String::new()); }
        else { results.push(en_text[spans[ws].0..spans[we-1].1].trim().to_string()); }
    }
    results
}

pub fn align_cores_to_translation_dp(cores:&[String], en_words:&[String], c_start: usize, upcoming_cores: Option<&[String]>) -> (HashMap<String,usize>, Vec<usize>, usize) {
    let n_cores = cores.len();
    let wlen = en_words.len();
    if n_cores==0 { return (HashMap::new(), vec![], 0); }
    if wlen==0 {
        let mut starts = HashMap::new();
        let mut skip = Vec::new();
        for i in 0..n_cores { starts.insert((c_start+i).to_string(), 0usize); skip.push(c_start+i); }
        return (starts, skip, 0);
    }
    let upcoming: Vec<String> = upcoming_cores.map(|u| u.iter().take(2).cloned().collect()).unwrap_or_default();
    let mut all_cores = cores.to_vec(); all_cores.extend(upcoming.iter().cloned());
    let mut cand_bonuses = candidate_word_starts(en_words);
    let iast_stems = iast_slp1_tokens(en_words);
    let infos: Vec<AnchorInfo> = all_cores.iter().map(|c| find_core_anchor_hits(c, en_words, Some(&iast_stems))).collect();
    for inf in &infos { for &oh in &inf.opening_hits { if oh <= wlen { cand_bonuses.entry(oh).or_insert(1.5); } } }
    let word_bounds = solve_monotone_span_dp(&infos, &cand_bonuses, en_words, Some(n_cores), false, Some(n_cores));
    let mut starts: HashMap<String,usize> = HashMap::new();
    for i in 0..n_cores { starts.insert((c_start+i).to_string(), word_bounds[i]); }
    let mut next_en = word_bounds[n_cores];
    let mut skips: Vec<usize> = (0..n_cores).filter(|&i| word_bounds[i+1]==word_bounds[i]).map(|i| c_start+i).collect();
    if next_en==0 && wlen>0 && skips.len()==n_cores {
        skips = (1..n_cores).map(|i| c_start+i).collect();
        for i in 1..n_cores { starts.insert((c_start+i).to_string(), wlen); }
        next_en = wlen;
    }
    (starts, skips, next_en)
}

pub fn local_translation_generate_fn(prompt_text: &str) -> String {
    let parsed = parse_translation_matcher_prompt(prompt_text);
    if parsed.is_none() { return "{\"starts\":{},\"skip\":[],\"next_en\":0}".to_string(); }
    let (c_start, cores, en_words, upcoming_cores) = parsed.unwrap();
    let (starts, skips, next_en) = align_cores_to_translation_dp(&cores, &en_words, c_start, Some(&upcoming_cores));
    // JSON
    let mut starts_json = serde_json::Map::new();
    // preserve insertion order by numeric key
    let mut keys: Vec<usize> = (0..cores.len()).map(|i| c_start+i).collect();
    for k in keys { let v = *starts.get(&k.to_string()).unwrap_or(&0); starts_json.insert(k.to_string(), serde_json::Value::Number(serde_json::Number::from(v as u64))); }
    let mut obj = serde_json::Map::new();
    obj.insert("starts".to_string(), serde_json::Value::Object(starts_json));
    obj.insert("skip".to_string(), serde_json::Value::Array(skips.into_iter().map(|x| serde_json::Value::Number(serde_json::Number::from(x as u64))).collect()));
    obj.insert("next_en".to_string(), serde_json::Value::Number(serde_json::Number::from(next_en as u64)));
    serde_json::Value::Object(obj).to_string()
}

pub fn parse_translation_matcher_prompt(prompt_text:&str) -> Option<(usize, Vec<String>, Vec<String>, Vec<String>)> {
    if !prompt_text.contains("CORE TEXTS:\n") || !prompt_text.contains("TRANSLATION WORDS") { return None; }
    let core_sec = prompt_text.split("CORE TEXTS:\n").nth(1)?.split("\n\nTRANSLATION WORDS").next()?;
    let core_re = re_f(r"(?m)^(?:core\[(\d+)\]:|\[(\d+)\])[ \t]*(?:✓[ \t]*|\{[^}\n]*\}[ \t]*)?(.*)$");
    let mut core_matches: Vec<(usize,String)> = Vec::new();
    for cap in core_re.captures_iter(core_sec) {
        if let Ok(cap)=cap { let idx: usize = cap.get(1).or_else(|| cap.get(2)).unwrap().as_str().parse().ok()?; let txt = cap.get(3).unwrap().as_str().trim().to_string(); core_matches.push((idx,txt)); }
    }
    if core_matches.is_empty() { return None; }
    let c_start = core_matches[0].0;
    let cores: Vec<String> = core_matches.into_iter().map(|(_,t)| t).collect();

    let after_tw_parts: Vec<String> = re_f(r"TRANSLATION WORDS[^\n]*:\n").splitn(prompt_text, 2).filter_map(|x| x.ok().map(|s| s.to_string())).collect();
    if after_tw_parts.len() < 2 { return None; }
    let after_tw = after_tw_parts[1].clone();
    let tw_body_parts: Vec<String> = re_f(r"\n\n(?:UPCOMING CORES|BILINGUAL|Reply with ONLY)").splitn(&after_tw, 2).filter_map(|x| x.ok().map(|s| s.to_string())).collect();
    let tw_body = tw_body_parts.first().cloned().unwrap_or_else(|| after_tw.clone());
    let raw_tokens: Vec<String> = tw_body.split_whitespace().map(|s| s.to_string()).collect();
    let en_words = if raw_tokens.len()>=2 && raw_tokens[0]=="[0]" {
        raw_tokens.into_iter().filter(|tok| !re_f(r"^\[\d+\]$").is_match(tok).unwrap_or(false)).collect()
    } else { raw_tokens };

    let mut upcoming: Vec<String> = Vec::new();
    if after_tw.contains("UPCOMING CORES") {
        let up_sec = after_tw.split("UPCOMING CORES").nth(1).unwrap_or("").split("\n\n").next().unwrap_or("");
        let up_re = re_f(r"(?m)^(?:core\[\d+\]:|\[\d+\])[ \t]*(.*)$");
        for cap in up_re.captures_iter(up_sec) { if let Ok(cap)=cap { upcoming.push(cap.get(1).unwrap().as_str().trim().to_string()); } }
    }
    Some((c_start, cores, en_words, upcoming))
}

pub fn refine_translation_mapping(raw_reply:&str, prompt_text:&str) -> String {
    let parsed = parse_translation_matcher_prompt(prompt_text);
    if parsed.is_none() { return raw_reply.to_string(); }
    let (c_start, cores, en_words, _upcoming) = parsed.unwrap();
    let wlen = en_words.len();
    let n_cores = cores.len();
    let cand_bonuses = candidate_word_starts(&en_words);
    // parse JSON
    let json_str = if let Ok(Some(m)) = re_f(r"(?s)\{.*\}").find(raw_reply) { m.as_str().to_string() } else { raw_reply.to_string() };
    let data: serde_json::Value = match serde_json::from_str(&json_str) { Ok(v)=>v, Err(_) => return local_translation_generate_fn(prompt_text) };
    let starts_obj = match data.get("starts").and_then(|v| v.as_object()) { Some(o)=>o, None => return local_translation_generate_fn(prompt_text) };
    let mut raw_starts: HashMap<usize,usize> = HashMap::new();
    for (k,v) in starts_obj { if let (Ok(ki), Some(vi)) = (k.parse::<usize>(), v.as_u64()) { raw_starts.insert(ki, vi as usize); } }
    let mut next_en = data.get("next_en").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let max_v = std::cmp::max(next_en, raw_starts.values().cloned().max().unwrap_or(0));
    if max_v > wlen && max_v <= 2*wlen+2 {
        raw_starts = raw_starts.into_iter().map(|(k,v)| (k, v/2)).collect();
        next_en = std::cmp::min(wlen, next_en/2);
    }
    let mut bounds: Vec<usize> = vec![0];
    for k in 1..n_cores {
        let mut v = std::cmp::min(wlen, std::cmp::max(*bounds.last().unwrap(), *raw_starts.get(&(c_start+k)).unwrap_or(bounds.last().unwrap())));
        if !cand_bonuses.contains_key(&v) {
            let mut snapped = None;
            for delta in [-1i64,1i64] {
                let nv = v as i64 + delta;
                if nv>0 && (nv as usize) <= wlen && (nv as usize) >= *bounds.last().unwrap() && *cand_bonuses.get(&(nv as usize)).unwrap_or(&0.0) >= 2.5 { snapped = Some(nv as usize); break; }
            }
            if let Some(nv)=snapped { v=nv; }
        }
        bounds.push(v);
    }
    next_en = std::cmp::min(wlen, std::cmp::max(*bounds.last().unwrap(), next_en));
    if !cand_bonuses.contains_key(&next_en) {
        for delta in [-1i64,1i64] { let nv = next_en as i64 + delta; if nv>=(*bounds.last().unwrap() as i64) && (nv as usize) <= wlen && *cand_bonuses.get(&(nv as usize)).unwrap_or(&0.0) >= 2.5 { next_en = nv as usize; break; } }
    }
    bounds.push(next_en);
    let mut skips: Vec<usize> = Vec::new();
    for i in 0..n_cores { if bounds[i+1]==bounds[i] { skips.push(c_start+i); } }
    if next_en==0 && wlen>0 && skips.len()==n_cores { return local_translation_generate_fn(prompt_text); }
    let mut starts_json = serde_json::Map::new();
    for i in 0..n_cores { starts_json.insert((c_start+i).to_string(), serde_json::Value::Number(serde_json::Number::from(bounds[i] as u64))); }
    let mut obj = serde_json::Map::new();
    obj.insert("starts".to_string(), serde_json::Value::Object(starts_json));
    obj.insert("skip".to_string(), serde_json::Value::Array(skips.into_iter().map(|x| serde_json::Value::Number(serde_json::Number::from(x as u64))).collect()));
    obj.insert("next_en".to_string(), serde_json::Value::Number(serde_json::Number::from(next_en as u64)));
    serde_json::Value::Object(obj).to_string()
}
