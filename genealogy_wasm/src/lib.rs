//! Thin `extern "C"` WebAssembly boundary over `genealogy_core` + `sanscript`.
//!
//! Keeps the full `GeniGenealogy`, lazy `SearchIndex`, and lazy `ReverseAdj` in
//! WASM linear memory so the browser JS (`genealogy-lookup.js`) stays a pure UI
//! wrapper with zero duplicated graph/search/normalization logic.

use genealogy_core::{
    annotate_path_levels, find_common_ancestors, find_kinship_paths_detailed_with_rev,
    find_people_indexed, parse_genealogy_toml, walk_lineage, GeniGenealogy, GeniPerson,
    PathOptions, PathStep, ReverseAdj, SearchIndex, SearchOptions,
};
use serde::Serialize;
use std::slice;
use std::str;
use std::sync::Mutex;

struct LoadedDb {
    gen: GeniGenealogy,
    search_idx: Option<SearchIndex>,
    rev_adj: Option<ReverseAdj>,
}

static DB: Mutex<Option<LoadedDb>> = Mutex::new(None);

fn alloc_raw(len: usize) -> *mut u8 {
    let mut v: Vec<u8> = Vec::with_capacity(len + 8);
    v.resize(len + 8, 0);
    let cap = v.capacity();
    v[..8].copy_from_slice(&(cap as u64).to_le_bytes()[..8]);
    let ptr = v.as_mut_ptr();
    std::mem::forget(v);
    unsafe { ptr.add(8) }
}

fn return_bytes(bytes: &[u8], out_len: *mut usize) -> *mut u8 {
    let data = alloc_raw(bytes.len());
    unsafe {
        if !bytes.is_empty() {
            slice::from_raw_parts_mut(data, bytes.len()).copy_from_slice(bytes);
        }
        *out_len = bytes.len();
    }
    data
}

fn return_json<T: Serialize>(val: &T, out_len: *mut usize) -> *mut u8 {
    let s = serde_json::to_string(val)
        .unwrap_or_else(|e| format!(r#"{{"error":"serialize error: {e}"}}"#));
    return_bytes(s.as_bytes(), out_len)
}

fn return_err(msg: &str, out_len: *mut usize) -> *mut u8 {
    #[derive(Serialize)]
    struct ErrObj<'a> {
        error: &'a str,
    }
    return_json(&ErrObj { error: msg }, out_len)
}

unsafe fn read_str<'a>(ptr: *const u8, len: usize) -> &'a str {
    if len == 0 {
        return "";
    }
    str::from_utf8_unchecked(slice::from_raw_parts(ptr, len))
}

#[no_mangle]
pub extern "C" fn geni_alloc(len: usize) -> *mut u8 {
    alloc_raw(len)
}

#[no_mangle]
pub extern "C" fn geni_dealloc(ptr: *mut u8) {
    if ptr.is_null() {
        return;
    }
    unsafe {
        let base = ptr.sub(8);
        let header = slice::from_raw_parts(base, 8);
        let mut cap_bytes = [0u8; 8];
        cap_bytes.copy_from_slice(header);
        let cap = u64::from_le_bytes(cap_bytes) as usize;
        drop(Vec::from_raw_parts(base, cap, cap));
    }
}

#[derive(Serialize)]
struct Chip {
    id: String,
    name: String,
    birth_year: Option<String>,
}

fn make_chip(gen: &GeniGenealogy, pid: &str) -> Chip {
    if let Some(p) = gen.people.get(pid) {
        Chip {
            id: p.id.clone(),
            name: p.name.clone(),
            birth_year: p.birth_year.clone(),
        }
    } else {
        Chip {
            id: pid.to_string(),
            name: pid.to_string(),
            birth_year: None,
        }
    }
}

#[derive(Serialize)]
struct PersonCardDto<'a> {
    id: &'a str,
    name: &'a str,
    url: &'a str,
    gender: Option<&'a str>,
    deceased: bool,
    birth: Option<&'a str>,
    birth_year: Option<&'a str>,
    death: Option<&'a str>,
    death_year: Option<&'a str>,
    location: Option<&'a str>,
    rel_to_root: Option<&'a str>,
    rel_to_spouse: Option<&'a str>,
    capped_branch_hop: Option<usize>,
    parents: Vec<Chip>,
    spouses: Vec<Chip>,
    children: Vec<Chip>,
    siblings: Vec<Chip>,
    root_id: &'a str,
    spouse_root_id: Option<&'a str>,
}

