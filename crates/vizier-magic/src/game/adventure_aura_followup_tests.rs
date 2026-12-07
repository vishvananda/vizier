use super::*;

#[test]
fn evaluation_distinguishes_tapped_from_unable_to_untap() {
    for (restriction, counters, restricted) in [
        ("Meekstone", 1, false),
        ("Meekstone", 2, true),
        ("Stasis", 0, true),
    ] {
        let (engine, _) = setup_with(
            &[(1, "Benalish Hero", true), (1, restriction, false)],
            &[],
            |cards| cards[0].plus_one_counters = counters,
        );
        let world = crate::HypotheticalPosition::from_engine(engine);
        let observation = world.observe_for_evaluation(PlayerId(1));
        let creature = observation
            .permanents
            .iter()
            .find_map(|permanent| match &permanent.kind {
                crate::EvaluationPermanentKind::Creature(creature) => Some((permanent, creature)),
                _ => None,
            })
            .unwrap();
        assert!(creature.0.tapped);
        assert_eq!(!creature.1.untaps_normally, restricted);
    }
}

fn assert_pass(engine: &MagicEngine, decks: &BTreeMap<PlayerId, Vec<crate::DefinitionId>>) {
    let report = super::bot::search(engine, decks);
    assert!(
        report.completed_depth > 0,
        "action {:?}, depth {}",
        report.action,
        report.completed_depth
    );
    assert!(
        matches!(
            report.action.as_ref().unwrap().steps[0].kind,
            SimulationActionKind::Pass
        ),
        "action {:?}, depth {}",
        report.action,
        report.completed_depth
    );
}

#[test]
fn bot_holds_blessing_when_only_an_opponents_creature_can_be_enchanted() {
    let (engine, decks) = setup(
        &[
            (1, "Plains", false),
            (1, "Plains", false),
            (2, "Grizzly Bears", false),
        ],
        &[(1, "Blessing")],
    );
    assert_pass(&engine, &decks);
}

#[test]
fn bot_holds_armor_for_a_creature_that_can_untap() {
    let (engine, decks) = setup_with(
        &[
            (1, "Plains", false),
            (1, "Benalish Hero", true),
            (1, "Meekstone", false),
        ],
        &[(1, "Holy Armor")],
        |cards| cards[1].plus_one_counters = 3,
    );
    assert_pass(&engine, &decks);
}

#[test]
fn bot_does_not_pump_armor_on_a_tapped_creature_locked_by_meekstone() {
    let (engine, decks) = setup_with(
        &[
            (1, "Plains", false),
            (1, "Plains", false),
            (1, "Benalish Hero", true),
            (1, "Meekstone", false),
            (1, "Holy Armor", false),
            (2, "Grizzly Bears", false),
            (2, "Ironroot Treefolk", false),
        ],
        &[],
        |cards| {
            cards[2].plus_one_counters = 3;
            cards[4].attached_to = Some(2);
        },
    );
    assert_pass(&engine, &decks);
}

#[test]
fn bot_pumps_a_ready_attacker_before_combat_with_holy_strength() {
    let (engine, decks) = setup(
        &[(1, "Plains", false), (1, "Benalish Hero", false)],
        &[(1, "Holy Strength")],
    );
    let report = super::bot::search(&engine, &decks);
    assert!(
        report.completed_depth > 0,
        "action {:?}, depth {}",
        report.action,
        report.completed_depth
    );
    assert!(
        matches!(
            report.action.as_ref().unwrap().steps[0].kind,
            SimulationActionKind::Cast(_)
        ),
        "action {:?}, depth {}",
        report.action,
        report.completed_depth
    );
}

#[test]
fn hydra_activation_offers_describe_the_effect_and_cost() {
    let (mut engine, _) = setup_with(
        &[
            (1, "Mountain", false),
            (1, "Mountain", false),
            (1, "Mountain", false),
            (1, "Rock Hydra", false),
        ],
        &[],
        |cards| cards[3].plus_one_counters = 1,
    );
    let mut projection = ViewerProjection::new(PlayerId(1), 1);
    let view = engine.project_with(&mut projection);
    let offers = view
        .actions
        .iter()
        .filter(|offer| offer.kind == VisibleActionKind::ActivateAbility)
        .collect::<Vec<_>>();
    assert_eq!(offers.len(), 1, "Only prevention is legal outside upkeep");
    assert!(offers[0].label.contains("{R}"), "{}", offers[0].label);
    assert!(offers[0].label.contains("Prevent"), "{}", offers[0].label);
    until(&mut engine, |engine| {
        engine.active_flow().turn.ordinal == 3
            && engine.active_flow().turn.step == Some(StepKind::Upkeep)
            && engine.semantic_actor() == PlayerId(1)
    });
    let view = engine.project_with(&mut projection);
    let labels = view
        .actions
        .iter()
        .filter(|offer| offer.kind == VisibleActionKind::ActivateAbility)
        .map(|offer| offer.label.as_str())
        .collect::<Vec<_>>();
    assert_eq!(labels.len(), 2);
    assert!(
        labels.iter().any(|label| label.starts_with("{R}: Prevent")),
        "{labels:?}"
    );
    assert!(
        labels
            .iter()
            .any(|label| label.starts_with("{R}{R}{R}:") && label.contains("counter")),
        "{labels:?}"
    );
}
