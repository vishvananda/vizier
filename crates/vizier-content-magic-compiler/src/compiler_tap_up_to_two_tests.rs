use crate::{
    AbilityAst, AbilityTrait, CoverageStatus, EffectRecipient, EffectSpec, PermanentType,
    ReminderPolicy, RulesTextRenderer, TargetSpecPredicate, audit_oracle_fixtures, build_catalog,
    compile_json_line, default_ruleset, ruleset_for_cards,
};
use vizier_rules::{ActionKind, Operation, SelectorKind};

fn source(text: &str) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000009271",
        "name": "Generic Bounded Tap",
        "layout": "normal",
        "mana_cost": "{1}{W}",
        "type_line": "Instant",
        "oracle_text": text,
    })
    .to_string()
}

fn bounded_tap_uses_distinct_optional_targets_and_one_action() {
    let ruleset = default_ruleset().expect("ruleset");
    let card = compile_json_line(&source("Tap up to two target creatures."), &ruleset)
        .expect("bounded creature tap");
    assert!(
        matches!(&card.abilities[0].ast, AbilityAst::SpellEffects(spell)
        if matches!(spell.targets.as_slice(), [target]
            if target.minimum == 0 && target.maximum == 2 && target.distinct
                && target.predicate == TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature]))
        && spell.effects == [EffectSpec::SetTapped { tapped: true, recipient: EffectRecipient::AnnouncedTargets }])
    );
    assert!(matches!(
        card.abilities[0].program.operations.as_slice(),
        [
            Operation::Select {
                selector: SelectorKind::LegalTargets,
                maximum: 2,
                ..
            },
            Operation::Select {
                selector: SelectorKind::ObjectsFromTargets,
                maximum: 2,
                ..
            },
            Operation::ConstBool { value: true, .. },
            Operation::ApplyAction {
                kind: ActionKind::SetObjectTapped,
                continuation_slot: None,
                item_bound: 2,
                ..
            },
            Operation::Return,
        ]
    ));
}

fn bounded_tap_renders_alone_with_draw_and_with_cycling_without_chosen_x() {
    let ruleset = default_ruleset().expect("ruleset");
    for text in [
        "Tap up to two target creatures.",
        "Tap up to two target creatures.\nDraw a card.",
        "Tap up to two target creatures.\nCycling {W}",
    ] {
        let card = compile_json_line(&source(text), &ruleset).expect("shared bounded tap clause");
        let card_ruleset =
            ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).expect("ruleset");
        let catalog = build_catalog(vec![card], &card_ruleset).expect("catalog");
        let id = catalog
            .id_for_oracle("00000000-0000-4000-8000-000000009271")
            .expect("card");
        let report = RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(id);
        assert!(report.is_complete(), "{text}: {:?}", report.errors);
        assert_eq!(report.plain_text(&catalog).expect("text"), text);
        assert!(
            catalog
                .abilities
                .iter()
                .all(|ability| !ability.traits.contains(&AbilityTrait::TargetsEqualChosenX))
        );
    }
}

fn bounded_tap_rejects_nonbattlefield_and_mixed_player_domains() {
    let ruleset = default_ruleset().expect("ruleset");
    for text in [
        "Tap up to two target creature cards.",
        "Tap up to two target creatures or players.",
    ] {
        assert_eq!(
            audit_oracle_fixtures(&source(text), &ruleset).cards[0].status,
            CoverageStatus::Unsupported,
            "{text}"
        );
    }
}

fn chosen_x_tap_keeps_its_variable_target_contract() {
    let ruleset = default_ruleset().expect("ruleset");
    let card = compile_json_line(&source("Tap X target creatures."), &ruleset).expect("X tap");
    let card_ruleset = ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).expect("ruleset");
    let catalog = build_catalog(vec![card], &card_ruleset).expect("catalog");
    assert!(
        catalog
            .abilities
            .iter()
            .any(|ability| ability.traits.contains(&AbilityTrait::TargetsEqualChosenX))
    );
}

fn following_draw_is_in_the_same_spell_after_the_tap() {
    let ruleset = default_ruleset().expect("ruleset");
    for separator in [" ", "\n"] {
        let card = compile_json_line(
            &source(&format!(
                "Tap up to two target creatures.{separator}Draw a card."
            )),
            &ruleset,
        )
        .expect("tap then draw");
        assert_eq!(card.abilities.len(), 1);
        assert!(
            matches!(&card.abilities[0].ast, AbilityAst::SpellEffects(spell)
            if matches!(spell.effects.as_slice(), [EffectSpec::SetTapped { .. },
                EffectSpec::Primitive(crate::EffectPrimitive::Draw { count: crate::NumberExpr::Constant(1), recipient: EffectRecipient::AbilityController })]))
        );
        assert!(matches!(
            card.abilities[0].program.operations.as_slice(),
            [
                Operation::Select { maximum: 2, .. },
                Operation::Select {
                    selector: SelectorKind::ObjectsFromTargets,
                    maximum: 2,
                    ..
                },
                Operation::ConstBool { value: true, .. },
                Operation::ApplyAction {
                    kind: ActionKind::SetObjectTapped,
                    item_bound: 2,
                    ..
                },
                Operation::ConstInt { value: 1, .. },
                Operation::ProposeEvent {
                    kind: vizier_rules::ProposalKind::Draw,
                    ..
                },
                Operation::Return,
            ]
        ));
    }
}

// The gate retains a fixed test inventory. The accepted compiler family test
// executes these focused assertions, which remain beside their typed owner.
pub(crate) fn assert_bounded_tap_contract() {
    bounded_tap_uses_distinct_optional_targets_and_one_action();
    bounded_tap_renders_alone_with_draw_and_with_cycling_without_chosen_x();
    bounded_tap_rejects_nonbattlefield_and_mixed_player_domains();
    chosen_x_tap_keeps_its_variable_target_contract();
    following_draw_is_in_the_same_spell_after_the_tap();
}
