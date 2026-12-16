//! Port of `doc_curation.llm.proofreader`.

pub mod accent_helper;
pub mod backend;
pub mod block_auditor;
pub mod block_splitter;
pub mod cluster_splitter;
pub mod cross_recension;
pub mod dataset;
pub mod distill;
pub mod giant_block_fixer;
pub mod guards;
pub mod interleave_aligner;
pub mod interleave_helper;
pub mod kaggle_runner;
pub mod prompts;
pub mod text_normalizer;
pub mod translation_aligner;
pub mod vlm_footnote_auditor;

#[cfg(test)]
mod tests {
    use super::block_splitter::*;
    use super::guards::*;
    use super::interleave_aligner::*;
    use super::interleave_helper::*;
    use super::kaggle_runner::save_adapter_locally;
    use super::prompts::*;
    use super::text_normalizer::*;
    use super::translation_aligner::*;
    use rand::rngs::StdRng;
    use rand::SeedableRng;
    use serde_json::json;
    use std::collections::HashMap;
    use std::fs;

    #[test]
    fn test_prompts_toggle_clause_newlines_and_extra() {
        let p_off = build_system_prompt(false, true, false, "", 0);
        let p_on = build_system_prompt(
            true,
            false,
            false,
            "Always put each हेतुः phrase on a fresh line.",
            0,
        );
        assert!(p_off.contains("Inline-Only Line Flow"));
        assert!(p_on.contains("Sentence & Syntactic Phrase / Clause Line Breaks"));
        assert!(p_on.contains("Do NOT alter source characters"));
        assert!(p_on.contains("Always put each हेतुः phrase on a fresh line."));
    }

    #[test]
    fn test_mask_and_restore_mulam_and_state_blocks() {
        let src = "अथ जगत्कारणम्।\n\n<details><summary>मूलम्</summary>\nजगत्कारणं ब्रह्मेति।\n</details>\n\nइत्य् उक्तम्।";
        let (masked, masks) = mask_protected_blocks(src, true, true);
        assert!(masked.contains("<<MULAM_0000>>"));
        assert!(!masked.contains("जगत्कारणं ब्रह्मेति"));
        assert_eq!(restore_protected_blocks(&masked, &masks), src);

        let src2 = "<details><summary>LLM proofreading state</summary>\n\n- Status: in progress (`[[P10]]` done)\n\n</details>\n\n<details open><summary>LLM proofreading state</summary>\n\n- Alternate open block\n\n</details>\n\nअथ जगत्कारणम्।";
        let (masked2, masks2) = mask_protected_blocks(src2, true, true);
        assert!(!masked2.contains("LLM proofreading state"));
        assert!(!masked2.contains("Alternate open block"));
        assert!(masked2.contains("अथ जगत्कारणम्"));
        assert_eq!(restore_protected_blocks(&masked2, &masks2), src2);
    }

    #[test]
    fn test_canonical_sandhi_skeleton_and_guards() {
        for (a, b) in [
            ("इत्येवम्", "इत्य् एवम्"),
            ("मध्वरिः", "मध्व्-अरिः"),
            ("रामोऽस्ति", "रामो ऽस्ति"),
            ("फलमश्नुते", "फलम् अश्नुते"),
            ("जगत्कारणम्", "जगत्-कारणम्"),
            ("चिदचिद्विलक्षणस्य", "चिद्-अचिद्-विलक्षणस्य"),
            ("देवं सेवितुमेव", "देवं सेवितुम् एव"),
        ] {
            assert_eq!(
                canonical_sandhi_skeleton(a),
                canonical_sandhi_skeleton(b),
                "{a} vs {b}"
            );
        }

        let raw = "धर्मार्थकामाः महोत्सवः स्वप्रकाशाद्वितीयम् मध्वरिः";
        let bad_llm = "धर्म-अर्थ-कामाः महा-उत्सवः स्वप्रकाश-अद्वितीयम् मध्व्-अरिः";
        let fixed = rejoin_merger_violations(raw, bad_llm);
        assert!(fixed.contains("धर्मार्थ-कामाः"));
        assert!(fixed.contains("महोत्सवः"));
        assert!(fixed.contains("स्वप्रकाशाद्वितीयम्"));
        assert!(fixed.contains("मध्व्-अरिः"));

        let raw_s = "जगत्कारणे तषमपि अर्थस्वभावात् क्रियते।";
        let silent_out = "जगत्-कारणे तेषाम् अपि अर्थ-स्वभावात् क्रियते।";
        let guarded = enforce_post_guards(raw_s, silent_out, true);
        assert!(guarded.contains("जगत्-कारणे"));
        assert!(guarded.contains("अर्थ-स्वभावात्"));
        assert!(guarded.contains("[[तषमपि|तेषाम् अपि]]"));
        let reverted = enforce_post_guards(raw_s, silent_out, false);
        assert!(reverted.contains("तषमपि"));
        assert!(!reverted.contains("[["));
    }

