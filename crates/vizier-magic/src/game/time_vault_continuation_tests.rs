use super::*;

const ORB: &str = "1dcbd583-3388-4b34-a7cd-131648aa6abd";
const OPTIONAL: &str = "00000000-0000-4000-8000-000000000980";
const SMOKE: &str = "8aa97d25-cd51-4ceb-b7eb-af64f0914a8c";
const SMOKE_CARD: &str = r#"{"oracle_id":"8aa97d25-cd51-4ceb-b7eb-af64f0914a8c","name":"Smoke","layout":"normal","mana_cost":"{R}{R}","type_line":"Enchantment","oracle_text":"Players can't untap more than one creature during their untap steps."}"#;

/// Cards past the maximum hand size, so the cleanup before the prospective
/// turn asks the active player which to discard.
const CROWD: usize = 8;

fn setup_choices(
    constrained: bool,
    optional: bool,
    discard: bool,
) -> (MagicEngine, Driver, ObjectId) {
    let source = cards();
    let mut first = Vec::new();
    let mut second = vec![TIME_VAULT];
    if constrained {
        first.push(ORB);
    }
    if optional {
        first.push(OPTIONAL);
        second.push(OPTIONAL);
    }
    if discard {
        first.extend([FOREST; CROWD]);
        second.extend([FOREST; CROWD]);
    }
    let (mut engine, _, driver, _, second) =
        setup_battlefield(MatchId(*b"turn-choice-tail"), &source, &first, &second);
    if discard {
        crowd_hand(&mut engine);
    }
    tap_for_choices(&mut engine);
    (engine, driver, second[0])
}

fn tap_for_choices(engine: &mut MagicEngine) {
    let battlefield = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .to_vec();
    for object in battlefield {
        if engine.card_definition(object) == engine.pack.id_for_oracle(ORB) {
            continue;
        }
        let timestamp = engine.state.next_timestamp;
        let ObjectRole::Permanent(permanent) =
            &mut engine.state.objects_mut().get_mut(object).unwrap().role
        else {
            panic!("permanent");
        };
        permanent.set_tapped(true, timestamp);
    }
    engine.initial_state = crate::game::share_state(engine.state.clone());
}

pub(crate) fn prepared_optional_for_recipient_root(skip: bool, constrained: bool) -> MagicEngine {
    let (mut engine, mut driver, _) = setup_choices(constrained, true, false);
    let replacement = advance_to_replacement(&mut engine, &mut driver);
    let command = replacement.choose(u32::from(skip)).expect("turn answer");
    let mut outcome = respond(&mut engine, replacement.player, command);
    if constrained {
        let MagicOutcome::SuspendedObjectChoice(choice) = outcome else {
            panic!("constrained untap: {outcome:?}")
        };
        let command = MagicCommand::ChooseObject {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            object: choice.candidates[0],
        };
        outcome = respond(&mut engine, choice.player, command);
    }
    assert!(
        matches!(outcome, MagicOutcome::SuspendedTapState(_)),
        "{outcome:?}"
    );
    engine
}

pub(crate) fn prepared_optional_after_private_cleanup_for_recipient_view() -> MagicEngine {
    let (mut engine, mut driver, _) = setup_choices(false, true, true);
    let replacement = advance_to_replacement(&mut engine, &mut driver);
    let outcome = respond(
        &mut engine,
        replacement.player,
        replacement.choose(0).expect("decline turn skip"),
    );
    assert!(
        matches!(outcome, MagicOutcome::SuspendedTapState(_)),
        "{outcome:?}"
    );
    engine
}

pub(crate) fn prepared_constrained_for_recipient_root(skip: bool) -> MagicEngine {
    let (mut engine, mut driver, _) = setup_choices(true, true, false);
    let replacement = advance_to_replacement(&mut engine, &mut driver);
    let command = replacement.choose(u32::from(skip)).expect("turn answer");
    let outcome = respond(&mut engine, replacement.player, command);
    assert!(
        matches!(outcome, MagicOutcome::SuspendedObjectChoice(_)),
        "{outcome:?}"
    );
    engine
}

pub(crate) fn prepared_constrained_after_cleanup_for_recipient_root(skip: bool) -> MagicEngine {
    let (mut engine, mut driver, _) = setup_choices(true, true, true);
    let replacement = advance_to_replacement(&mut engine, &mut driver);
    let outcome = respond(
        &mut engine,
        replacement.player,
        replacement.choose(u32::from(skip)).unwrap(),
    );
    assert!(
        matches!(outcome, MagicOutcome::SuspendedObjectChoice(_)),
        "{outcome:?}"
    );
    engine
}

