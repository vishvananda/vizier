use crate::{AbilityAst, EffectSpec, GrantedKeyword, PermanentType, TargetSpecPredicate};

fn source(text: &str) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000ae01",
        "name": "Generic Union Aura", "layout": "normal",
        "type_line": "Enchantment — Aura", "oracle_text": text,
        "keywords": ["Enchant"]
    })
    .to_string()
}

pub(crate) fn union_enchant_is_a_typed_disjunction_and_rejects_near_misses() {
    let base = crate::default_ruleset().unwrap();
    let compiled =
        crate::compile_json_line(&source("Enchant artifact or creature"), &base).unwrap();
    assert_eq!(
        compiled.abilities[0].spec.targets[0].predicate,
        TargetSpecPredicate::PermanentTypes(vec![PermanentType::Artifact, PermanentType::Creature])
    );
    for text in [
        "Enchant artifact or creature card",
        "Enchant artifact or creature you control",
    ] {
        assert!(
            crate::compile_json_line(&source(text), &base).is_err(),
            "{text}"
        );
    }
}

pub(crate) fn attached_permanent_phasing_roundtrips_and_renders_from_typed_ir() {
    let text = "Enchant artifact or creature\nEnchanted permanent has phasing.";
    let source = source(text);
    let base = crate::default_ruleset().unwrap();
    let compiled = crate::compile_json_line(&source, &base).unwrap();
    assert!(matches!(&compiled.abilities[1].ast,
        AbilityAst::StaticEffects { effects, .. } if matches!(effects.as_slice(),
            [EffectSpec::StaticPowerToughness { keyword: Some(GrantedKeyword::Phasing), selector, .. }]
            if selector.attached_to_source() && selector.permanent_types == PermanentType::ALL)));
    assert_eq!(GrantedKeyword::Phasing.runtime_tag(), 28);
    assert_eq!(
        GrantedKeyword::from_runtime_tag(28),
        Some(GrantedKeyword::Phasing)
    );
    let evidence = crate::draft_evidence(&[compiled]).unwrap();
    let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
    let loaded = crate::load_cardpack(&bytes).unwrap();
    assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
    let report = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
        .render_card(loaded.catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(report.plain_text(&loaded.catalog).unwrap(), text);
}
