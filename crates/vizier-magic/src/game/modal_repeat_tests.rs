use super::test_support::{
    Driver, engine_with_card_source_and_opening, object_in, recipient_truth,
};
use super::{MagicCommand, MagicEngine, MagicOutcome, Target, TargetSelection};
use crate::state::{ModeId, ObjectRole, ZoneKind};
use vizier_core::{MatchId, PlayerId};

const SPELL: &str = "00000000-0000-4000-8000-000000004761";
const LAND: &str = "00000000-0000-4000-8000-000000004762";
const SOURCE: &str = "00000000-0000-4000-8000-000000004763";
const CARDS: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000004761","name":"Generic Repeated Search","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Choose three. You may choose the same mode more than once.\n• Search your library for a basic land card, put it onto the battlefield tapped, then shuffle.\n• You gain 2 life."}
{"oracle_id":"00000000-0000-4000-8000-000000004762","name":"Generic Basic Land","layout":"normal","type_line":"Basic Land — Forest","oracle_text":""}
{"oracle_id":"00000000-0000-4000-8000-000000004763","name":"Generic Trigger Source","layout":"normal","mana_cost":"{0}","type_line":"Creature","power":"2","toughness":"3","oracle_text":"When this creature enters, you gain 7 life."}"#;

#[track_caller]
fn recipient_roots(engine: &MagicEngine) {
    let caller = std::panic::Location::caller();
    if let Some(cursor) = &engine.in_flight
        && let super::in_flight::InFlightStage::ObjectGroupChoice { kind, .. } = cursor.stage
        && let Some(evaluation) = &cursor.evaluation
    {
        let rebuilt = super::resolution_evaluation::rebuild_object_group_prefix(
            engine,
            cursor.subject.object(),
            cursor.decision_player,
            kind,
            &cursor.object_group_selections,
        )
        .unwrap_or_else(|error| {
            panic!(
                "prefix at {caller}: {error:?}; mode {:?}",
                evaluation.mode_ordinal
            )
        })
        .0;
        assert_eq!(&rebuilt, evaluation, "prefix at {caller}");
    }
    for viewer in [PlayerId(1), PlayerId(2)] {
        let graph = engine
            .semantic_reference_graph(viewer)
            .unwrap_or_else(|error| panic!("recipient graph {viewer:?} at {caller}: {error:?}"));
        let root = MagicEngine::from_semantic_graph(
            MatchId([76; 16]),
            [76; 32],
            engine.card_pack().clone(),
            &graph,
            &recipient_truth(engine, &graph),
        );
        let private_announcement = engine.in_flight.as_ref().is_some_and(|cursor| {
            (matches!(cursor.subject, super::in_flight::InFlightSubject::Cast(_))
                || matches!(
                    cursor.stage,
                    super::in_flight::InFlightStage::ObjectGroupChoice { .. }
                        | super::in_flight::InFlightStage::ProliferateChoice { .. }
                ))
                && engine.decision_authority(cursor.decision_player) != Some(viewer)
        });
        if private_announcement {
            assert!(
                graph.pending_modes.is_none()
                    && graph.pending_targets.is_none()
                    && graph.pending_object_group.is_none()
            );
            assert!(matches!(
                root,
                Err(crate::SimulationError::IncompleteKnowledge)
            ));
        } else {
            let root = root.unwrap_or_else(|error| {
                panic!("independent recipient {viewer:?} root at {caller}: {error:?}")
            });
            assert_eq!(root.semantic_reference_graph(viewer).unwrap(), graph);
        }
    }
}

pub(crate) fn repeated_search_occurrences_resume_after_checkpoints_and_independent_roots() {
    let a = PlayerId(1);
    let mut engine = engine_with_card_source_and_opening(
        MatchId([76; 16]),
        CARDS,
        &[LAND, LAND, LAND, SPELL],
        &[LAND; 4],
        1,
    );
    let spell = object_in(&engine, Some(a), ZoneKind::Hand, SPELL);
    let mut driver = Driver::new();
    recipient_roots(&engine);
    let MagicOutcome::SuspendedModes(modes) = driver.submit(
        &mut engine,
        a,
        MagicCommand::CastSpell { object: spell },
        String::new(),
    ) else {
        panic!("modal decision");
    };
    assert!(modes.allow_repetition);
    assert_eq!(modes.bounded_selections(4).unwrap().choices.len(), 4);
    recipient_roots(&engine);
    driver.checkpoint(&engine);
    driver.commit(
        &mut engine,
        a,
        modes.choose_modes(vec![ModeId(1); 3]).unwrap(),
    );
    recipient_roots(&engine);
    driver.pass_holder(&mut engine);
    let mut outcome = driver.pass_holder(&mut engine);
    for occurrence in 0..3 {
        let MagicOutcome::SuspendedObjectGroup(search) = outcome else {
            panic!("search {occurrence}: {outcome:?}");
        };
        driver.checkpoint(&engine);
        recipient_roots(&engine);
        let land = search.candidates[0];
        outcome = driver.submit(
            &mut engine,
            a,
            search.choose(vec![land]).unwrap(),
            String::new(),
        );
    }
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert!(engine.stack_objects().is_empty());
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .len(),
        3
    );
    recipient_roots(&engine);
}

