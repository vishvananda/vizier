use super::super::default_ruleset;
use crate::PermanentType;

const OATH_OF_LIM_DUL: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000000907","name":"Any Oath of Lim-Dul","layout":"normal","mana_cost":"{3}{B}","type_line":"Enchantment","oracle_text":"Whenever you lose life, for each 1 life you lost, sacrifice a permanent other than this enchantment unless you discard a card.\n{B}{B}: Draw a card."}"#;

pub(super) fn life_loss_sacrifice_unless_discard_compiles_its_trigger_contract() {
    let ruleset = default_ruleset().expect("ruleset");
    let oath =
        crate::compile_oracle_fixture(OATH_OF_LIM_DUL, &ruleset).expect("life-loss trigger card");
    let trigger = oath
        .abilities
        .iter()
        .find_map(|ability| ability.spec.trigger.as_ref())
        .expect("life-loss trigger");
    assert_eq!(trigger.event, crate::TriggerEventKind::LifeChange);
    assert!(trigger.additional_events.is_empty());
    assert!(trigger.intervening_condition.is_none());
    let payment = trigger
        .resolution_payment
        .as_ref()
        .expect("discard payment");
    assert!(matches!(
        payment.cost,
        crate::ResolutionPaymentCostSpec::DiscardCards { count: 1 }
    ));
    assert_eq!(payment.payer, crate::TriggerPlayer::AbilityController);
    assert_eq!(payment.effect_on, crate::ResolutionPaymentOutcome::Declined);
    assert_eq!(
        payment.repetition,
        crate::ResolutionPaymentRepetition::ForEachLifeLost
    );
    let sacrifice = trigger
        .resolution_sacrifice
        .as_ref()
        .expect("sacrifice alternative");
    assert!(matches!(
        &sacrifice.predicate,
        crate::TargetSpecPredicate::PermanentTypes(types) if types == &PermanentType::ALL
    ));
    assert!(sacrifice.exclude_source, "other than this enchantment");
    assert_eq!(sacrifice.minimum, 1);
    assert_eq!(
        sacrifice.chooser,
        crate::ResolutionSacrificeChooser::Controller
    );
}

pub(super) fn life_loss_sacrifice_unless_discard_keeps_its_own_activated_ability() {
    let ruleset = default_ruleset().expect("ruleset");
    let oath =
        crate::compile_oracle_fixture(OATH_OF_LIM_DUL, &ruleset).expect("life-loss trigger card");
    let activated = oath
        .abilities
        .iter()
        .filter(|ability| ability.spec.activation.is_some())
        .count();
    assert_eq!(activated, 1, "{:?}", oath.coverage);
    assert_eq!(oath.abilities.len(), 2);
}

pub(super) fn life_loss_sacrifice_unless_discard_renders_from_typed_parts() {
    let base = default_ruleset().expect("ruleset");
    let compiled =
        crate::compile_oracle_fixture(OATH_OF_LIM_DUL, &base).expect("life-loss trigger card");
    let ruleset =
        crate::ruleset_for_cards(&base, std::slice::from_ref(&compiled)).expect("linked ruleset");
    let catalog = crate::build_catalog(vec![compiled], &ruleset).expect("catalog");
    let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(
        report.plain_text(&catalog).expect("canonical rules text"),
        "Whenever you lose life, for each 1 life you lost, sacrifice a permanent other than this enchantment unless you discard a card.\n{B}{B}: Draw a card."
    );
}
