use crate::{AbilityAst, EffectRecipient, EffectSpec, NumberExpr, TargetSpecPredicate};

fn source(name: &str, oracle_text: &str) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000401",
        "name": name,
        "layout": "normal",
        "mana_cost": "{1}{U}",
        "type_line": "Instant",
        "oracle_text": oracle_text,
    })
    .to_string()
}

fn assert_delayed_draw_render(source: &str, expected: &str) {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let card = crate::compile_oracle_fixture(source, &ruleset).expect("card compiles");
    let linked =
        crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).expect("linked ruleset");
    let catalog = crate::build_catalog(vec![card], &linked).expect("catalog");
    let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(report.plain_text(&catalog).expect("rules text"), expected);
}

pub(crate) fn assert_ray_of_erasure_compiles_mill_and_delayed_draw() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let card = crate::compile_oracle_fixture(
        &source(
            "Ray of Erasure",
            "Target player mills a card.\nDraw a card at the beginning of the next turn's upkeep.",
        ),
        &ruleset,
    )
    .expect("Ray of Erasure");
    assert!(matches!(
        &card.abilities[0].ast,
        AbilityAst::SpellEffects(spell)
            if spell.targets[0].predicate == TargetSpecPredicate::Player
                && matches!(
                    spell.effects.as_slice(),
                    [
                        EffectSpec::Primitive(crate::EffectPrimitive::Mill {
                            count: crate::NumberExpr::Constant(1),
                            recipient: EffectRecipient::Target,
                        }),
                        EffectSpec::ScheduleEffect { effect: crate::ScheduledPayload::Resolve(effect), .. },
                    ] if matches!(effect.as_ref(), EffectSpec::Primitive(crate::EffectPrimitive::Draw {
                        count: NumberExpr::Constant(1),
                        recipient: EffectRecipient::AbilityController,
                    }))
                )
    ));
    assert_delayed_draw_render(
        &source(
            "Ray of Erasure",
            "Target player mills a card.\nDraw a card at the beginning of the next turn's upkeep.",
        ),
        "Target player mills a card.\nDraw a card at the beginning of the next turn's upkeep.",
    );
}

pub(crate) fn assert_infuse_compiles_typed_target_untap_and_delayed_draw() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let card = crate::compile_oracle_fixture(
        &source(
            "Infuse",
            "Untap target artifact, creature, or land.\nDraw a card at the beginning of the next turn's upkeep.",
        ),
        &ruleset,
    )
    .expect("Infuse");
    assert!(matches!(
        &card.abilities[0].ast,
        AbilityAst::SpellEffects(spell)
            if matches!(
                spell.targets.as_slice(),
                [target] if target.predicate
                    == TargetSpecPredicate::PermanentTypes(vec![
                        crate::PermanentType::Artifact,
                        crate::PermanentType::Creature,
                        crate::PermanentType::Land,
                    ])
            )
                && matches!(
                    spell.effects.as_slice(),
                    [
                        EffectSpec::SetTapped {
                            tapped: false,
                            recipient: EffectRecipient::Target,
                        },
                        EffectSpec::ScheduleEffect { effect: crate::ScheduledPayload::Resolve(effect), .. },
                    ] if matches!(effect.as_ref(), EffectSpec::Primitive(crate::EffectPrimitive::Draw {
                        count: NumberExpr::Constant(1),
                        recipient: EffectRecipient::AbilityController,
                    }))
                )
    ));
    assert_delayed_draw_render(
        &source(
            "Infuse",
            "Untap target artifact, creature, or land.\nDraw a card at the beginning of the next turn's upkeep.",
        ),
        "Untap target artifact, creature, or land.\nDraw a card at the beginning of the next turn's upkeep.",
    );
}
