use super::*;
use crate::state::{ObjectReference, StackAbilityKind, StackAbilityState};
use crate::{HypotheticalPosition, SemanticRootHypothesis};

fn fixture(triggered: bool) -> MagicEngine {
    let text = if triggered {
        r#"{"oracle_id":"00000000-0000-4000-8000-000000006927","name":"Copy Cleric","layout":"normal","mana_cost":"{0}","type_line":"Creature — Cleric","oracle_text":"When this creature enters, you gain 3 life.","power":"1","toughness":"1"}"#
    } else {
        r#"{"oracle_id":"00000000-0000-4000-8000-000000006928","name":"Copy Pinger","layout":"normal","mana_cost":"{0}","type_line":"Creature — Cleric","oracle_text":"{T}: This creature deals 1 damage to any target.","power":"1","toughness":"1"}"#
    };
    let pack = CardPack::from_json_lines(text).unwrap();
    let definition = pack
        .id_for_name(if triggered {
            "Copy Cleric"
        } else {
            "Copy Pinger"
        })
        .unwrap();
    let mut engine = MagicEngine::new_puzzle(
        MatchId([97; 16]),
        [98; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards: vec![PuzzleCard {
                definition,
                owner: PlayerId(1),
                zone: if triggered {
                    ZoneKind::Hand
                } else {
                    ZoneKind::Battlefield
                },
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            }],
        },
    )
    .unwrap();
    if triggered {
        let object = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
        let command = meta(&engine);
        assert!(matches!(
            engine.submit(command, MagicCommand::CastSpell { object }),
            MagicOutcome::Committed(_)
        ));
        pass(&mut engine);
        pass(&mut engine);
    } else {
        let source = engine.objects_in(engine.location(ZoneKind::Battlefield, None))[0];
        let command = meta(&engine);
        let MagicOutcome::Suspended(choice) = engine.submit(
            command,
            MagicCommand::ActivateAbility {
                activation: crate::AbilityActivation {
                    source,
                    ability_ordinal: 0,
                },
            },
        ) else {
            panic!("target choice")
        };
        assert!(matches!(
            engine.submit(
                command,
                choice
                    .choose_single(crate::Target::Player(PlayerId(1)))
                    .unwrap()
            ),
            MagicOutcome::Committed(_)
        ));
    }
    assert_eq!(engine.stack_objects().len(), 1);
    engine
}

fn payload(engine: &MagicEngine, id: vizier_core::ObjectId) -> &StackAbilityState {
    let ObjectRole::StackAbility(ability) = &engine.state.active_object(id).unwrap().role else {
        panic!("stack ability")
    };
    ability
}

fn recipient_root(engine: &MagicEngine, viewer: PlayerId) -> MagicEngine {
    let graph = engine.semantic_reference_graph(viewer).unwrap();
    let mut hypothesis = SemanticRootHypothesis {
        rights: engine.recipient_hidden_rights(viewer).unwrap(),
        ..SemanticRootHypothesis::default()
    };
    for player in [PlayerId(1), PlayerId(2)] {
        hypothesis.libraries.insert(player, vec![]);
        hypothesis.hands.insert(player, vec![]);
        hypothesis.outside_game.insert(player, vec![]);
    }
    let (root, _bindings) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([99; 16]),
        [100; 32],
        engine.pack.clone(),
        &graph,
        &hypothesis,
    )
    .expect("copied ability recipient root");
    assert_eq!(root.semantic_reference_graph(viewer).unwrap(), graph);
    HypotheticalPosition::from_engine(root.clone())
        .into_semantic_position()
        .expect("distinct trigger occurrence handles");
    root
}

