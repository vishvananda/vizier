use crate::{ReminderPolicy, RulesTextRenderer, StaticCostModifier};

pub(super) fn morph_cost_increase_compiles_decodes_and_renders() {
    let oracle_text = "All morph costs cost {2} more. (This doesn't affect the cost to cast creature spells face down.)";
    let source = r#"{"oracle_id":"7a4c2d47-3489-4e56-b38b-de2dddd942ad","name":"Exiled Doomsayer","layout":"normal","mana_cost":"{1}{W}","type_line":"Creature — Human Cleric","oracle_text":"All morph costs cost {2} more. (This doesn't affect the cost to cast creature spells face down.)","power":"1","toughness":"2"}"#;
    let ruleset = crate::default_ruleset().expect("ruleset");
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("morph cost increase");
    assert_eq!(compiled.abilities.len(), 1);
    assert_eq!(
        crate::decode_static_cost_modifier(&compiled.abilities[0].program),
        Ok(StaticCostModifier::MorphCostIncrease { generic: 2 })
    );
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
        .expect("linked ruleset");
    let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert_eq!(
        report.plain_text(&catalog).expect("rules text"),
        "All morph costs cost {2} more."
    );
    let printed: crate::CardSource = serde_json::from_str(source).unwrap();
    let sidecar = crate::OracleTextSidecar::new(
        "2026-08-22",
        [(
            catalog.cards[0].oracle_id.clone(),
            printed.oracle_text.unwrap(),
        )],
    )
    .unwrap();
    let reminder_report = RulesTextRenderer::new(&catalog, ReminderPolicy::Source)
        .with_source(&sidecar)
        .render_card(catalog.cards[0].id);
    assert!(reminder_report.is_complete());
    assert_eq!(reminder_report.plain_text(&catalog).unwrap(), oracle_text);
}
