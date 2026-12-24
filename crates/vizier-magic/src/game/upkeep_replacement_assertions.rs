use super::{
    COLORLESS_LAND_MANA, CUMULATIVE_MANA_AND_LIFE, FOREST, MagicCommand, MagicOutcome, MatchId,
    PlayerId, pending_source_upkeep_payment, setup_battlefield, upkeep_cards,
};

pub(super) fn assert_cumulative_upkeep_mana_and_life_scale() {
    let cards = upkeep_cards();
    let (mut engine, _, mut driver, _, second) = setup_battlefield(
        MatchId(*b"cum-mana-life-01"),
        &cards,
        &[],
        &[CUMULATIVE_MANA_AND_LIFE, FOREST, FOREST],
    );
    let source = second[0];
    let first = pending_source_upkeep_payment(&mut engine, &mut driver, "first cumulative payment");
    assert!(first.sources.iter().any(|offer| offer.source == second[1]));
    let outcome = engine.submit(
        driver.meta(&engine, PlayerId(2)),
        MagicCommand::ChoosePayment {
            decision_id: first.id,
            decision_revision: first.expected_revision,
            choice: crate::ManaPaymentChoice::auto_pay(),
        },
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert_eq!(engine.player(PlayerId(2)).expect("player").life.get(), 19);
    assert_eq!(
        engine.state.objects().get(source).unwrap().counters[&crate::AGE_COUNTER].get(),
        1
    );

    driver.finish_turn(&mut engine);
    let second_payment =
        pending_source_upkeep_payment(&mut engine, &mut driver, "second cumulative payment");
    assert_eq!(
        second_payment
            .sources
            .iter()
            .filter(|offer| second[1..].contains(&offer.source))
            .count(),
        2
    );
    let outcome = engine.submit(
        driver.meta(&engine, PlayerId(2)),
        MagicCommand::ChoosePayment {
            decision_id: second_payment.id,
            decision_revision: second_payment.expected_revision,
            choice: crate::ManaPaymentChoice::auto_pay(),
        },
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert_eq!(engine.player(PlayerId(2)).expect("player").life.get(), 17);
    assert_eq!(
        engine.state.objects().get(source).unwrap().counters[&crate::AGE_COUNTER].get(),
        2
    );
    assert!(engine.state.objects().get(source).is_some());
}

pub(super) fn assert_competing_land_mana_replacements() {
    let cards = upkeep_cards();
    let (engine, _, _, _, second) = setup_battlefield(
        MatchId(*b"land-mana-pick01"),
        &cards,
        &[],
        &[CUMULATIVE_MANA_AND_LIFE, COLORLESS_LAND_MANA, FOREST],
    );
    let forest = second[2];
    let activations = engine
        .structurally_available_mana_abilities(PlayerId(2))
        .into_iter()
        .filter(|activation| activation.source == forest)
        .collect::<Vec<_>>();
    for activation in &activations {
        let selected = activation.mana_kind.expect("replacement kind choice");
        assert!(
            engine
                .mana_units(*activation)
                .expect("replacement mana units")
                .iter()
                .all(|unit| selected.kind() == Some(unit.kind))
        );
    }
    let choices = activations
        .iter()
        .map(|activation| activation.mana_kind.expect("replacement kind choice"))
        .collect::<Vec<_>>();
    assert_eq!(choices.len(), 2);
    assert!(choices.contains(&crate::state::ManaKind::Black.into()));
    assert!(choices.contains(&crate::state::ManaKind::Colorless.into()));
}
