use crate::{AbilityAst, CharacteristicCount, EffectPrimitive, EffectSpec};
use vizier_content_text::effect::CountBasis;

pub(crate) fn quag_sickness_oracle_line_compiles_to_supported_typed_content() {
    let source = r#"{"oracle_id":"c7f2c629-0d3a-4556-951e-6bc5d74fd7bc","name":"Quag Sickness","layout":"normal","mana_cost":"{2}{B}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature gets -1/-1 for each Swamp you control.","power":null,"toughness":null,"keywords":["Enchant"]}"#;
    let ruleset = crate::default_ruleset().expect("default ruleset");
    let compiled = crate::compile_json_line(source, &ruleset).expect("Quag Sickness compiles");
    let ability = &compiled.abilities[1];
    assert_eq!(ability.syntax_form, "static.attached_swamp_count");
    assert_eq!(ability.mechanic_id, "continuous.attached_swamp_count");
    let AbilityAst::StaticEffects { effects, .. } = &ability.ast else {
        panic!("scaled Aura modifier is static");
    };
    assert!(matches!(
        effects.as_slice(),
        [EffectSpec::Primitive(EffectPrimitive::ScaleCharacteristics {
            changes,
            count: CountBasis::Measure(CharacteristicCount::SourceControllerSwamps),
            selector,
        })] if changes.values == [-1, -1]
            && *selector == crate::compiler_static::attached_creature_selector(Vec::new())
    ));
    assert!(matches!(
        compiled.coverage.status,
        crate::CoverageStatus::Parsed | crate::CoverageStatus::Native
    ));
}

pub(crate) fn supported_aura_compositions_round_trip_without_source_identity() {
    let ruleset = crate::default_ruleset().expect("base ruleset");
    for text in [
        "Enchant basic land you control\nWhen this Aura enters, exile target creature or planeswalker an opponent controls until this Aura leaves the battlefield.",
        "Enchant creature without flying\nWhen this Aura enters, tap enchanted creature.\nEnchanted creature doesn't untap during its controller's untap step.",
        "Enchant creature\nEnchanted creature gets -1/-1 for each Swamp you control.",
        "Enchant creature\nEnchanted creature gets +2/+1.\nEnchanted creature has intimidate as long as its controller controls no other creatures.",
    ] {
        let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000fa51", "name":"Generic Aura Composition", "layout":"normal", "type_line":"Enchantment — Aura", "oracle_text":text, "keywords":["Enchant"]});
        let card = crate::compile_json_line(&source.to_string(), &ruleset).expect("compile Aura");
        let evidence = crate::draft_evidence(std::slice::from_ref(&card)).expect("evidence");
        let bytes =
            crate::compile_cardpack_artifact(&source.to_string(), &evidence).expect("artifact");
        let loaded = crate::load_cardpack(&bytes).expect("decode artifact");
        assert_eq!(crate::encode_cardpack(&loaded).expect("re-encode"), bytes);
        let report = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id);
        let rendered = report
            .plain_text(&loaded.catalog)
            .expect("complete rules text");
        assert_eq!(rendered, text, "canonical Aura clauses");
    }
}
