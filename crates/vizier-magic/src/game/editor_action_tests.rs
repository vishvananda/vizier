use super::*;
use crate::{
    AbilityActivation, CommandOrigin, MagicCommand, MagicCommandMeta, MagicOutcome,
    ManaAbilityActivation, Target,
};
use vizier_core::{ActorId, ClientCommandId};

#[path = "editor_action_continuation_tests.rs"]
mod continuation;
#[path = "editor_action_record_tests.rs"]
mod record;

fn source() -> MagicEngine {
    let pack = CardPack::from_artifact(include_bytes!(
        "../../../../fixtures/cardpacks/supported-playtest.vzc"
    ))
    .unwrap();
    let cards = [
        ("Prodigal Sorcerer", ZoneKind::Battlefield),
        ("Forest", ZoneKind::Battlefield),
        ("Island", ZoneKind::Hand),
        ("Mogg Fanatic", ZoneKind::Battlefield),
        ("Ornithopter", ZoneKind::Hand),
    ]
    .into_iter()
    .map(|(name, zone)| PuzzleCard {
        definition: pack
            .id_for_name(name)
            .unwrap_or_else(|| panic!("missing {name}")),
        owner: PlayerId(1),
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    })
    .collect();
    let engine = MagicEngine::new_puzzle(
        MatchId([115; 16]),
        [116; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    // Establish a debug position without pretending these artifacts entered.
    let definition = engine.pack.id_for_name("Ankh of Mishra").unwrap();
    let mut draft = engine.begin_position_edit().unwrap();
    draft
        .apply(
            0,
            &vec![
                PositionEdit::Add {
                    definition,
                    owner: PlayerId(1),
                    destination: EditorZone::Battlefield,
                    placement: RegionPlacement::Top,
                };
                2
            ],
        )
        .unwrap();
    draft.fork(1, MatchId([120; 16])).unwrap()
}
fn object(engine: &MagicEngine, name: &str) -> ObjectId {
    let definition = engine.pack.id_for_name(name).unwrap();
    engine
        .state
        .active_objects()
        .find_map(|(id, _)| (engine.card_definition(id) == Some(definition)).then_some(id))
        .unwrap()
}
fn meta(engine: &MagicEngine) -> MagicCommandMeta {
    if let Some(pending) = &engine.in_flight {
        return pending.meta;
    }
    let PriorityState::Window { holder, .. } = engine.active_flow().priority else {
        panic!("priority")
    };
    MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(engine.state.revision.0 + 400),
        actor: ActorId(u64::from(holder.0)),
        player: holder,
        base_revision: engine.state.revision,
        origin: CommandOrigin::Player,
    }
}
fn activate(action: &mut PositionAction, name: &str) -> MagicOutcome {
    let source = object(action.engine(), name);
    let ability_ordinal = action
        .engine()
        .effective_activated_abilities(source)
        .unwrap()[0]
        .0;
    action
        .submit(
            meta(action.engine()),
            MagicCommand::ActivateAbility {
                activation: AbilityActivation {
                    source,
                    ability_ordinal,
                },
            },
        )
        .unwrap()
}
fn targeted(action: &mut PositionAction, name: &str) {
    let outcome = activate(action, name);
    let MagicOutcome::Suspended(choice) = outcome else {
        panic!("target choice: {outcome:?}");
    };
    assert_eq!(action.status(), EditorActionStatus::Pending);
    let outcome = action
        .submit(
            meta(action.engine()),
            choice.choose_single(Target::Player(PlayerId(2))).unwrap(),
        )
        .unwrap();
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert_eq!(action.status(), EditorActionStatus::Complete);
}
fn resolve(mut engine: MagicEngine) -> MagicEngine {
    for _ in 0..2 {
        let outcome = engine.submit(meta(&engine), MagicCommand::PassPriority);
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    }
    engine
}

#[test]
fn action_pays_tap_cost_and_stops_before_resolution_without_changing_source() {
    let source = source();
    let original = source.serialization_record();
    let mut draft = source.begin_position_edit().unwrap();
    let before = draft.engine().serialization_record();
    let mut action = draft.begin_action(0).unwrap();
    targeted(&mut action, "Prodigal Sorcerer");
    assert_eq!(draft.engine().serialization_record(), before);
    assert_eq!(action.engine().player(PlayerId(2)).unwrap().life.get(), 20);
    assert_eq!(action.engine().stack_objects().len(), 1);
    let ObjectRole::Permanent(permanent) = &action
        .engine()
        .state
        .active_object(object(action.engine(), "Prodigal Sorcerer"))
        .unwrap()
        .role
    else {
        panic!("permanent");
    };
    assert!(permanent.tapped);
    assert_eq!(
        action.submit(meta(action.engine()), MagicCommand::PassPriority),
        Err(PositionEditError::UnsupportedAction)
    );
    assert_eq!(action.commands().len(), 2);
    let mut replayed = draft.begin_action(0).unwrap();
    for (meta, command) in action.commands() {
        replayed.submit(*meta, command.clone()).unwrap();
    }
    assert_eq!(
        replayed.engine().serialization_record(),
        action.engine().serialization_record()
    );
    assert_eq!(
        MagicEngine::production_replay(
            action.engine().initial_state().clone(),
            action.engine().batches()
        )
        .unwrap(),
        action.engine().state
    );
    draft.accept_action(action).unwrap();
    assert_eq!(draft.revision(), 1);
    let fork = draft.fork(1, MatchId([117; 16])).unwrap();
    let restored =
        MagicEngine::from_serialization_record(fork.pack.clone(), fork.serialization_record())
            .unwrap();
    let resolved = resolve(fork);
    assert_eq!(resolved.player(PlayerId(2)).unwrap().life.get(), 19);
    assert_eq!(resolved.state, resolve(restored).state);
    assert_eq!(source.serialization_record(), original);
}

#[test]
fn sacrifice_activation_keeps_native_last_known_information() {
    let source = source();
    let mut draft = source.begin_position_edit().unwrap();
    let mut action = draft.begin_action(0).unwrap();
    let sacrificed = object(action.engine(), "Mogg Fanatic");
    targeted(&mut action, "Mogg Fanatic");
    assert!(action.engine().state.active_object(sacrificed).is_none());
    let stack = action
        .engine()
        .state
        .active_object(action.engine().stack_objects()[0])
        .unwrap();
    let ObjectRole::StackAbility(ability) = &stack.role else {
        panic!("ability");
    };
    assert!(matches!(
        ability.source,
        crate::state::ObjectReference::LastKnown(_)
    ));
    draft.accept_action(action).unwrap();
    let resolved = resolve(draft.fork(1, MatchId([118; 16])).unwrap());
    assert_eq!(resolved.player(PlayerId(2)).unwrap().life.get(), 19);
    assert!(source.state.active_object(sacrificed).is_some());
}

#[test]
fn cancelling_pending_action_or_discarding_completed_action_preserves_draft() {
    let source = source();
    let mut draft = source.begin_position_edit().unwrap();
    let original = draft.engine().serialization_record();
    let mut action = draft.begin_action(0).unwrap();
    let MagicOutcome::Suspended(choice) = activate(&mut action, "Prodigal Sorcerer") else {
        panic!("targets");
    };
    assert_eq!(
        action.submit(meta(action.engine()), MagicCommand::PassPriority),
        Err(PositionEditError::UnsupportedAction)
    );
    assert!(matches!(
        action
            .submit(
                meta(action.engine()),
                MagicCommand::DecisionCancellation {
                    decision_id: choice.id,
                    decision_revision: choice.expected_revision,
                }
            )
            .unwrap(),
        MagicOutcome::DecisionAborted
    ));
    assert_eq!(action.status(), EditorActionStatus::Cancelled);
    assert_eq!(
        draft.accept_action(action),
        Err(PositionEditError::UnsafeBoundary)
    );
    let mut action = draft.begin_action(0).unwrap();
    targeted(&mut action, "Mogg Fanatic");
    drop(action);
    assert_eq!(draft.engine().serialization_record(), original);
    assert_eq!(draft.revision(), 0);
}

#[test]
fn action_cannot_be_adopted_by_stale_or_different_draft() {
    let source = source();
    let mut draft = source.begin_position_edit().unwrap();
    let mut action = draft.begin_action(0).unwrap();
    targeted(&mut action, "Prodigal Sorcerer");
    draft
        .apply(
            0,
            &[PositionEdit::Life {
                player: PlayerId(1),
                value: 18.into(),
            }],
        )
        .unwrap();
    let before = draft.engine().serialization_record();
    assert_eq!(
        draft.accept_action(action),
        Err(PositionEditError::StaleRevision)
    );
    assert_eq!(draft.engine().serialization_record(), before);
    let mut action = draft.begin_action(1).unwrap();
    targeted(&mut action, "Prodigal Sorcerer");
    let mut other = source.begin_position_edit().unwrap();
    other
        .apply(
            0,
            &[PositionEdit::Life {
                player: PlayerId(1),
                value: 17.into(),
            }],
        )
        .unwrap();
    assert_eq!(
        other.accept_action(action),
        Err(PositionEditError::StaleRevision)
    );
}

#[test]
fn immediate_mana_and_zero_cost_spell_complete_without_autopassing() {
    let source = source();
    let draft = source.begin_position_edit().unwrap();
    let mut action = draft.begin_action(0).unwrap();
    let forest = object(action.engine(), "Forest");
    let result = action
        .submit(
            meta(action.engine()),
            MagicCommand::ActivateManaAbility {
                activation: ManaAbilityActivation {
                    source: forest,
                    ability_ordinal: 0,
                    mana_kind: None,
                    sacrifice: None,
                    counters_removed: None,
                },
            },
        )
        .unwrap();
    assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
    assert_eq!(action.status(), EditorActionStatus::Complete);
    assert!(action.engine().stack_objects().is_empty());
    assert!(!action.engine().player(PlayerId(1)).unwrap().mana.is_empty());
    let mut action = draft.begin_action(0).unwrap();
    let ornithopter = object(action.engine(), "Ornithopter");
    let result = action
        .submit(
            meta(action.engine()),
            MagicCommand::CastSpell {
                object: ornithopter,
            },
        )
        .unwrap();
    assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
    assert_eq!(action.status(), EditorActionStatus::Complete);
    assert_eq!(action.engine().stack_objects().len(), 1);
    assert!(
        action
            .engine()
            .state
            .active_objects()
            .any(|(_, card)| matches!(card.role, ObjectRole::Spell(_)))
    );
}

#[test]
fn land_action_finishes_real_trigger_order_before_returning_to_edit() {
    let source = source();
    let mut draft = source.begin_position_edit().unwrap();
    let before = draft.engine().serialization_record();
    let mut action = draft.begin_action(0).unwrap();
    let island = object(action.engine(), "Island");
    let outcome = action
        .submit(
            meta(action.engine()),
            MagicCommand::PlayLand { object: island },
        )
        .unwrap();
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert_eq!(
        action.status(),
        EditorActionStatus::Pending,
        "committed action still needs trigger ordering"
    );
    let pending = action.engine().pending_trigger_order_decision().unwrap();
    let mut order = pending.candidates.clone();
    order.reverse();
    let outcome = action
        .submit(meta(action.engine()), pending.choose(order).unwrap())
        .unwrap();
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert_eq!(action.status(), EditorActionStatus::Complete);
    assert_eq!(action.engine().stack_objects().len(), 2);
    assert_eq!(action.engine().player(PlayerId(1)).unwrap().life.get(), 20);
    assert_eq!(draft.engine().serialization_record(), before);
    draft.accept_action(action).unwrap();
    let resolved = resolve(resolve(draft.fork(1, MatchId([119; 16])).unwrap()));
    assert_eq!(resolved.player(PlayerId(1)).unwrap().life.get(), 16);
    assert!(source.state.active_object(island).is_some());
}

#[test]
fn refused_input_and_unfinished_sessions_cannot_change_the_draft() {
    let source = source();
    let mut draft = source.begin_position_edit().unwrap();
    let original = draft.engine().serialization_record();
    let mut action = draft.begin_action(0).unwrap();
    let before = action.engine().serialization_record();
    let mut wrong_player = meta(action.engine());
    wrong_player.player = PlayerId(2);
    wrong_player.actor = ActorId(2);
    let source = object(action.engine(), "Prodigal Sorcerer");
    let outcome = action
        .submit(
            wrong_player,
            MagicCommand::ActivateAbility {
                activation: AbilityActivation {
                    source,
                    ability_ordinal: 0,
                },
            },
        )
        .unwrap();
    assert!(matches!(outcome, MagicOutcome::Rejected(_)), "{outcome:?}");
    assert_eq!(action.status(), EditorActionStatus::Ready);
    assert!(action.commands().is_empty());
    assert_eq!(action.engine().serialization_record(), before);
    assert!(matches!(
        activate(&mut action, "Prodigal Sorcerer"),
        MagicOutcome::Suspended(_)
    ));
    assert_eq!(
        draft.accept_action(action),
        Err(PositionEditError::UnsafeBoundary)
    );
    assert_eq!(draft.engine().serialization_record(), original);
}
