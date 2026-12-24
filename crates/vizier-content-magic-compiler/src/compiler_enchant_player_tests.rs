use super::default_ruleset;
use crate::{
    CoverageStatus, ReminderPolicy, RulesTextRenderer, StaticControllerScope, TargetSpecPredicate,
    build_catalog, ruleset_for_cards,
};
use vizier_rules::Operation;

const PLAYER_AURA: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000009401","name":"Generic Player Curse","layout":"normal","mana_cost":"{B}","type_line":"Enchantment — Aura","oracle_text":"Enchant player\nCreatures enchanted player controls get -1/-1.","keywords":["Enchant"]}"#;

pub(super) fn assert_enchant_player_compiles_to_player_target_and_attached_controller_selector() {
    let ruleset = default_ruleset().expect("ruleset");
    let card = crate::compile_oracle_fixture(PLAYER_AURA, &ruleset).expect("player Aura");
    assert_eq!(card.coverage.status, CoverageStatus::Parsed);
    assert_eq!(card.abilities.len(), 2);
    assert!(matches!(
        card.abilities[0].spec.targets.as_slice(),
        [target] if target.predicate == TargetSpecPredicate::Player
    ));
    assert_eq!(
        card.abilities[1]
            .static_selector
            .as_ref()
            .unwrap()
            .controller,
        StaticControllerScope::EnchantedPlayer
    );
    assert!(card.abilities.iter().all(|ability| {
        ability
            .program
            .operations
            .iter()
            .all(|operation| !matches!(operation, Operation::NativeCall { .. }))
    }));
}

pub(super) fn assert_enchant_player_round_trips_through_rules_text() {
    let ruleset = default_ruleset().expect("ruleset");
    let card = crate::compile_oracle_fixture(PLAYER_AURA, &ruleset).expect("player Aura");
    let card_ruleset = ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).expect("ruleset");
    let catalog = build_catalog(vec![card], &card_ruleset).expect("catalog");
    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(
        report.plain_text(&catalog).expect("rules text"),
        "Enchant player\nCreatures enchanted player controls get -1/-1."
    );
}