pub(crate) fn prepared_turn_replacement_for_recipient_root(
    prior: bool,
    discard: bool,
) -> MagicEngine {
    let (mut engine, mut driver) = if prior {
        let source = cards();
        let mut permanents = vec![TIME_VAULT, OPTIONAL];
        if discard {
            permanents.extend([FOREST; CROWD]);
        }
        let (mut engine, _, driver, _, _) = setup_battlefield(
            MatchId(*b"turn-replace-two"),
            &source,
            &permanents,
            &permanents,
        );
        if discard {
            crowd_hand(&mut engine);
        }
        tap_for_choices(&mut engine);
        (engine, driver)
    } else {
        let (engine, driver, _) = setup_choices(false, true, discard);
        (engine, driver)
    };
    let replacement = advance_to_replacement(&mut engine, &mut driver);
    if prior {
        let command = replacement.choose(1).expect("skip first vault turn");
        let outcome = respond(&mut engine, replacement.player, command);
        assert!(
            matches!(outcome, MagicOutcome::SuspendedReplacement(_)),
            "{outcome:?}"
        );
    }
    engine
}

pub(crate) fn prepared_partially_constrained_for_recipient_root(skip: bool) -> MagicEngine {
    let source = format!("{}\n{SMOKE_CARD}", cards());
    let first = [ORB, SMOKE, SMOKE, BEARS, BEARS, OPTIONAL];
    let second = [TIME_VAULT, OPTIONAL, BEARS, BEARS];
    let (mut engine, _, mut driver, _, _) =
        setup_battlefield(MatchId(*b"turn-multi-limit"), &source, &first, &second);
    tap_for_choices(&mut engine);
    let replacement = advance_to_replacement(&mut engine, &mut driver);
    let command = replacement.choose(u32::from(skip)).expect("turn answer");
    let outcome = respond(&mut engine, replacement.player, command);
    let MagicOutcome::SuspendedObjectChoice(choice) = outcome else {
        panic!("land untap: {outcome:?}")
    };
    let command = MagicCommand::ChooseObject {
        decision_id: choice.id,
        decision_revision: choice.expected_revision,
        object: choice.candidates[0],
    };
    let outcome = respond(&mut engine, choice.player, command);
    assert!(
        matches!(outcome, MagicOutcome::SuspendedObjectChoice(_)),
        "{outcome:?}"
    );
    engine
}

/// Returns the active player's extra Forests to their hand and puts the
/// opponent's in their library, leaving both battlefields as they would be
/// without the extras.
fn crowd_hand(engine: &mut MagicEngine) {
    assert_eq!(engine.active_player(), Some(PlayerId(1)));
    let forest = engine.pack.id_for_oracle(FOREST);
    let battlefield = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .to_vec();
    let mut requests = Vec::new();
    for (player, zone) in [
        (PlayerId(1), ZoneKind::Hand),
        (PlayerId(2), ZoneKind::Library),
    ] {
        let destination = engine.location(zone, Some(player));
        requests.extend(
            battlefield
                .iter()
                .copied()
                .filter(|object| {
                    engine.card_definition(*object) == forest
                        && engine.controller(*object) == Some(player)
                })
                .take(CROWD)
                .map(|object| {
                    ZoneChangeRequest::move_to(
                        object,
                        engine.state.root_game,
                        destination,
                        RegionPlacement::Top,
                        ObjectRole::ZoneCard,
                    )
                }),
        );
    }
    assert_eq!(requests.len(), 2 * CROWD);
    let batch = engine.zone_batch(&requests).unwrap();
    let event = crate::state::CommittedEvent {
        sequence: engine.state.next_event,
        provenance: crate::state::EventProvenance {
            source: RulesSource::Rule(RuleTag(514)),
            cause: crate::state::CauseRef::Rule(RuleTag(514)),
            parent: None,
            transaction: engine.state.next_transaction,
        },
        visibility: crate::state::VisibilityScope::Private,
        kind: MagicEventKind::ZoneChanged(batch),
    };
    crate::state::apply_committed_event(&mut engine.state, &event).unwrap();
}

fn restore(engine: &mut MagicEngine) {
    let expected = engine.serialization_record();
    *engine = MagicEngine::from_serialization_record(engine.pack.clone(), expected.clone())
        .expect("restore each choice and final state");
    assert_eq!(engine.serialization_record(), expected);
}

fn respond(engine: &mut MagicEngine, player: PlayerId, command: MagicCommand) -> MagicOutcome {
    let retained = engine.in_flight.as_ref().expect("pending choice").meta;
    let metadata = MagicCommandMeta {
        player,
        actor: ActorId(100 + u64::from(player.0)),
        ..retained
    };
    let outcome = engine.submit(metadata, command.clone());
    assert_eq!(
        engine.submit(metadata, command),
        outcome,
        "idempotent answer"
    );
    outcome
}

