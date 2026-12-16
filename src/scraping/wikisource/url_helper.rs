use percent_encoding::{utf8_percent_encode, NON_ALPHANUMERIC};
use serde_json::Value;

pub fn get_url_suffix(id: i64, id_base: &str, width: usize, transliterate_id: bool) -> String {
    let mut id_str = format!("{id:0width$}");
    if transliterate_id {
        if let Some(deva) = sanscript::transliterate_named(&id_str, "slp1", "devanagari") {
            id_str = deva;
        }
    }
    let full_id = if id_base.ends_with('/') {
        format!("{id_base}{id_str}")
    } else {
        format!("{id_base}_{id_str}")
    };
    utf8_percent_encode(&full_id, NON_ALPHANUMERIC).to_string()
}

pub fn get_wiki_path(subunit_path: &[i64], unit_data: &Value, width: usize) -> String {
    let list: Vec<&str> = unit_data
        .get("unitNameListInSite")
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().filter_map(|x| x.as_str()).collect())
        .unwrap_or_default();
    subunit_path
        .iter()
        .zip(list.iter())
        .map(|(&su, base)| get_url_suffix(su, base, width, true))
        .collect::<Vec<_>>()
        .join("/")
}

pub fn generic_url_maker(
    subunit_path: &[i64],
    unit_data: &Value,
    url_text_id: &str,
    width: usize,
) -> String {
    let enc_id = utf8_percent_encode(url_text_id, NON_ALPHANUMERIC).to_string();
    let wp = get_wiki_path(subunit_path, unit_data, width);
    format!("https://sa.wikisource.org/wiki/{enc_id}/{wp}").replace("wiki//", "")
}