fn make_card<'a>(gen: &'a GeniGenealogy, p: &'a GeniPerson) -> PersonCardDto<'a> {
    let chips = |ids: &[String]| -> Vec<Chip> { ids.iter().map(|id| make_chip(gen, id)).collect() };
    PersonCardDto {
        id: &p.id,
        name: &p.name,
        url: &p.url,
        gender: p.gender.as_deref(),
        deceased: p.deceased,
        birth: p.birth.as_deref(),
        birth_year: p.birth_year.as_deref(),
        death: p.death.as_deref(),
        death_year: p.death_year.as_deref(),
        location: p.location.as_deref(),
        rel_to_root: p.rel_to_root.as_deref(),
        rel_to_spouse: p.rel_to_spouse.as_deref(),
        capped_branch_hop: p.capped_branch_hop,
        parents: chips(&p.parents),
        spouses: chips(&p.spouses),
        children: chips(&p.children),
        siblings: chips(&p.siblings),
        root_id: &gen.root_id,
        spouse_root_id: gen.spouse_root_id.as_deref(),
    }
}

#[no_mangle]
pub extern "C" fn geni_load_toml(
    toml_ptr: *const u8,
    toml_len: usize,
    out_len: *mut usize,
) -> *mut u8 {
    let txt = unsafe { read_str(toml_ptr, toml_len) };
    let gen = match parse_genealogy_toml(txt) {
        Ok(g) => g,
        Err(e) => return return_err(&e, out_len),
    };
    store_loaded_db(gen, out_len)
}

#[no_mangle]
pub extern "C" fn geni_load_json(
    json_ptr: *const u8,
    json_len: usize,
    out_len: *mut usize,
) -> *mut u8 {
    let txt = unsafe { read_str(json_ptr, json_len) };
    let gen: GeniGenealogy = match serde_json::from_str(txt) {
        Ok(g) => g,
        Err(e) => return return_err(&format!("JSON parse error: {e}"), out_len),
    };
    store_loaded_db(gen, out_len)
}

fn store_loaded_db(mut gen: GeniGenealogy, out_len: *mut usize) -> *mut u8 {
    if gen.total_people == 0 {
        gen.total_people = gen.people.len();
    }
    let brah_count = gen
        .people
        .values()
        .filter(|p| p.capped_branch_hop.is_none())
        .count();
    #[derive(Serialize)]
    struct LoadSummary<'a> {
        ok: bool,
        root_id: &'a str,
        spouse_root_id: Option<&'a str>,
        scraped_at: &'a str,
        total_people: usize,
        brahmana_count: usize,
        union_count: usize,
    }
    let summary = LoadSummary {
        ok: true,
        root_id: &gen.root_id,
        spouse_root_id: gen.spouse_root_id.as_deref(),
        scraped_at: &gen.scraped_at,
        total_people: gen.total_people,
        brahmana_count: brah_count,
        union_count: gen.unions.len(),
    };
    let ptr = return_json(&summary, out_len);
    *DB.lock().unwrap() = Some(LoadedDb {
        gen,
        search_idx: None,
        rev_adj: None,
    });
    ptr
}

fn ensure_search_idx(db: &mut LoadedDb) {
    if db.search_idx.is_none() {
        db.search_idx = Some(SearchIndex::build(&db.gen));
    }
}

fn ensure_rev_adj(db: &mut LoadedDb) {
    if db.rev_adj.is_none() {
        db.rev_adj = Some(ReverseAdj::build(&db.gen));
    }
}

#[no_mangle]
pub extern "C" fn geni_get_person(
    id_ptr: *const u8,
    id_len: usize,
    out_len: *mut usize,
) -> *mut u8 {
    let q = unsafe { read_str(id_ptr, id_len) }.trim();
    let mut guard = DB.lock().unwrap();
    let Some(db) = guard.as_mut() else {
        return return_err("Database not loaded", out_len);
    };
    if let Some(p) = db.gen.people.get(q) {
        return return_json(&make_card(&db.gen, p), out_len);
    }
    ensure_search_idx(db);
    let idx = db.search_idx.as_ref().unwrap();
    match find_people_indexed(
        &db.gen,
        idx,
        q,
        false,
        SearchOptions {
            fuzzy: false,
            regex: false,
        },
    ) {
        Ok(hits) => {
            if let Some(p) = hits.first() {
                return_json(&make_card(&db.gen, p), out_len)
            } else {
                return_err(&format!("Profile ID {q} not found."), out_len)
            }
        }
        Err(e) => return_err(&e, out_len),
    }
}