#[derive(Clone, Copy)]
enum UntapChoices {
    Constrained,
    Optional,
    ConstrainedThenOptional,
}

fn run_choices(choices: UntapChoices, skip: bool, child: bool, discard: bool) {
    let (constrained, optional) = match choices {
        UntapChoices::Constrained => (true, false),
        UntapChoices::Optional => (false, true),
        UntapChoices::ConstrainedThenOptional => (true, true),
    };
    let (mut engine, mut driver, mut vault) = setup_choices(constrained, optional, discard);
    let parent = if child {
        vault = enter_child(&mut engine, vault);
        Some(engine.state.root_instance().clone())
    } else {
        None
    };
    let replacement = advance_to_replacement(&mut engine, &mut driver);
    let transaction_meta = engine.in_flight.as_ref().unwrap().meta;
    restore(&mut engine);
    let command = replacement.choose(u32::from(skip)).unwrap();
    let mut outcome = respond(&mut engine, replacement.player, command);
    let next = if skip { PlayerId(1) } else { PlayerId(2) };
    let mut selected_land = None;
    if constrained {
        let MagicOutcome::SuspendedObjectChoice(choice) = &outcome else {
            panic!("untap selection: {outcome:?}");
        };
        assert_eq!(choice.player, next);
        assert_eq!(choice.candidates.len(), 2);
        assert!(
            choice
                .candidates
                .iter()
                .all(|id| engine.controller(*id) == Some(next))
        );
        let land = choice.candidates[0];
        let command = MagicCommand::ChooseObject {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            object: land,
        };
        restore(&mut engine);
        outcome = respond(&mut engine, next, command);
        selected_land = Some(land);
    }
    if optional {
        let MagicOutcome::SuspendedTapState(choice) = &outcome else {
            panic!("optional untap: {outcome:?}");
        };
        assert_eq!(choice.player, next);
        assert_eq!(
            engine.card_definition(choice.target),
            engine.pack.id_for_oracle(OPTIONAL)
        );
        assert_eq!(engine.controller(choice.target), Some(next));
        let target = choice.target;
        let command = MagicCommand::ChooseTappedState {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            tapped: false,
        };
        restore(&mut engine);
        outcome = respond(&mut engine, next, command);
        assert!(!tapped(&engine, target));
    }
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert_eq!(engine.batches.last().unwrap().actor, transaction_meta.actor);
    assert_eq!(
        engine.batches.last().unwrap().command,
        transaction_meta.command_id
    );
    assert_eq!(engine.active_player(), Some(next));
    assert_eq!(tapped(&engine, vault), !skip);
    if discard {
        let graveyard = engine.location(ZoneKind::Graveyard, Some(PlayerId(1)));
        assert_eq!(engine.objects_in(graveyard).len(), CROWD - 7);
    }
    if let Some(land) = selected_land {
        assert!(!tapped(&engine, land));
    }
    restore(&mut engine);
    if let Some(parent) = parent {
        assert_eq!(engine.state.root_instance(), &parent);
    }
    assert_eq!(
        MagicEngine::production_replay(engine.initial_state().clone(), engine.batches()).unwrap(),
        engine.state
    );
}

#[test]
fn turn_replacements_survive_constrained_untap_choices() {
    for skip in [false, true] {
        for child in [false, true] {
            run_choices(UntapChoices::Constrained, skip, child, false);
        }
    }
}

#[test]
fn turn_replacements_survive_optional_untap_choices() {
    for skip in [false, true] {
        for child in [false, true] {
            run_choices(UntapChoices::Optional, skip, child, false);
        }
    }
}

#[test]
fn turn_replacements_survive_constrained_then_optional_untap_choices() {
    for skip in [false, true] {
        for child in [false, true] {
            run_choices(UntapChoices::ConstrainedThenOptional, skip, child, false);
        }
    }
}

/// The untap choices are answered after the cleanup discard, inside the
/// same turn boundary, and each answer replans the turn. The resume took its
/// cursor out first, so the replan could not see the discard, planned the
/// discard as still to be asked, and faulted. A self-play search reached it
/// from an over-full hand facing an optional-untap artifact.
#[test]
fn untap_choices_answered_after_a_cleanup_discard_keep_the_discard() {
    for choices in [
        UntapChoices::Constrained,
        UntapChoices::Optional,
        UntapChoices::ConstrainedThenOptional,
    ] {
        for skip in [false, true] {
            for child in [false, true] {
                run_choices(choices, skip, child, true);
            }
        }
    }
}

