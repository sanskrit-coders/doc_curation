use std::sync::OnceLock;
use toml::Value;

fn cfg() -> &'static Value {
    static CFG: OnceLock<Value> = OnceLock::new();
    CFG.get_or_init(|| {
        let s = include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/doc_curation/llm/proofreader/data/prompts.toml"
        ));
        s.parse::<Value>().expect("prompts.toml parse")
    })
}

fn s(key: &str) -> &'static str {
    cfg().get(key).and_then(|v| v.as_str()).unwrap_or("")
}

fn arr(key: &str) -> &'static Vec<Value> {
    static _DUMMY: std::sync::OnceLock<Vec<Value>> = std::sync::OnceLock::new();
    // not ideal for dynamic keys; use direct lookups instead
    let _ = _DUMMY;
    // fallback not used
    unimplemented!()
}

pub fn interleaver_system_prompt() -> &'static str { s("interleaver_system_prompt") }
pub fn padapatha_accent_system_prompt() -> &'static str { s("padapatha_accent_system_prompt") }

pub fn build_system_prompt(
    clause_newlines: bool,
    suggest_corrections: bool,
    markdown_cleanup: bool,
    extra_instructions: &str,
    variant: usize,
) -> String {
    let c = cfg();
    let openers = c.get("openers").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    let opener = openers.get(variant % openers.len().max(1)).and_then(|v| v.as_str()).unwrap_or("");
    let sug_block = if suggest_corrections { s("suggestion_rules_on") } else { s("suggestion_rules_off") };
    let flow_block_owned: String;
    let flow_block = if clause_newlines {
        let variants = c.get("clause_newlines_variants").and_then(|v| v.as_array()).cloned().unwrap_or_default();
        flow_block_owned = variants.get(variant % variants.len().max(1)).and_then(|v| v.as_str()).unwrap_or("").to_string();
        flow_block_owned.as_str()
    } else {
        s("clause_newlines_off")
    };
    let md_block = if markdown_cleanup { s("markdown_cleanup_on") } else { s("markdown_cleanup_minimal") };

    let mut sections: Vec<String> = vec![
        opener.to_string(),
        s("core_separation_rules").to_string(),
        sug_block.to_string(),
        flow_block.to_string(),
        md_block.to_string(),
    ];
    let extra = extra_instructions.trim();
    if !extra.is_empty() {
        sections.push(format!("### Additional Instructions\n{}", extra));
    }
    sections.join("\n\n")
}