pub(crate) fn counter_mode_accepts_a_trigger_and_phasing_returns_at_the_controllers_next_turn() {
    let a = PlayerId(1);
    let b = PlayerId(2);
    let cards = CARDS.replace(
        "Search your library for a basic land card, put it onto the battlefield tapped, then shuffle.\\n• You gain 2 life.",
        "You gain 2 life.\\n• Target creature phases out.\\n• Counter target activated or triggered ability.",
    );
    let mut engine = engine_with_card_source_and_opening(
        MatchId([77; 16]),
        &cards,
        &[LAND, LAND, SOURCE, SPELL],
        &[LAND; 4],
        2,
    );
    let mut driver = Driver::new();
    let source = object_in(&engine, Some(a), ZoneKind::Hand, SOURCE);
    let spell = object_in(&engine, Some(a), ZoneKind::Hand, SPELL);
    driver.commit(&mut engine, a, MagicCommand::CastSpell { object: source });
    driver.pass_holder(&mut engine);
    driver.pass_holder(&mut engine);
    let source = object_in(&engine, None, ZoneKind::Battlefield, SOURCE);
    let trigger = engine.stack_objects()[0];
    assert!(matches!(
        engine.state.objects().get(trigger).unwrap().role,
        ObjectRole::StackAbility(_)
    ));
    let MagicOutcome::SuspendedModes(modes) = driver.submit(
        &mut engine,
        a,
        MagicCommand::CastSpell { object: spell },
        String::new(),
    ) else {
        panic!("modal decision");
    };
    let chosen = driver.submit(
        &mut engine,
        a,
        modes
            .choose_modes(vec![ModeId(1), ModeId(2), ModeId(3)])
            .unwrap(),
        String::new(),
    );
    let MagicOutcome::Suspended(targets) = chosen else {
        panic!("target decision: {chosen:?}");
    };
    assert!(
        targets.groups[1]
            .legal_targets
            .contains(&Target::Object(trigger))
    );
    assert!(
        !targets.groups[1]
            .legal_targets
            .contains(&Target::Object(source))
    );
    assert!(
        !targets.groups[1]
            .legal_targets
            .contains(&Target::Object(spell))
    );
    recipient_roots(&engine);
    driver.checkpoint(&engine);
    driver.commit(
        &mut engine,
        a,
        MagicCommand::ChooseTargets {
            decision_id: targets.id,
            decision_revision: targets.expected_revision,
            groups: vec![
                TargetSelection {
                    group_id: 1,
                    targets: vec![Target::Object(source)],
                    divisions: vec![],
                },
                TargetSelection {
                    group_id: 2,
                    targets: vec![Target::Object(trigger)],
                    divisions: vec![],
                },
            ],
        },
    );
    recipient_roots(&engine);
    driver.resolve(&mut engine);
    assert!(engine.stack_objects().is_empty());
    assert_eq!(engine.player(a).unwrap().life.get(), 22);
    let is_phased = |engine: &MagicEngine| matches!(&engine.state.objects().get(source).unwrap().role, ObjectRole::Permanent(p) if p.phased_out);
    assert!(is_phased(&engine));
    recipient_roots(&engine);
    driver.checkpoint(&engine);
    driver.finish_turn(&mut engine);
    assert_eq!(engine.active_player(), Some(b));
    assert!(is_phased(&engine));
    driver.finish_turn(&mut engine);
    assert!(!is_phased(&engine));
    recipient_roots(&engine);
}

pub(crate) fn repeated_proliferate_exports_each_occurrence_and_refuses_forged_positions() {
    let a = PlayerId(1);
    let cards = CARDS.replace("Search your library for a basic land card, put it onto the battlefield tapped, then shuffle.", "Proliferate.");
    let mut engine = engine_with_card_source_and_opening(
        MatchId([78; 16]),
        &cards,
        &[LAND, LAND, LAND, SPELL],
        &[LAND; 4],
        1,
    );
    let spell = object_in(&engine, Some(a), ZoneKind::Hand, SPELL);
    let mut driver = Driver::new();
    let MagicOutcome::SuspendedModes(modes) = driver.submit(
        &mut engine,
        a,
        MagicCommand::CastSpell { object: spell },
        String::new(),
    ) else {
        panic!("modes");
    };
    driver.commit(
        &mut engine,
        a,
        modes.choose_modes(vec![ModeId(1); 3]).unwrap(),
    );
    driver.pass_holder(&mut engine);
    let mut outcome = driver.pass_holder(&mut engine);
    for position in 1..=3 {
        let choice = engine
            .pending_proliferate_decision()
            .unwrap_or_else(|| panic!("proliferate {position}: {outcome:?}"));
        driver.next_command = engine.pending_command_id().unwrap().0;
        driver.checkpoint(&engine);
        let graph = engine.semantic_reference_graph(a).unwrap();
        assert!(graph.pending_proliferate.is_some(), "pending export");
        recipient_roots(&engine);
        assert_eq!(
            graph.pending_proliferate.as_ref().unwrap().mode_position,
            Some(position)
        );
        for invalid in [0, 4] {
            let mut forged = graph.clone();
            forged.pending_proliferate.as_mut().unwrap().mode_position = Some(invalid);
            assert!(
                MagicEngine::from_semantic_graph(
                    MatchId([78; 16]),
                    [78; 32],
                    engine.card_pack().clone(),
                    &forged,
                    &recipient_truth(&engine, &forged)
                )
                .is_err()
            );
        }
        outcome = driver.submit(
            &mut engine,
            a,
            choice.choose(vec![], vec![]).unwrap(),
            String::new(),
        );
    }
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert!(engine.stack_objects().is_empty());
    recipient_roots(&engine);
}