#[test]
fn optional_untap_cursor_accepts_a_rebound_pending_source_order() {
    let source = cards();
    let first = [];
    let second = [TIME_VAULT, OPTIONAL, OPTIONAL];
    let (mut engine, _, mut driver, _, _) =
        setup_battlefield(MatchId(*b"untap-rebind-two"), &source, &first, &second);
    tap_for_choices(&mut engine);
    let replacement = advance_to_replacement(&mut engine, &mut driver);
    let outcome = respond(
        &mut engine,
        replacement.player,
        replacement.choose(0).expect("decline turn skip"),
    );
    assert!(
        matches!(outcome, MagicOutcome::SuspendedTapState(_)),
        "{outcome:?}"
    );
    let mut cursor = engine.in_flight.take().expect("optional cursor");
    let crate::game::in_flight::InFlightStage::TapStateChoice {
        target: first,
        optional_untap: Some(progress),
    } = &cursor.stage
    else {
        panic!("optional cursor")
    };
    let [second] = progress.remaining.as_slice() else {
        panic!("second optional source")
    };
    let (first, second) = (*first, *second);
    cursor
        .continue_optional_untap_choice(
            PlayerId(2),
            second,
            crate::game::in_flight::OptionalUntapProgress {
                constrained_choices: vec![],
                remaining: vec![first],
                kept_tapped: vec![],
            },
        )
        .expect("rebound cursor");
    engine.in_flight = Some(cursor);
    assert!(engine.validate_in_flight().is_ok());
}

fn enter_child(engine: &mut MagicEngine, vault: ObjectId) -> ObjectId {
    let component = engine
        .state
        .objects()
        .get(vault)
        .unwrap()
        .representation
        .card_like()
        .unwrap()
        .components()[0];
    let parent = engine.state.active_flow_address();
    let child = crate::game::tests::instance_isolation::select_child(engine);
    let requests = engine
        .state
        .objects_in_game(parent.game)
        .map(|(object, value)| {
            let region = engine
                .state
                .instances
                .get(parent.game)
                .unwrap()
                .regions
                .get(value.location.region)
                .unwrap();
            let owner = match region.scope {
                crate::state::RegionScope::Player(player) => Some(player),
                crate::state::RegionScope::Shared => None,
                _ => panic!("fixture region"),
            };
            ZoneChangeRequest::move_to(
                object,
                child.game,
                engine.location(region.kind, owner),
                RegionPlacement::Top,
                value.role.clone(),
            )
        })
        .collect::<Vec<_>>();
    let batch = engine.zone_batch(&requests).unwrap();
    let event = crate::state::CommittedEvent {
        sequence: engine.state.next_event,
        provenance: crate::state::EventProvenance {
            source: RulesSource::Rule(RuleTag(729)),
            cause: crate::state::CauseRef::Rule(RuleTag(729)),
            parent: None,
            transaction: engine.state.next_transaction,
        },
        visibility: crate::state::VisibilityScope::Private,
        kind: MagicEventKind::ZoneChanged(batch),
    };
    crate::state::apply_committed_event(&mut engine.state, &event).unwrap();
    engine.batches.clear();
    engine.idempotency.clear();
    engine.initial_state = crate::game::share_state(engine.state.clone());
    engine
        .state
        .components
        .get(component)
        .unwrap()
        .current_object
        .unwrap()
}

#[test]
fn untap_restore_revalidates_the_completed_turn_replacement_prefix() {
    let (mut engine, mut driver, _) = setup_choices(true, true, false);
    let choice = advance_to_replacement(&mut engine, &mut driver);
    let outcome = respond(&mut engine, choice.player, choice.choose(0).unwrap());
    assert!(matches!(outcome, MagicOutcome::SuspendedObjectChoice(_)));
    for tamper in 0..5 {
        let mut record = engine.serialization_record();
        let cursor = record.in_flight.as_mut().unwrap();
        let selections = &mut cursor.rule_replacement_selections;
        match tamper {
            0 => selections.clear(),
            1 => selections.push(selections[0].clone()),
            2 => selections[0].selected = Some(choice.options[0]),
            3 => {
                selections[0].proposal = crate::RuleReplacementProposal::Draw {
                    player: choice.player,
                    occurrence: 0,
                }
            }
            4 => cursor.decision_player = PlayerId(1),
            _ => unreachable!(),
        }
        cursor.refresh_hash();
        assert!(
            MagicEngine::from_serialization_record(engine.pack.clone(), record).is_err(),
            "invalid replacement prefix {tamper}"
        );
    }
    restore(&mut engine);
}
