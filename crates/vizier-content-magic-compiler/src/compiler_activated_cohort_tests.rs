use crate::{
    AdditionalCostSpec, ReminderPolicy, RulesTextRenderer, TargetSpecControllerRelation,
    TargetSpecPredicate, compile_cardpack_artifact, compile_json_line, default_ruleset,
    draft_evidence, encode_cardpack, load_cardpack,
};

pub(crate) fn cohort_compiles_renders_and_roundtrips_typed_effects() {
    let base = default_ruleset().expect("ruleset");
    for effect in [
        "Discard a card. If you do, draw a card.",
        "You gain 2 life.",
        "Tap target creature.",
        "Target opponent loses 2 life.",
        "You draw a card and you lose 1 life.",
        "You draw two cards and you lose 3 life.",
    ] {
        for labelled in [false, true] {
            let oracle = format!(
                "{}{{T}}, Tap an untapped Ally you control: {effect}",
                if labelled { "Cohort — " } else { "" }
            );
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-00000000c047",
                "name": "Generic Cooperation Subject", "layout": "normal",
                "type_line": "Creature — Ally", "power": "2", "toughness": "3",
                "oracle_text": oracle, "keywords": if labelled { vec!["Cohort"] } else { vec![] },
            })
            .to_string();
            let compiled = compile_json_line(&source, &base).expect("Oracle compilation");
            assert_eq!(
                compiled.abilities.len(),
                1,
                "ability word adds no keyword ability"
            );
            let spec = &compiled.abilities[0].spec;
            assert!(
                spec.activation
                    .as_ref()
                    .expect("cohort activation")
                    .taps_source
            );
            assert!(matches!(
                spec.additional_costs.as_slice(),
                [AdditionalCostSpec::Exhaust(TargetSpecPredicate::PermanentCharacteristics {
                    required_subtypes,
                    controller: TargetSpecControllerRelation::SourceController,
                    ..
                })] if required_subtypes.as_slice() == ["Ally"]
            ));
            assert!(
                !compiled.abilities[0]
                    .program
                    .operations
                    .iter()
                    .any(|op| matches!(op, vizier_rules::Operation::NativeCall { .. }))
            );
            let evidence = draft_evidence(&[compiled]).expect("evidence");
            let bytes = compile_cardpack_artifact(&source, &evidence).expect("artifact");
            let loaded = load_cardpack(&bytes).expect("decode");
            assert_eq!(encode_cardpack(&loaded).expect("encode"), bytes);
            let restored = loaded.catalog;
            let report = RulesTextRenderer::new(&restored, ReminderPolicy::None)
                .render_card(restored.cards[0].id);
            assert!(report.is_complete(), "{:?}", report.errors);
            assert_eq!(report.plain_text(&restored).expect("text"), oracle);
        }
    }
}