#[test]
fn copied_abilities_preserve_choices_and_resolve_in_restored_and_recipient_roots() {
    for triggered in [false, true] {
        let source = fixture(triggered);
        let original = source.serialization_record();
        let ability = source.stack_objects()[0];
        let before = payload(&source, ability);
        let mut draft = source.begin_position_edit().unwrap();
        draft
            .apply(
                0,
                &[PositionEdit::CopyStackAbility {
                    object: ability,
                    controller: PlayerId(2),
                }],
            )
            .unwrap();
        let copied = *draft.engine().stack_objects().last().unwrap();
        let after = payload(draft.engine(), copied);
        assert!(after.is_copy);
        assert!(!before.is_copy);
        assert_ne!(after.instance, before.instance);
        assert_eq!(after.controller, PlayerId(2));
        assert_eq!(after.source, before.source);
        assert_eq!(after.choices, before.choices);
        assert_eq!(after.captured, before.captured);
        assert_eq!(after.payment, before.payment);
        assert_eq!(after.activation_cost, before.activation_cost);
        assert_eq!(
            draft.engine().active_game().rules_history,
            source.active_game().rules_history
        );
        if triggered {
            assert!(!before.captured.is_empty(), "real entry event capture");
            assert_ne!(after.kind, before.kind);
            assert!(matches!(after.kind, StackAbilityKind::Triggered { .. }));
            assert_eq!(
                draft.engine().state.next_trigger.0,
                source.state.next_trigger.0 + 1
            );
        }
        let fork = draft.fork(1, MatchId([102; 16])).unwrap();
        let restored =
            MagicEngine::from_serialization_record(fork.pack.clone(), fork.serialization_record())
                .unwrap();
        let mut games = vec![
            fork.clone(),
            restored,
            recipient_root(&fork, PlayerId(1)),
            recipient_root(&fork, PlayerId(2)),
        ];
        for game in &mut games {
            for _ in 0..4 {
                pass(game);
            }
            assert!(game.stack_objects().is_empty());
            assert_eq!(
                game.player(PlayerId(1)).unwrap().life,
                (if triggered { 23_i64 } else { 18 }).into()
            );
            assert_eq!(
                game.player(PlayerId(2)).unwrap().life,
                (if triggered { 23_i64 } else { 20 }).into()
            );
        }
        assert_eq!(games[0].state, games[1].state);
        assert_eq!(
            MagicEngine::production_replay(games[0].initial_state().clone(), games[0].batches())
                .unwrap(),
            games[0].state
        );
        assert_eq!(source.serialization_record(), original);
    }
}

#[test]
fn copied_ability_survives_departed_source_and_original_removal() {
    for triggered in [false, true] {
        let source = fixture(triggered);
        let ability = source.stack_objects()[0];
        let permanent = source.objects_in(source.location(ZoneKind::Battlefield, None))[0];
        let mut draft = source.begin_position_edit().unwrap();
        draft
            .apply(
                0,
                &[
                    PositionEdit::Remove { object: permanent },
                    PositionEdit::CopyStackAbility {
                        object: ability,
                        controller: PlayerId(2),
                    },
                    PositionEdit::RemoveStack { object: ability },
                ],
            )
            .unwrap();
        let first = draft.engine().stack_objects()[0];
        assert!(matches!(
            payload(draft.engine(), first).source,
            ObjectReference::LastKnown(_)
        ));
        draft
            .apply(
                1,
                &[PositionEdit::CopyStackAbility {
                    object: first,
                    controller: PlayerId(2),
                }],
            )
            .unwrap();
        let mut fork = draft.fork(2, MatchId([104; 16])).unwrap();
        for _ in 0..4 {
            pass(&mut fork);
        }
        assert!(fork.stack_objects().is_empty());
        assert_eq!(
            fork.player(PlayerId(1)).unwrap().life,
            (if triggered { 20_i64 } else { 18 }).into()
        );
        assert_eq!(
            fork.player(PlayerId(2)).unwrap().life,
            (if triggered { 26_i64 } else { 20 }).into()
        );
    }
}

#[test]
fn copied_ability_refuses_nonstack_objects_and_invalid_players_atomically() {
    let source = fixture(false);
    let ability = source.stack_objects()[0];
    let permanent = source.objects_in(source.location(ZoneKind::Battlefield, None))[0];
    let mut draft = source.begin_position_edit().unwrap();
    let before = draft.engine().serialization_record();
    for (object, controller, expected) in [
        (permanent, PlayerId(1), PositionEditError::InvalidStack),
        (ability, PlayerId(3), PositionEditError::MissingPlayer),
    ] {
        assert_eq!(
            draft.apply(
                0,
                &[
                    PositionEdit::CopyStackAbility {
                        object: ability,
                        controller: PlayerId(1)
                    },
                    PositionEdit::CopyStackAbility { object, controller },
                ]
            ),
            Err(expected)
        );
        assert_eq!(draft.revision(), 0);
        assert_eq!(draft.engine().serialization_record(), before);
    }
}

