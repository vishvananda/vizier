use super::project;
use crate::{CatalogRulesTextPolicy, CompiledCard, compile_catalog, default_ruleset};
use vizier_core::Hash256;
fn card(kind: &str, text: &str) -> CompiledCard {
    crate::compiler::compile_oracle_fixture(
        &serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-0000000000e1",
            "name":"Evidence Probe", "layout":"normal", "type_line":kind,
            "oracle_text":text,
        })
        .to_string(),
        &default_ruleset().unwrap(),
    )
    .unwrap()
}
fn catalog(card: CompiledCard) -> crate::CompiledCatalog {
    compile_catalog(
        &default_ruleset().unwrap(),
        vec![card],
        Some(Hash256([9; 32])),
        CatalogRulesTextPolicy::RequireComplete,
    )
    .unwrap()
}
#[test]
fn syntax_projection_refuses_conflicting_catalog_hashes() {
    let result = catalog(card("Creature", "Flying\nDevoid"));
    let mut frames = result.frame_syntax.clone();
    frames.catalog_hash = Hash256::ZERO;
    assert!(project(&result.catalog, &frames, &result.ability_syntax).is_err());
    let mut abilities = result.ability_syntax.clone();
    abilities.catalog_hash = Hash256::ZERO;
    assert!(project(&result.catalog, &result.frame_syntax, &abilities).is_err());
}