#[no_mangle]
pub extern "C" fn geni_find_people(
    query_ptr: *const u8,
    query_len: usize,
    brah_only: u32,
    fuzzy: u32,
    regex: u32,
    limit: usize,
    out_len: *mut usize,
) -> *mut u8 {
    let q = unsafe { read_str(query_ptr, query_len) };
    let mut guard = DB.lock().unwrap();
    let Some(db) = guard.as_mut() else {
        return return_err("Database not loaded", out_len);
    };
    let effective_q = if q.trim().is_empty() {
        db.gen.root_id.clone()
    } else {
        q.trim().to_string()
    };
    ensure_search_idx(db);
    let idx = db.search_idx.as_ref().unwrap();
    let opts = SearchOptions {
        fuzzy: fuzzy != 0,
        regex: regex != 0,
    };
    let hits = match find_people_indexed(&db.gen, idx, &effective_q, brah_only != 0, opts) {
        Ok(h) => h,
        Err(e) => return return_err(&e, out_len),
    };

    #[derive(Serialize)]
    struct HitRow<'a> {
        id: &'a str,
        name: &'a str,
        birth: Option<&'a str>,
        birth_year: Option<&'a str>,
        death_year: Option<&'a str>,
        deceased: bool,
        location: Option<&'a str>,
        rel_to_root: Option<&'a str>,
        rel_to_spouse: Option<&'a str>,
        capped_branch_hop: Option<usize>,
        parents_count: usize,
        spouses_count: usize,
        children_count: usize,
    }
    #[derive(Serialize)]
    struct SearchDto<'a> {
        total: usize,
        hits: Vec<HitRow<'a>>,
        single_card: Option<PersonCardDto<'a>>,
    }
    let cap = if limit == 0 { 150 } else { limit };
    let single_card = if hits.len() == 1 {
        Some(make_card(&db.gen, hits[0]))
    } else {
        None
    };
    let rows: Vec<HitRow<'_>> = hits
        .iter()
        .take(cap)
        .map(|p| HitRow {
            id: &p.id,
            name: &p.name,
            birth: p.birth.as_deref(),
            birth_year: p.birth_year.as_deref(),
            death_year: p.death_year.as_deref(),
            deceased: p.deceased,
            location: p.location.as_deref(),
            rel_to_root: p.rel_to_root.as_deref(),
            rel_to_spouse: p.rel_to_spouse.as_deref(),
            capped_branch_hop: p.capped_branch_hop,
            parents_count: p.parents.len(),
            spouses_count: p.spouses.len(),
            children_count: p.children.len(),
        })
        .collect();
    return_json(
        &SearchDto {
            total: hits.len(),
            hits: rows,
            single_card,
        },
        out_len,
    )
}

