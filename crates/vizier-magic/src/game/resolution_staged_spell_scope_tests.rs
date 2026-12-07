use super::*;
use crate::game::{ExecutionMode, query::RulesQuery, resolution_staged_spell as staged};
use crate::state::{FlowAddress, LastKnownId, ManaRequirement, SpellState, StackChoices};

fn parent_address(engine: &MagicEngine) -> FlowAddress {
    let parent = engine.state.root_instance();
    FlowAddress {
        game: parent.id,
        flow: parent.flows.iter().next().unwrap().0,
    }
}

fn spell_mut(engine: &mut MagicEngine, stack: ObjectId) -> &mut SpellState {
    let ObjectRole::Spell(spell) = &mut engine.state.objects_mut().get_mut(stack).unwrap().role
    else {
        panic!("staged spell")
    };
    spell
}

fn restore(engine: &MagicEngine) -> MagicEngine {
    MagicEngine::from_serialization_record(engine.pack.clone(), engine.serialization_record())
        .expect("restore staged child decision")
}

fn assert_replay(engine: &MagicEngine) {
    assert_eq!(
        MagicEngine::production_replay(engine.initial_state().clone(), engine.batches())
            .expect("replay staged resolution"),
        engine.state
    );
}

fn foreign_snapshot(engine: &MagicEngine) -> ObjectReference {
    ObjectReference::LastKnown(
        engine
            .state
            .last_known
            .iter()
            .find(|(_, snapshot)| snapshot.object.game == engine.state.root_game)
            .map(|(id, _)| id)
            .expect("parent transfer snapshot"),
    )
}

fn choose_high(engine: &mut MagicEngine, driver: &mut Driver) -> ObjectId {
    let search = begin_search(engine, driver);
    let high = selected_candidate(engine, &search, HIGH_ARTIFACT);
    resume_committed(engine, driver, search.choose(high).unwrap());
    engine.stack_objects()[0]
}

#[test]
fn child_staged_choices_restore_and_finish_without_changing_the_parent() {
    for decline in [false, true] {
        let (mut engine, mut driver) = setup_in_context(MatchId(*b"stage-child-test"), true);
        let parent = engine.state.root_instance().clone();
        let child = engine.state.active_flow_address();
        let sacrifice = begin_sacrifice(&mut engine, &mut driver);
        let stack = engine.stack_objects()[0];
        let parent_query = RulesQuery::for_engine_flow(&engine, parent_address(&engine)).unwrap();
        assert_eq!(staged::sacrifice_choice(parent_query, stack), None);
        assert_eq!(
            staged::sacrifice_choice(engine.rules_query(), stack),
            Some((PlayerId(1), sacrifice.candidates.clone()))
        );
        let answer = sacrifice.choose(sacrifice.candidates[0]).unwrap();
        let mut restored = restore(&engine);
        restored.set_execution_mode(ExecutionMode::Checked);
        resume_committed(&mut engine, &driver, answer.clone());
        resume_committed(&mut restored, &driver, answer);
        assert_eq!(
            engine.serialization_record(),
            restored.serialization_record()
        );

        let search = engine.pending_object_choice_decision().unwrap();
        let parent_query = RulesQuery::for_engine_flow(&engine, parent_address(&engine)).unwrap();
        assert_eq!(staged::current_object_choice(parent_query, stack), None);
        assert_eq!(
            staged::current_object_choice(engine.rules_query(), stack),
            Some((PlayerId(1), search.candidates.clone(), true))
        );
        assert_eq!(search.candidates.len(), 2);
        let high = selected_candidate(&engine, &search, HIGH_ARTIFACT);
        let answer = search.choose(high).unwrap();
        let mut restored = restore(&engine);
        resume_committed(&mut engine, &driver, answer.clone());
        resume_committed(&mut restored, &driver, answer);
        assert_eq!(
            engine.serialization_record(),
            restored.serialization_record()
        );

        let parent_query = RulesQuery::for_engine_flow(&engine, parent_address(&engine)).unwrap();
        assert_eq!(staged::requirements(parent_query, stack), None);
        assert_eq!(staged::current_payment_choices(parent_query, stack), None);
        assert_eq!(
            staged::requirements(engine.rules_query(), stack),
            Some((
                PlayerId(1),
                vec![ManaRequirement::Generic(CheckedI64::new(2))]
            ))
        );
        let payment = engine.pending_payment().unwrap();
        let answer = MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: if decline {
                crate::ManaPaymentChoice::Cancel
            } else {
                crate::ManaPaymentChoice::auto_pay()
            },
        };
        let meta = driver.meta(&engine, PlayerId(1));
        let mut restored = restore(&engine);
        restored.set_execution_mode(ExecutionMode::Checked);
        resume_committed(&mut engine, &driver, answer.clone());
        resume_committed(&mut restored, &driver, answer.clone());
        assert!(engine.submit_tracked(meta, answer).replayed);
        assert_eq!(
            engine.serialization_record(),
            restored.serialization_record()
        );
        assert!(engine.stack_objects().is_empty());
        assert!(has_definition(
            &engine,
            if decline { Some(PlayerId(1)) } else { None },
            if decline {
                ZoneKind::Graveyard
            } else {
                ZoneKind::Battlefield
            },
            HIGH_ARTIFACT
        ));
        assert_eq!(engine.state.root_instance(), &parent);
        assert_eq!(engine.state.active_flow_address(), child);
        assert_replay(&engine);
    }
}