#[test]
fn copied_ability_identity_allocation_is_reversible_and_copy_fact_is_hashed() {
    use crate::state::VisibilityScope;
    use crate::state::{
        CauseRef, CommittedEvent, EventProvenance, EventTransaction, MagicEventKind,
        RegionPlacement, RuleTag, RulesSource,
    };
    let source = fixture(true);
    let mut draft = source.begin_position_edit().unwrap();
    draft
        .apply(
            0,
            &[PositionEdit::CopyStackAbility {
                object: source.stack_objects()[0],
                controller: PlayerId(2),
            }],
        )
        .unwrap();
    let id = *draft.engine().stack_objects().last().unwrap();
    let copied = draft.engine().state.active_object(id).unwrap().clone();
    let mut altered = draft.engine().state.clone();
    let ObjectRole::StackAbility(ability) = &mut altered.objects_mut().get_mut(id).unwrap().role
    else {
        panic!("ability")
    };
    ability.is_copy = false;
    assert_ne!(
        altered.canonical_hash(),
        draft.engine().state.canonical_hash()
    );
    assert_ne!(altered.rules_key(), draft.engine().state.rules_key());
    let mut state = source.state.clone();
    let event = CommittedEvent {
        sequence: state.next_event,
        provenance: EventProvenance {
            source: RulesSource::Rule(RuleTag(1)),
            cause: CauseRef::Rule(RuleTag(1)),
            parent: None,
            transaction: state.next_transaction,
        },
        visibility: VisibilityScope::Public,
        kind: MagicEventKind::ObjectCreated {
            object: Box::new(copied),
            placement: RegionPlacement::Top,
        },
    };
    {
        let mut transaction = EventTransaction::new(&mut state, 32);
        transaction.stage(&event).unwrap();
        assert_eq!(
            transaction.state().next_trigger.0,
            source.state.next_trigger.0 + 1
        );
        assert_eq!(
            transaction
                .state()
                .active_instance()
                .flows
                .iter()
                .next()
                .unwrap()
                .1
                .pending_triggers,
            source.active_flow().pending_triggers
        );
        // Reusing the same occurrence is refused, and dropping the transaction
        // must restore both the object arena and the trigger allocator.
        let mut duplicate = event.clone();
        duplicate.sequence = transaction.state().next_event;
        assert!(transaction.stage(&duplicate).is_err());
    }
    assert_eq!(state, source.state);
    assert_eq!(state.canonical_hash(), source.state.canonical_hash());
}

#[test]
fn copied_ability_does_not_record_its_original_tap_cost_again() {
    let source = counted_tap_fixture();
    let mut draft = source.begin_position_edit().unwrap();
    draft
        .apply(
            0,
            &[PositionEdit::CopyStackAbility {
                object: source.stack_objects()[0],
                controller: PlayerId(2),
            }],
        )
        .unwrap();
    let id = *draft.engine().stack_objects().last().unwrap();
    let object = draft.engine().state.active_object(id).unwrap().clone();
    let mut event = crate::state::MagicEventKind::ObjectCreated {
        object: Box::new(object),
        placement: crate::state::RegionPlacement::Top,
    };
    let observations = |event: &crate::state::MagicEventKind| {
        crate::game::turn_history::observations(
            &draft.engine().state,
            &source.pack,
            &source.characteristic_rules,
            event,
        )
        .unwrap()
    };
    assert!(observations(&event).is_empty());
    let crate::state::MagicEventKind::ObjectCreated { object, .. } = &mut event else {
        unreachable!()
    };
    let ObjectRole::StackAbility(ability) = &mut object.role else {
        panic!("ability")
    };
    ability.is_copy = false;
    assert!(
        !observations(&event).is_empty(),
        "an actual activation records the tap cost"
    );
}

fn counted_tap_fixture() -> MagicEngine {
    let pack = CardPack::from_json_lines(concat!(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000006930","name":"Copy Tap Owner","layout":"normal","type_line":"Enchantment","oracle_text":"{0}, Tap two untapped white creatures you control: You gain 3 life."}"#, "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000006931","name":"Copy Tap Body","layout":"normal","mana_cost":"{W}","type_line":"Creature","power":"1","toughness":"1","oracle_text":""}"#,
    )).unwrap();
    let owner = pack.id_for_name("Copy Tap Owner").unwrap();
    let body = pack.id_for_name("Copy Tap Body").unwrap();
    let cards = [owner, body, body]
        .into_iter()
        .map(|definition| PuzzleCard {
            definition,
            owner: PlayerId(1),
            zone: ZoneKind::Battlefield,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let mut engine = MagicEngine::new_puzzle(
        MatchId([105; 16]),
        [106; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let battlefield = engine.objects_in(engine.location(ZoneKind::Battlefield, None));
    let source = *battlefield
        .iter()
        .find(|id| engine.card_definition(**id) == Some(owner))
        .unwrap();
    let sacrifices = battlefield
        .iter()
        .copied()
        .filter(|id| *id != source)
        .collect();
    let command = meta(&engine);
    let outcome = engine.submit(
        command,
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
    );
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("{outcome:?}")
    };
    let outcome = engine.submit(
        command,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: crate::ManaPaymentChoice::Pay(crate::PaymentSelection {
                sacrifices,
                ..Default::default()
            }),
        },
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    engine
}
