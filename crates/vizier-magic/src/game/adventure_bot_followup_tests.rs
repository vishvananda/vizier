use super::*;

pub(super) fn search(
    engine: &MagicEngine,
    decks: &BTreeMap<PlayerId, Vec<crate::DefinitionId>>,
) -> crate::bot_search::BeliefSearchReport<crate::SimulationDecision> {
    let checkpoint = checkpoint_for(engine, engine.semantic_actor());
    crate::semantic_belief_search(
        &engine.pack,
        &checkpoint.search_request(decks, &[], 1, [7; 32]),
        crate::bot_search::SearchLimits {
            max_depth: 4,
            max_nodes: 4000,
            max_rules_work: 160_000,
            work_per_transition: 1000,
            actions_per_node: 256,
            table_entries: 8192,
            deadline: None,
        },
    )
    .unwrap()
}

#[test]
fn bot_does_not_tap_ley_druid_to_untap_an_already_untapped_land() {
    let (mut engine, decks) = setup(
        &[
            (2, "Forest", false),
            (2, "Forest", false),
            (2, "Forest", false),
            (2, "Forest", false),
            (2, "Forest", false),
            (2, "Ley Druid", false),
            (2, "Wall of Wood", false),
            (2, "Ironroot Treefolk", false),
            (1, "Grizzly Bears", false),
        ],
        &[(2, "Forest"), (2, "Forest")],
    );
    // The human has passed during upkeep; the Druid has no untap work to do.
    until(&mut engine, |engine| {
        engine.active_flow().turn.ordinal == 3
            && engine.active_flow().turn.step == Some(StepKind::Upkeep)
            && engine.semantic_actor() == PlayerId(2)
    });
    let report = search(&engine, &decks);
    assert!(report.completed_depth > 0);
    assert!(matches!(
        report.action.unwrap().steps[0].kind,
        SimulationActionKind::Pass
    ));
}

/// With nothing to do but pass -- untapped basic lands and no card to spend
/// them on -- the only decision is the answer, and finding it costs no
/// search. A browser opponent spent up to 1,259 nodes on each such pass.
#[test]
fn bot_takes_its_only_decision_without_searching() {
    let (mut engine, decks) = setup(
        &[
            (2, "Forest", false),
            (2, "Forest", false),
            (1, "Grizzly Bears", false),
        ],
        &[],
    );
    until(&mut engine, |engine| {
        engine.active_flow().turn.ordinal == 3
            && engine.active_flow().turn.step == Some(StepKind::Upkeep)
            && engine.semantic_actor() == PlayerId(2)
    });
    let report = search(&engine, &decks);
    assert!(matches!(
        report.action.unwrap().steps[..],
        [crate::SimulationAction {
            kind: SimulationActionKind::Pass,
            ..
        }]
    ));
    assert_eq!(report.stats.nodes, 0);
    assert_eq!(report.completed_depth, 0);
}

#[test]
fn bot_keeps_useful_ley_druid_mana_for_treefolk() {
    let (mut engine, decks) = setup(
        &[
            (1, "Forest", false),
            (1, "Forest", false),
            (1, "Forest", false),
            (1, "Forest", false),
            (1, "Forest", true),
            (1, "Ley Druid", false),
        ],
        &[(1, "Ironroot Treefolk")],
    );
    let report = search(&engine, &decks);
    assert!(report.completed_depth > 0);
    let decision = report.action.unwrap();
    assert!(matches!(
        decision.steps[0].kind,
        SimulationActionKind::ActivateAbility { .. }
    ));
    for step in decision.steps {
        let (_, command) = engine
            .semantic_dispatch(&step, ActorId(1), ClientCommandId(9000))
            .unwrap();
        let outcome = act(&mut engine, 1, command);
        assert!(matches!(
            outcome,
            MagicOutcome::Committed(_)
                | MagicOutcome::Suspended(_)
                | MagicOutcome::SuspendedPayment(_)
        ));
    }
    until(&mut engine, |engine| engine.stack_objects().is_empty());
    let treefolk = object(&engine, 1, ZoneKind::Hand, "Ironroot Treefolk");
    let mut projection = ViewerProjection::new(PlayerId(1), 1);
    let view = engine.project_with(&mut projection);
    assert!(
        view.actions
            .iter()
            .any(|offer| offer.kind == VisibleActionKind::CastSpell
                && offer.source.and_then(|handle| projection.resolve(handle)) == Some(treefolk)),
        "Treefolk is offered after the useful untap"
    );
}

#[test]
fn bot_holds_growth_on_an_idle_wall() {
    let (mut engine, decks) = setup(
        &[(2, "Forest", false), (2, "Wall of Wood", false)],
        &[(2, "Giant Growth")],
    );
    tick(&mut engine); // Human's empty main phase response window.
    assert_eq!(engine.semantic_actor(), PlayerId(2));
    let report = search(&engine, &decks);
    assert!(report.completed_depth > 0);
    assert!(matches!(
        report.action.unwrap().steps[0].kind,
        SimulationActionKind::Pass
    ));
}

#[test]
fn bot_holds_dragon_engine_pumps_on_the_opponents_draw() {
    let (mut engine, decks) = setup(
        &[
            (2, "Mountain", false),
            (2, "Mountain", false),
            (2, "Dragon Engine", false),
        ],
        &[],
    );
    until(&mut engine, |engine| {
        engine.active_flow().turn.ordinal == 3
            && engine.active_flow().turn.step == Some(StepKind::Draw)
            && engine.semantic_actor() == PlayerId(2)
    });
    let report = search(&engine, &decks);
    assert!(report.completed_depth > 0);
    assert!(matches!(
        report.action.unwrap().steps[0].kind,
        SimulationActionKind::Pass
    ));
}

#[test]
fn bot_keeps_unsummon_when_bouncing_a_bear_has_no_attack_or_rescue_value() {
    let (engine, decks) = setup(
        &[(1, "Island", false), (2, "Grizzly Bears", false)],
        &[(1, "Unsummon")],
    );
    let report = search(&engine, &decks);
    assert!(report.completed_depth > 0);
    assert!(matches!(
        report.action.unwrap().steps[0].kind,
        SimulationActionKind::Pass
    ));
}
