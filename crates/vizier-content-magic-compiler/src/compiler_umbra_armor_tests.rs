use crate::{compile_json_line, default_ruleset};

pub(crate) fn metadata_does_not_admit_an_unsupported_umbra_clause() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000a891",
        "name": "Generic Unsupported Armor", "layout": "normal",
        "type_line": "Enchantment — Aura", "keywords": ["Umbra armor"],
        "oracle_text": "Enchant creature\nUmbra armor for your other creatures",
    });
    assert!(compile_json_line(&source.to_string(), &ruleset).is_err());
}