#[no_mangle]
pub extern "C" fn geni_shortest_paths(
    from_ptr: *const u8,
    from_len: usize,
    to_ptr: *const u8,
    to_len: usize,
    n: usize,
    chordless: u32,
    fuzzy: u32,
    regex: u32,
    out_len: *mut usize,
) -> *mut u8 {
    let from_q = unsafe { read_str(from_ptr, from_len) };
    let to_q = unsafe { read_str(to_ptr, to_len) };
    let mut guard = DB.lock().unwrap();
    let Some(db) = guard.as_mut() else {
        return return_err("Database not loaded", out_len);
    };
    ensure_search_idx(db);
    ensure_rev_adj(db);
    let idx = db.search_idx.as_ref().unwrap();
    let opts = SearchOptions {
        fuzzy: fuzzy != 0,
        regex: regex != 0,
    };
    let a_hits = match find_people_indexed(&db.gen, idx, from_q, false, opts) {
        Ok(h) => h,
        Err(e) => return return_err(&format!("From: {e}"), out_len),
    };
    let Some(pa) = a_hits.first() else {
        return return_err(&format!("Could not find \"{from_q}\"."), out_len);
    };
    let b_hits = match find_people_indexed(&db.gen, idx, to_q, false, opts) {
        Ok(h) => h,
        Err(e) => return return_err(&format!("To: {e}"), out_len),
    };
    let Some(pb) = b_hits.first() else {
        return return_err(&format!("Could not find \"{to_q}\"."), out_len);
    };

    let pa_id = pa.id.clone();
    let pb_id = pb.id.clone();
    let rev = db.rev_adj.as_ref().unwrap();
    let res = find_kinship_paths_detailed_with_rev(
        &db.gen,
        rev,
        &pa_id,
        &pb_id,
        n.max(1),
        PathOptions {
            chordless: chordless != 0,
            ..Default::default()
        },
    );

    #[derive(Serialize)]
    struct StepDto<'a> {
        id: &'a str,
        name: &'a str,
        birth_year: Option<&'a str>,
        edge: String,
        level: usize,
    }
    #[derive(Serialize)]
    struct PathsDto<'a> {
        from: Chip,
        to: Chip,
        min_hops: Option<usize>,
        truncated: bool,
        searched_up_to_hops: usize,
        paths: Vec<Vec<StepDto<'a>>>,
    }
    let paths_dto: Vec<Vec<StepDto<'_>>> = res
        .paths
        .into_iter()
        .map(|steps| {
            annotate_path_levels(&steps)
                .into_iter()
                .map(|ann| {
                    let p = db.gen.people.get(&ann.id);
                    StepDto {
                        id: p.map(|x| x.id.as_str()).unwrap_or(""),
                        name: p.map(|x| x.name.as_str()).unwrap_or(""),
                        birth_year: p.and_then(|x| x.birth_year.as_deref()),
                        edge: ann.edge,
                        level: ann.level,
                    }
                })
                .collect()
        })
        .collect();

    return_json(
        &PathsDto {
            from: make_chip(&db.gen, &pa_id),
            to: make_chip(&db.gen, &pb_id),
            min_hops: res.min_hops,
            truncated: res.truncated,
            searched_up_to_hops: res.searched_up_to_hops,
            paths: paths_dto,
        },
        out_len,
    )
}

#[no_mangle]
pub extern "C" fn geni_common_ancestors(
    from_ptr: *const u8,
    from_len: usize,
    to_ptr: *const u8,
    to_len: usize,
    max_gen: usize,
    fuzzy: u32,
    regex: u32,
    out_len: *mut usize,
) -> *mut u8 {
    let from_q = unsafe { read_str(from_ptr, from_len) };
    let to_q = unsafe { read_str(to_ptr, to_len) };
    let mut guard = DB.lock().unwrap();
    let Some(db) = guard.as_mut() else {
        return return_err("Database not loaded", out_len);
    };
    ensure_search_idx(db);
    let idx = db.search_idx.as_ref().unwrap();
    let opts = SearchOptions {
        fuzzy: fuzzy != 0,
        regex: regex != 0,
    };
    let a_hits = match find_people_indexed(&db.gen, idx, from_q, false, opts) {
        Ok(h) => h,
        Err(e) => return return_err(&format!("From: {e}"), out_len),
    };
    let Some(pa) = a_hits.first() else {
        return return_err(&format!("Could not find \"{from_q}\"."), out_len);
    };
    let b_hits = match find_people_indexed(&db.gen, idx, to_q, false, opts) {
        Ok(h) => h,
        Err(e) => return return_err(&format!("To: {e}"), out_len),
    };
    let Some(pb) = b_hits.first() else {
        return return_err(&format!("Could not find \"{to_q}\"."), out_len);
    };

    let pa_id = pa.id.clone();
    let pb_id = pb.id.clone();
    let res = find_common_ancestors(&db.gen, &pa_id, &pb_id, max_gen);

    #[derive(Serialize)]
    struct AncestorRowDto<'a> {
        id: &'a str,
        name: &'a str,
        birth_year: Option<&'a str>,
        death_year: Option<&'a str>,
        deceased: bool,
        gen_a: usize,
        gen_b: usize,
        is_lowest: bool,
        lineage_a: Vec<Chip>,
        lineage_b: Vec<Chip>,
    }
    #[derive(Serialize)]
    struct CommonDto<'a> {
        from: Chip,
        to: Chip,
        max_generations: usize,
        ancestors_a: usize,
        ancestors_b: usize,
        common: Vec<AncestorRowDto<'a>>,
    }

    let common: Vec<AncestorRowDto<'_>> = res
        .common
        .into_iter()
        .map(|c| {
            let p = db.gen.people.get(&c.id);
            let lin_a = c
                .lineage_a
                .iter()
                .map(|id| make_chip(&db.gen, id))
                .collect();
            let lin_b = c
                .lineage_b
                .iter()
                .map(|id| make_chip(&db.gen, id))
                .collect();
            AncestorRowDto {
                id: p.map(|x| x.id.as_str()).unwrap_or(""),
                name: p.map(|x| x.name.as_str()).unwrap_or(""),
                birth_year: p.and_then(|x| x.birth_year.as_deref()),
                death_year: p.and_then(|x| x.death_year.as_deref()),
                deceased: p.is_some_and(|x| x.deceased),
                gen_a: c.gen_a,
                gen_b: c.gen_b,
                is_lowest: c.is_lowest,
                lineage_a: lin_a,
                lineage_b: lin_b,
            }
        })
        .collect();

    return_json(
        &CommonDto {
            from: make_chip(&db.gen, &pa_id),
            to: make_chip(&db.gen, &pb_id),
            max_generations: res.max_generations,
            ancestors_a: res.ancestors_a,
            ancestors_b: res.ancestors_b,
            common,
        },
        out_len,
    )
}