    #[test]
    fn test_clean_prastuti_unsplit_and_multiline_typos() {
        let curated = "शिलं+++(=पतितधान्यम्)+++ किम् अनलं भवेद्\nपेटिकाभेद--तत्-सङ्गती [[तषमपि|तेषाम् अपि]] आह।";
        let cleaned = clean_prastuti_target(curated);
        assert!(!cleaned.contains("+++"));
        assert!(cleaned.contains("पेटिकाभेद–तत्-सङ्गती"));
        let mut rng = StdRng::seed_from_u64(0);
        let raw = unsplit_sanskrit_to_raw(&cleaned, &mut rng, true, true, 0.0);
        assert!(raw.contains("पेटिकाभेदतत्सङ्गती"));
        assert!(raw.contains("तषमपि"));
        assert!(!raw.contains("[["));

        let multiline = "तत्र धर्मार्थ-कामानां कारण-विशेषे निश्चिते सति  \nईक्षणादयः प्रवर्तन्ते  \nइति प्रारब्धं जगत्-कारणम्।";
        let mut rng2 = StdRng::seed_from_u64(7);
        let (raw_in, target_out) = inject_realistic_ocr_typo(multiline, &mut rng2, 2).unwrap();
        assert!(target_out.contains("  \n"));
        assert!(target_out.contains("[[") && target_out.contains('|'));
        assert!(!raw_in.contains("  \n"));
    }