#[test]
fn staged_search_rejects_foreign_or_missing_sacrifice_snapshots() {
    let (mut engine, mut driver) = setup_in_context(MatchId(*b"stage-scope-lki1"), true);
    let search = begin_search(&mut engine, &mut driver);
    let stack = engine.stack_objects()[0];
    let original = spell_mut(&mut engine, stack).clone();
    let foreign = foreign_snapshot(&engine);
    for reference in [
        foreign,
        ObjectReference::LastKnown(LastKnownId::from_index(u32::MAX)),
        ObjectReference::Live(search.candidates[0]),
    ] {
        spell_mut(&mut engine, stack).choices.ordered_objects = vec![reference];
        assert_eq!(
            staged::current_object_choice(engine.rules_query(), stack),
            None
        );
    }
    *spell_mut(&mut engine, stack) = original.clone();
    spell_mut(&mut engine, stack).controller = PlayerId(99);
    assert_eq!(
        staged::current_object_choice(engine.rules_query(), stack),
        None
    );
    *spell_mut(&mut engine, stack) = original;
    assert!(staged::current_object_choice(engine.rules_query(), stack).is_some());
    resume_committed(&mut engine, &driver, search.cancel());
    assert_replay(&engine);
}

#[test]
fn staged_payment_requires_a_valid_local_capture_pair() {
    let (mut engine, mut driver) = setup_in_context(MatchId(*b"stage-scope-pay1"), true);
    let stack = choose_high(&mut engine, &mut driver);
    let original = spell_mut(&mut engine, stack).clone();
    let own = &original.choices.ordered_objects;
    let foreign = foreign_snapshot(&engine);
    let parent = RulesQuery::for_engine_flow(&engine, parent_address(&engine)).unwrap();
    let foreign_live = parent.objects_in(parent.location(ZoneKind::Library, Some(PlayerId(2))))[0];
    for captures in [
        vec![],
        vec![own[0].clone()],
        vec![foreign.clone(), own[1].clone()],
        vec![own[0].clone(), foreign],
        vec![own[0].clone(), ObjectReference::Live(foreign_live)],
        vec![
            ObjectReference::LastKnown(LastKnownId::from_index(u32::MAX)),
            own[1].clone(),
        ],
        vec![
            own[0].clone(),
            ObjectReference::Live(ObjectId::from_parts(u32::MAX, 1)),
        ],
        vec![own[1].clone(), own[0].clone()],
    ] {
        spell_mut(&mut engine, stack).choices.ordered_objects = captures;
        assert_eq!(staged::requirements(engine.rules_query(), stack), None);
        assert_eq!(
            staged::current_payment_choices(engine.rules_query(), stack),
            None,
            "a failed amount lookup must not advertise a payment choice"
        );
    }
    *spell_mut(&mut engine, stack) = original.clone();
    spell_mut(&mut engine, stack).controller = PlayerId(99);
    assert_eq!(staged::requirements(engine.rules_query(), stack), None);
    assert_eq!(
        staged::current_payment_choices(engine.rules_query(), stack),
        None
    );
    *spell_mut(&mut engine, stack) = original.clone();
    assert_eq!(
        staged::current_payment_choices(engine.rules_query(), stack),
        Some(original.choices)
    );
}

#[test]
fn staged_payment_completion_rejects_a_cursor_from_another_game() {
    for decline in [false, true] {
        let (mut engine, mut driver) = setup_in_context(MatchId(*b"stage-scope-end1"), true);
        let stack = choose_high(&mut engine, &mut driver);
        let choices: StackChoices = spell_mut(&mut engine, stack).choices.clone();
        let child = engine.state.active_flow_address();
        engine.in_flight.as_mut().unwrap().address = parent_address(&engine);
        let before = engine.serialization_record();
        let meta = driver.meta(&engine, PlayerId(1));
        let outcome = if decline {
            staged::finish_declined(&mut engine, meta, stack)
        } else {
            staged::finish_paid(&mut engine, meta, PlayerId(1), stack, &choices, &[])
        };
        assert_eq!(
            outcome,
            MagicOutcome::Rejected(CommandRejection::IllegalPaymentDecision)
        );
        assert_eq!(
            engine.serialization_record(),
            before,
            "rejection must retain the cursor"
        );
        engine.in_flight.as_mut().unwrap().address = child;
        assert!(engine.validate_in_flight().is_ok());
    }
}

#[test]
fn staged_sacrifice_with_no_search_candidates_still_finishes_and_shuffles() {
    for child in [false, true] {
        let (mut engine, mut driver) = setup_in_context(MatchId(*b"stage-no-search1"), child);
        for oracle in [LOW_ARTIFACT, HIGH_ARTIFACT] {
            let object = object_in(&engine, Some(PlayerId(1)), ZoneKind::Library, oracle);
            crate::game::tests::instance_isolation::move_card(
                &mut engine,
                object,
                ZoneKind::Graveyard,
            );
        }
        let parent = engine.state.root_instance().clone();
        let sacrifice = begin_sacrifice(&mut engine, &mut driver);
        let answer = sacrifice.choose(sacrifice.candidates[0]).unwrap();
        let mut restored = restore(&engine);
        resume_committed(&mut engine, &driver, answer.clone());
        resume_committed(&mut restored, &driver, answer);
        assert_eq!(
            engine.serialization_record(),
            restored.serialization_record()
        );
        assert!(engine.stack_objects().is_empty());
        assert!(engine.in_flight.is_none());
        for oracle in [TRANSMUTE, FODDER] {
            assert!(has_definition(
                &engine,
                Some(PlayerId(1)),
                ZoneKind::Graveyard,
                oracle
            ));
        }
        assert!(
            engine
                .batches()
                .last()
                .unwrap()
                .events
                .iter()
                .any(|event| matches!(event.kind, MagicEventKind::RegionShuffled(_)))
        );
        if child {
            assert_eq!(engine.state.root_instance(), &parent);
        }
        assert_replay(&engine);
    }
}