#[no_mangle]
pub extern "C" fn geni_walk_lineage(
    start_ptr: *const u8,
    start_len: usize,
    ancestors: u32,
    max_depth: usize,
    fuzzy: u32,
    regex: u32,
    out_len: *mut usize,
) -> *mut u8 {
    let q = unsafe { read_str(start_ptr, start_len) };
    let mut guard = DB.lock().unwrap();
    let Some(db) = guard.as_mut() else {
        return return_err("Database not loaded", out_len);
    };
    ensure_search_idx(db);
    let idx = db.search_idx.as_ref().unwrap();
    let opts = SearchOptions {
        fuzzy: fuzzy != 0,
        regex: regex != 0,
    };
    let hits = match find_people_indexed(&db.gen, idx, q, false, opts) {
        Ok(h) => h,
        Err(e) => return return_err(&e, out_len),
    };
    let Some(start) = hits.first() else {
        return return_err(&format!("Could not find \"{q}\"."), out_len);
    };
    let start_id = start.id.clone();
    let depth = max_depth.clamp(1, 12);
    let walked = walk_lineage(&db.gen, &start_id, ancestors != 0, depth);

    #[derive(Serialize)]
    struct WalkRowDto<'a> {
        depth: usize,
        id: &'a str,
        name: &'a str,
        birth_year: Option<&'a str>,
        death_year: Option<&'a str>,
    }
    #[derive(Serialize)]
    struct WalkDto<'a> {
        start: Chip,
        ancestors: bool,
        items: Vec<WalkRowDto<'a>>,
    }
    let items: Vec<WalkRowDto<'_>> = walked
        .into_iter()
        .map(|(d, pid)| {
            let p = db.gen.people.get(&pid);
            WalkRowDto {
                depth: d,
                id: p.map(|x| x.id.as_str()).unwrap_or(""),
                name: p.map(|x| x.name.as_str()).unwrap_or(""),
                birth_year: p.and_then(|x| x.birth_year.as_deref()),
                death_year: p.and_then(|x| x.death_year.as_deref()),
            }
        })
        .collect();
    return_json(
        &WalkDto {
            start: make_chip(&db.gen, &start_id),
            ancestors: ancestors != 0,
            items,
        },
        out_len,
    )
}

#[no_mangle]
pub extern "C" fn geni_normalize_indic_token(
    raw_ptr: *const u8,
    raw_len: usize,
    out_len: *mut usize,
) -> *mut u8 {
    let raw = unsafe { read_str(raw_ptr, raw_len) };
    let norm = sanscript::normalize_indic_token(raw);
    return_bytes(norm.as_bytes(), out_len)
}

#[no_mangle]
pub extern "C" fn geni_annotate_path_levels(
    steps_json_ptr: *const u8,
    steps_json_len: usize,
    out_len: *mut usize,
) -> *mut u8 {
    let raw = unsafe { read_str(steps_json_ptr, steps_json_len) };
    let Ok(steps) = serde_json::from_str::<Vec<PathStep>>(raw) else {
        return return_err("Invalid steps JSON", out_len);
    };
    let ann = annotate_path_levels(&steps);
    return_json(&ann, out_len)
}
