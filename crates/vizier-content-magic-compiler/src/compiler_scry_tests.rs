use crate::{AbilityAst, EffectRecipient, EffectSpec, NumberExpr};
use vizier_rules::{ActionKind, Operation};

use crate::{
    ReminderPolicy, RulesTextRenderer, compile_cardpack_artifact, compile_json_line,
    default_ruleset, draft_evidence, load_cardpack,
};

fn scry_compiles_on_generic_activated_subject() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000981","name":"Generic Scry Device","layout":"normal","mana_cost":"{2}","type_line":"Artifact","oracle_text":"{1}, {T}: Scry 2."}"#;
    let card = compile_json_line(source, &ruleset).expect("scry card");
    let ability = &card.abilities[0];
    assert!(ability.program.operations.iter().any(|operation| matches!(operation,
        Operation::ApplyAction { kind: ActionKind::ReorderRegionTop, inputs, item_bound: 2, .. }
            if inputs.len() == 4 && inputs[1] == inputs[3]
    )));
}

fn scry_compiles_after_draw_on_generic_spell() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000982","name":"Generic Draw And Scry","layout":"normal","mana_cost":"{U}","type_line":"Sorcery","oracle_text":"Draw a card. Scry 2."}"#;
    let card = compile_json_line(source, &ruleset).expect("draw then scry card");
    let operations = &card.abilities[0].program.operations;
    let draw = operations
        .iter()
        .position(|operation| {
            matches!(
                operation,
                Operation::ProposeEvent {
                    kind: vizier_rules::ProposalKind::Draw,
                    ..
                }
            )
        })
        .expect("draw proposal");
    let scry = operations
        .iter()
        .position(|operation| {
            matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::ReorderRegionTop,
                    ..
                }
            )
        })
        .expect("scry action");
    assert!(draw < scry);
}

fn scry_compiles_with_printed_keyword_metadata() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"56956afd-db53-4542-816b-490c8b0bbcf7","name":"Serum Visions","layout":"normal","mana_cost":"{U}","type_line":"Sorcery","oracle_text":"Draw a card. Scry 2.","keywords":["Scry"],"set":"5DN","collector_number":"36"}"#;
    let compiled = compile_json_line(source, &ruleset).expect("Oracle scry spell");
    let evidence = draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
    let bytes = compile_cardpack_artifact(source, &evidence).expect("cardpack");
    let pack = load_cardpack(&bytes).expect("loaded cardpack");
    let rendered = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None)
        .render_card(pack.catalog.cards[0].id)
        .plain_text(&pack.catalog)
        .expect("rendered text");
    assert_eq!(rendered, "Draw a card. Scry 2.");
}

pub(in crate::compiler_ordered_zones) fn check_scry_compilation() {
    super::entry::tests::check_entry_scry();
    scry_compiles_on_generic_activated_subject();
    scry_compiles_after_draw_on_generic_spell();
    scry_then_draw_composes_in_oracle_order();
    scry_compiles_with_printed_keyword_metadata();
}

fn scry_then_draw_composes_in_oracle_order() {
    let ruleset = default_ruleset().expect("ruleset");
    for count in [1, 2, vizier_rules::MAXIMUM_BOUNDED_ITEMS] {
        for (separator, draw_text, draw_count) in
            [("\n", "Draw a card.", 1), (" ", "Draw two cards.", 2)]
        {
            let oracle = format!("Scry {count}.{separator}{draw_text}");
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-00000000a112",
                "name": "Generic Scry Draw Instant",
                "layout": "normal", "mana_cost": "{U}", "type_line": "Instant",
                "keywords": ["Scry"], "oracle_text": oracle
            })
            .to_string();
            let compiled = compile_json_line(&source, &ruleset).expect("scry draw spell");
            let [ability] = compiled.abilities.as_slice() else {
                panic!("the instant has one spell ability");
            };
            let AbilityAst::SpellEffects(spell) = &ability.ast else {
                panic!("the instant compiles as spell effects");
            };
            assert!(matches!(spell.effects.as_slice(), [
                EffectSpec::ReorderRegionTop { count: scry_count, .. },
                EffectSpec::Primitive(crate::EffectPrimitive::Draw {
                    count: NumberExpr::Constant(amount),
                    recipient: EffectRecipient::AbilityController,
                })
            ] if *scry_count == count && *amount == draw_count));
            let operations = &ability.program.operations;
            let scry = operations
                .iter()
                .position(|operation| {
                    matches!(operation,
                        Operation::ApplyAction {
                            kind: ActionKind::ReorderRegionTop,
                            continuation_slot: Some(0), item_bound, ..
                        } if *item_bound == count
                    )
                })
                .expect("bounded suspending scry action");
            let draw = operations
                .iter()
                .position(|operation| {
                    matches!(
                        operation,
                        Operation::ProposeEvent {
                            kind: vizier_rules::ProposalKind::Draw,
                            ..
                        }
                    )
                })
                .expect("draw proposal");
            assert!(scry < draw, "scry must resolve before drawing");
            let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
                .expect("linked ruleset");
            let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
            crate::catalog_ability_shapes(&catalog).expect("typed cantrip shape");
            let rendered = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
                .render_card(catalog.cards[0].id)
                .plain_text(&catalog)
                .expect("rendered cantrip");
            assert_eq!(rendered, format!("Scry {count}.\n{draw_text}"));
        }
    }
}