    #[test]
    fn test_interleave_helper_and_save_adapter_locally() {
        let comm = "अत्र \"भद्रं कर्णेभिः । स्वस्ति नः\" इति मन्त्रद्वयं पठति । ततः शूर्पम् आदत्ते ॥";
        let segs = split_quote_safe_segments(comm);
        assert_eq!(segs.len(), 2);
        assert!(segs[0].contains("\"भद्रं कर्णेभिः । स्वस्ति नः\""));

        let mut cl = HashMap::new();
        cl.insert(
            "vp".to_string(),
            "<details open><summary>विश्वास-प्रस्तुतिः</summary>\nवेषा᳓य त्वा।\n</details>".to_string(),
        );
        cl.insert(
            "mula".to_string(),
            "<details><summary>मूलम्</summary>\nवेषा॑य त्वा ।\n</details>".to_string(),
        );
        let clusters = vec![cl];
        let plan_json = json!({
            "assignments": [
                {"seg": 0, "core": 0, "role": "viniyoga"},
                {"seg": 1, "core": 0, "role": "tika"},
            ],
            "unmatched_from": 2,
        })
        .to_string();
        let (plan, _) = parse_interleave_json(&plan_json, 1, 2).unwrap();
        let seg_list = vec!["शूर्पम् आदत्ते".to_string(), "वेषाय त्वेति[^12] ॥".to_string()];
        let (md, withheld) = assemble_cluster_blocks(&clusters, &seg_list, &plan, "भट्टभास्करः", true, false, None).unwrap();
        assert_eq!(summary_for_role("भट्टभास्करः", "viniyoga", true, None), "भास्करोक्त-विनियोगः");
        assert!(md.find("भास्करोक्त-विनियोगः").unwrap() < md.find("विश्वास-प्रस्तुतिः").unwrap());
        assert!(md.contains("[12]") && !md.contains("[^12]"));
        assert!(withheld.is_empty());

        let (md_st, withheld_st) = assemble_cluster_blocks(&clusters, &seg_list, &plan, "भट्टभास्करः", true, true, None).unwrap();
        assert!(!md_st.contains("भास्करोक्त-विनियोगः"));
        assert_eq!(withheld_st.len(), 1);

        let tmp = tempfile::tempdir().unwrap();
        let fk = tmp.path().join("kout");
        fs::create_dir_all(fk.join("adapter")).unwrap();
        fs::write(fk.join("adapter/adapter_config.json"), r#"{"r":16}"#).unwrap();
        fs::write(fk.join("adapter/README.md"), "# PEFT card").unwrap();
        fs::write(fk.join("eval_report.json"), r#"{"ok":true}"#).unwrap();
        let dest = save_adapter_locally(&fk, Some(&tmp.path().join("saved_lora"))).unwrap();
        assert!(dest.join("adapter_config.json").is_file());
        assert!(dest.join("MODEL_CARD.md").is_file());
        assert!(dest.join("eval_report.json").is_file());
        assert!(fs::read_to_string(dest.join(".gitignore")).unwrap().contains("*.safetensors"));
    }

    #[test]
    fn test_cross_newline_sandhi_and_us_accents() {
        let raw_u = "<!-- Proofreader-DETAIL-SPLIT 0001 -->\nविश्व᳓कर्मणः समवर्तता᳓धि । नान्यः᳓ प᳓न्था विद्यते᳓ऽयनाय ।";
        let hyp_u = "<!-- Proofreader-DETAIL-SPLIT 0001 -->\nविश्व᳓-कर्मणः समवर्तता᳓धि । नान्यः᳓ प᳓न्था विद्यते᳓ ऽयनाय ।";
        assert_eq!(enforce_post_guards(raw_u, hyp_u, true), hyp_u);

        let raw_merged = "पित्रा सवित्रा निश्चिते सतीक्षणादयः प्रधानस्याचेतनस्यैवंरूपो पृष्टो मृत्युस्तस्यार्थस्य धर्मार्थ परमात्मेति सन्दिह्यते।";
        let llm_out = "पित्रा सवित्रा।  \nनिश्चिते सति  \nईक्षणादयः प्रधानस्याचेतनस्य  \nएवं-रूपो पृष्टो मृत्युः  \nतस्यार्थस्य धर्म-अर्थ परमात्मा\n\nइति सन्दिह्यते।";
        let guarded = enforce_post_guards(raw_merged, llm_out, true);
        assert!(guarded.contains("धर्मार्थ"));
        assert!(!guarded.contains("[["));
        assert!(guarded.contains("पित्रा सवित्रा।  \n"));
        assert!(guarded.contains("निश्चिते सति  \nईक्षणादयः"));
    }

    #[test]
    fn test_slp1_encode_and_apply_roundtrip() {
        use crate::sanskrit::hyphenator::slp1_codec::{apply_slp1_predictions_to_text, encode_curated_sentence};
        let mut rng = StdRng::seed_from_u64(1);
        let enc = encode_curated_sentence("रामो ऽर्थः मध्व्-अरिः विश्व-कर्मणः", &mut rng, false);
        assert!(enc.is_some());

        let out = apply_slp1_predictions_to_text("रामोर्थः विश्व᳓कर्मणः धर्मार्थ", |slp_s| {
            let n = slp_s.chars().count();
            let mut sep = vec![0usize; n];
            let cl = vec![0i64; n];
            if let Some(b) = slp_s.find("rAmorTaH") {
                let ci = slp_s[..b].chars().count();
                sep[ci + 3] = 4;
            }
            if let Some(b) = slp_s.find("viSvakarmaRaH") {
                let ci = slp_s[..b].chars().count();
                sep[ci + 4] = 1;
            }
            if let Some(b) = slp_s.find("DarmArTa") {
                let ci = slp_s[..b].chars().count();
                sep[ci + 4] = 1;
            }
            let probs = sep
                .into_iter()
                .map(|c| {
                    let mut row = vec![0.0; 5];
                    row[c] = 10.0;
                    row
                })
                .collect();
            Ok((probs, cl))
        }, false);
        assert_eq!(out, "रामो ऽर्थः विश्व᳓-कर्मणः धर्मार्थ");
    }

    #[test]
    fn test_block_splitter_and_interleave_aligner_and_translation_dp() {
        for v_eti in ["उपैति", "पर्येति", "समवेति", "पुनरेति", "अध्येति", "आयुरेति"] {
            assert!(!is_genuine_iti(&format!("स एतम् {v_eti} ।")), "{v_eti}");
        }
        for real_iti in ["उपैतीति", "भिषज्यतमेति", "दानकामा मे प्रजाः स्युरिति", "प्रजापतिर् इति"] {
            assert!(is_genuine_iti(real_iti), "{real_iti}");
        }
        let t2a = split_into_danda_segments("यः का॒मये॑त॒ दान॑कामा मे प्र॒जाः स्यु॒रिति॑ । स पूर्व॑योः॒ फल्गु॑न्योर॒ग्निमाद॑धीत ॥");
        assert_eq!(group_sense_unit_blocks(&t2a).len(), 1);
        let t2b = split_into_danda_segments("अ॒र्य॒म्णो वा ए॒तन्नक्ष॑त्रम् । यत्पूर्वे॒ फल्गु॑नी ।");
        assert_eq!(group_sense_unit_blocks(&t2b).len(), 1);
        let t2_self = split_into_danda_segments("यदा ह्येवैष प्रतिष्ठां विन्दते, अथ सोऽभयं गतो भवति । तदेष श्लोको भवति ।");
        assert_eq!(group_sense_unit_blocks(&t2_self).len(), 2);

        let cores_rain = vec![
            "वर्ष॑ते॒ स्वाहा॑ ।".to_string(),
            "अ॒भि॒वर्ष॑ते॒ स्वाहा॑ ।".to_string(),
            "प॒रि॒वर्ष॑ते॒ स्वाहा॑ ।".to_string(),
        ];
        let segs_rain = vec![
            "वर्षणं धारापातनम् ।".to_string(),
            "अभिवर्षणं उपर्युपरि वर्षणम् ।".to_string(),
            "परिवर्षणं सर्वतो वर्षणम् ।".to_string(),
            "संवर्षणं सङ्गतपटलवर्षणम् ।".to_string(),
        ];
        let plan_rain = align_commentary_segments(&cores_rain, &segs_rain, Some(&["सं॒वर्ष॑ते॒ स्वाहा॑ ।".to_string()]), true);
        assert_eq!(plan_rain.unmatched_from, 3);
        let rain_cores: Vec<usize> = plan_rain.assignments.iter().map(|a| a.core).collect();
        assert_eq!(rain_cores, vec![0, 1, 2]);

        let en_w: Vec<String> = "This being so, the word Brahman is primary. --Here a doubt arises whether it is the individual soul. --The Purvapakshin replies."
            .split_whitespace()
            .map(|s| s.to_string())
            .collect();
        let (_starts, skips, next_en) = align_cores_to_translation_dp(
            &[
                "एवं च सति ब्रह्मशब्दो मुख्यः।".to_string(),
                "तत्र सन्देहः – किमिह प्रत्यगात्मा;".to_string(),
                "किं युक्तम्?".to_string(),
            ],
            &en_w,
            0,
            Some(&["क्षेत्रज्ञ इति।".to_string()]),
        );
        assert_eq!(next_en, 18);
        assert_eq!(skips, vec![2]);
    }
}
