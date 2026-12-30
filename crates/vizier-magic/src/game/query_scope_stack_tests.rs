use super::*;
use crate::game::{evaluator::ProgramEffect, resolution_discard, triggers};
use crate::state::{MagicEventKind, StackAbilityKind, StackAbilityState, StackChoices, TypedValue};

const DEVICES: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000960","name":"Scope Upkeep Device","layout":"normal","mana_cost":"{2}","type_line":"Artifact Creature — Construct","oracle_text":"At the beginning of each player's upkeep, this artifact deals 1 damage to that player.\n{T}, Sacrifice a creature: You gain life equal to the sacrificed creature's toughness.","power":"1","toughness":"3"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000961","name":"Scope Discard Device","layout":"normal","mana_cost":"{7}","type_line":"Artifact Creature — Juggernaut","oracle_text":"At the beginning of your upkeep, this creature deals 3 damage to you unless you discard a card. If it deals damage to you this way, tap it.","power":"5","toughness":"5"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000962","name":"Scope Land Demon","layout":"normal","mana_cost":"{3}{B}{B}{B}","type_line":"Creature — Demon","oracle_text":"{T}: Destroy target land.\nAt the beginning of your upkeep, unless you pay {B}{B}{B}, tap this creature and sacrifice a land of an opponent's choice.","power":"5","toughness":"5"}"#,
);

const INTEGER: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000000965","name":"Scope Integer Construct","layout":"normal","mana_cost":"{0}","type_line":"Artifact Creature — Shapeshifter","oracle_text":"As this creature enters, choose a number between 0 and 7.\nAt the beginning of your upkeep, you may choose a number between 0 and 7.\nScope Integer Construct's power is equal to the last chosen number and its toughness is equal to 7 minus that number.","power":"*","toughness":"7-*"}"#;

#[test]
fn resolution_number_metadata_rejects_parent_and_stale_stack_subjects() {
    let mut board = board_from_source(INTEGER, 965);
    let [parent, child] = stack_objects(&mut board);
    let engine = &board.engine;
    let choice = engine
        .resolution_stored_integer_choice(child)
        .unwrap()
        .unwrap();
    assert_eq!(
        (choice.minimum, choice.maximum, choice.optional),
        (0, 7, true)
    );
    assert!(engine.resolution_effect_variable(child).unwrap().is_some());
    assert!(engine.resolution_choice_source_matches(child, board.sources[1]));
    assert!(!engine.resolution_choice_source_matches(child, board.sources[0]));
    for foreign in [
        parent,
        ObjectId::from_parts(child.slot, child.generation + 1),
    ] {
        assert_eq!(
            engine.resolution_stored_integer_choice(foreign).unwrap(),
            None
        );
        assert_eq!(engine.resolution_effect_variable(foreign).unwrap(), None);
        assert!(!engine.resolution_choice_source_matches(foreign, board.sources[1]));
        assert!(!engine.resolution_choice_source_matches(foreign, foreign));
    }
}

pub(super) struct Board {
    pub(super) engine: MagicEngine,
    pub(super) parent: FlowAddress,
    pub(super) sources: [ObjectId; 2],
    lands: [ObjectId; 2],
    hands: [ObjectId; 2],
}

fn board(suffix: u16) -> Board {
    board_from_source(DEVICES, suffix)
}

pub(super) fn board_from_source(cards: &str, suffix: u16) -> Board {
    let pack = CardPack::from_json_lines(&format!("{CARDS}\n{SCOPE_CARDS}\n{cards}")).unwrap();
    let source = pack
        .id_for_oracle(&format!("00000000-0000-4000-8000-{suffix:012}"))
        .unwrap();
    let land = pack.id_for_oracle(FOREST).unwrap();
    let soldier = pack.id_for_oracle(SOLDIER).unwrap();
    let deck = vec![source, source, land, land, soldier, soldier];
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"stack-scope-0001"),
        [31; 32],
        pack,
        [(PlayerId(1), deck.clone()), (PlayerId(2), deck)],
        6,
    )
    .unwrap();
    let parent = engine.state.active_flow_address();
    let ids = |definition| {
        engine
            .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))
            .iter()
            .copied()
            .filter(|id| engine.card_definition(*id) == Some(definition))
            .collect::<Vec<_>>()
    };
    let sources = ids(source);
    let lands = ids(land);
    let hands = ids(soldier);
    let parent_source = move_card(&mut engine, sources[0], ZoneKind::Battlefield);
    let parent_land = move_card(&mut engine, lands[0], ZoneKind::Battlefield);
    select_child(&mut engine);
    let child_source = move_card(&mut engine, sources[1], ZoneKind::Battlefield);
    let child_land = move_card(&mut engine, lands[1], ZoneKind::Battlefield);
    let held = move_card(&mut engine, hands[1], ZoneKind::Hand);
    Board {
        engine,
        parent,
        sources: [parent_source, child_source],
        lands: [parent_land, child_land],
        hands: [hands[0], held],
    }
}

pub(super) fn stack_objects(board: &mut Board) -> [ObjectId; 2] {
    let engine = &mut board.engine;
    let child = engine.state.active_flow_address();
    let observations = [(board.parent, board.sources[0]), (child, board.sources[1])]
        .map(|(address, source)| {
            let query = RulesQuery::for_engine_flow(engine, address).unwrap();
            let definition = query.card_definition(source).unwrap();
            let ability = engine
                .pack
                .abilities(definition)
                .into_iter()
                .find(|ability| ability.trigger.is_some())
                .unwrap()
                .clone();
            triggers::ObservedTrigger {
                address,
                ability,
                source: ObjectReference::Live(source),
                controller: PlayerId(1),
                caused_by: engine.state.next_event,
                captured: vec![TypedValue::Player(PlayerId(1))],
            }
        })
        .to_vec();
    let events = triggers::enqueue_triggers(&engine.state, observations).unwrap();
    committed(&engine.commit(
        meta(engine, PlayerId(1), 10),
        RulesSource::Rule(RuleTag(998)),
        events,
    ));
    // The ordinary boundary places the child trigger; the parent is suspended.
    // Materialize its queued ability for explicit parent-query tests only.
    let child_stack = engine.objects_in(engine.location(ZoneKind::Stack, None));
    assert_eq!(child_stack.len(), 1);
    let ids = [
        engine.state.objects().next_ids(1).unwrap()[0],
        child_stack[0],
    ];
    let query = RulesQuery::for_engine_flow(engine, board.parent).unwrap();
    let before = &query.active_flow().pending_triggers;
    assert_eq!(before.len(), 1);
    let mut object =
        triggers::trigger_object(&engine.state, engine.rules_query(), ids[0], &before[0]);
    object.game = board.parent.game;
    object.location = query.location(ZoneKind::Stack, None);
    let events = vec![
        MagicEventKind::PendingTriggersChanged {
            game: board.parent.game,
            flow: board.parent.flow,
            before: before.clone(),
            after: std::collections::VecDeque::new(),
        },
        MagicEventKind::ObjectCreated {
            object: Box::new(object),
            placement: RegionPlacement::Top,
        },
    ];
    committed(&engine.commit(
        meta(engine, PlayerId(1), 11),
        RulesSource::Rule(RuleTag(998)),
        events,
    ));
    assert_eq!(
        MagicEngine::production_replay(engine.initial_state().clone(), engine.batches()).unwrap(),
        engine.state
    );
    ids
}

pub(super) fn ability(query: RulesQuery<'_>, object: ObjectId) -> StackAbilityState {
    let ObjectRole::StackAbility(ability) = &query.object(object).unwrap().role else {
        panic!("stack ability");
    };
    ability.as_ref().clone()
}

fn effects(
    query: RulesQuery<'_>,
    ability: &StackAbilityState,
) -> Result<Vec<ProgramEffect>, crate::EngineFault> {
    let definition = query.pack.catalog().ability(ability.definition).unwrap();
    triggers::conditional_stack_effects(
        query,
        ability,
        definition,
        true,
        None,
        &StackChoices::default(),
    )
}

fn activated(query: RulesQuery<'_>, ability: &StackAbilityState) -> StackAbilityState {
    let definition = query
        .card_definition(query.reference_object(&ability.source).unwrap().id)
        .unwrap();
    let definition = query
        .pack
        .abilities(definition)
        .into_iter()
        .find(|definition| definition.activation.is_some())
        .unwrap();
    StackAbilityState {
        kind: StackAbilityKind::Activated,
        definition: definition.id,
        program: definition.programs.resolution.unwrap(),
        captured: Vec::new(),
        ..ability.clone()
    }
}

#[test]
fn stack_parameters_reject_foreign_sources_and_captured_information() {
    let mut board = board(960);
    let stack = stack_objects(&mut board);
    let Board {
        mut engine,
        parent,
        sources,
        hands,
        ..
    } = board;
    move_card(&mut engine, hands[1], ZoneKind::Graveyard);
    let child_known = known_id(&engine, hands[1]);
    let parent_known = engine
        .state
        .last_known
        .iter()
        .find_map(|(id, known)| (known.game == parent.game).then_some(id))
        .unwrap();
    for (query, object, own_source, foreign_source, foreign_known) in [
        (
            RulesQuery::for_engine_flow(&engine, parent).unwrap(),
            stack[0],
            sources[0],
            sources[1],
            child_known,
        ),
        (
            engine.rules_query(),
            stack[1],
            sources[1],
            sources[0],
            parent_known,
        ),
    ] {
        let original = ability(query, object);
        assert!(matches!(
            effects(query, &original).unwrap().as_slice(),
            [ProgramEffect::Damage {
                target: TargetRef::Player(PlayerId(1)),
                amount: 1
            }]
        ));
        let activated = activated(query, &original);
        for variant in [&original, &activated] {
            for reference in [
                ObjectReference::Live(foreign_source),
                ObjectReference::LastKnown(foreign_known),
                ObjectReference::Live(ObjectId::from_parts(
                    own_source.slot,
                    own_source.generation + 1,
                )),
            ] {
                let mut modified = variant.clone();
                modified.source = reference.clone();
                assert!(effects(query, &modified).unwrap_or_default().is_empty());
                modified.source = ObjectReference::Live(own_source);
                if matches!(variant.kind, StackAbilityKind::Activated) {
                    modified.captured = vec![TypedValue::Object(reference)];
                    assert!(effects(query, &modified).is_err());
                }
            }
        }
        let mut invalid_player = original;
        invalid_player.captured = vec![TypedValue::Player(PlayerId(99))];
        assert!(effects(query, &invalid_player).is_err());
    }
}

#[test]
fn phased_stack_source_uses_its_own_last_available_information() {
    let mut board = board(960);
    let stack = stack_objects(&mut board);
    let Board {
        mut engine,
        parent,
        sources,
        ..
    } = board;
    let initial = engine.state.clone();
    reset_history(&mut engine);
    let events = crate::game::phasing::phase_out_mutations(&engine, &sources).unwrap();
    committed(&engine.commit(
        meta(&engine, PlayerId(1), 20),
        RulesSource::Rule(RuleTag(998)),
        events,
    ));
    for (query, object, source) in [
        (
            RulesQuery::for_engine_flow(&engine, parent).unwrap(),
            stack[0],
            sources[0],
        ),
        (engine.rules_query(), stack[1], sources[1]),
    ] {
        let known = query
            .information_reference(&ObjectReference::Live(source))
            .unwrap();
        assert!(matches!(known, ObjectReference::LastKnown(_)));
        let ObjectReference::LastKnown(id) = &known else {
            unreachable!()
        };
        assert_eq!(query.last_known(*id).unwrap().game, query.address().game);
        let mut activated = activated(query, &ability(query, object));
        activated.captured = vec![TypedValue::Object(ObjectReference::Live(source))];
        assert!(matches!(
            effects(query, &activated).unwrap().as_slice(),
            [ProgramEffect::LifeChange {
                player: PlayerId(1),
                amount: 3
            }]
        ));
    }
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).unwrap(),
        engine.state
    );
}

#[test]
fn discard_choices_reject_a_foreign_stack_object_or_selected_card() {
    let mut board = board(961);
    let stack = stack_objects(&mut board);
    let Board {
        engine,
        parent,
        hands,
        ..
    } = board;
    for (query, own, foreign, hand, foreign_hand) in [
        (
            RulesQuery::for_engine_flow(&engine, parent).unwrap(),
            stack[0],
            stack[1],
            hands[0],
            hands[1],
        ),
        (engine.rules_query(), stack[1], stack[0], hands[1], hands[0]),
    ] {
        assert_eq!(
            resolution_discard::current_candidates(query, own, &[]),
            Some(vec![hand])
        );
        assert_eq!(
            resolution_discard::current_candidates(query, foreign, &[]),
            None
        );
        assert_eq!(
            resolution_discard::current_candidates(query, own, &[foreign_hand]),
            None
        );
        assert_eq!(
            resolution_discard::current_candidates(query, own, &[hand]),
            None
        );
    }
}

#[test]
fn sacrifice_choices_keep_their_game_and_deciding_player() {
    let mut board = board(962);
    let stack = stack_objects(&mut board);
    let Board {
        mut engine,
        parent,
        sources,
        lands,
        ..
    } = board;
    let mut prefix = Vec::new();
    for (address, object, source) in [
        (parent, stack[0], sources[0]),
        (engine.state.active_flow_address(), stack[1], sources[1]),
    ] {
        let query = RulesQuery::for_engine_flow(&engine, address).unwrap();
        assert_eq!(query.current_resolution_opponent_choice(object), None);
        assert_eq!(
            query.current_resolution_sacrifice_candidates(object, PlayerId(2)),
            None
        );
        let ObjectRole::Permanent(before) = &query.object(source).unwrap().role else {
            panic!("upkeep source");
        };
        let mut after = before.clone();
        after.tapped = true;
        after.tap_state_epoch = engine.state.next_timestamp;
        prefix.push(MagicEventKind::StackResolvingChanged {
            game: address.game,
            flow: address.flow,
            before: None,
            after: Some(object),
            observed_start: None,
            observed_draw_floor: None,
            illegal_slots: Vec::new(),
        });
        prefix.push(MagicEventKind::PermanentChanged {
            object: source,
            before: before.clone(),
            after,
            tapped_by: None,
        });
    }
    committed(&engine.commit(
        meta(&engine, PlayerId(1), 12),
        RulesSource::Rule(RuleTag(998)),
        prefix,
    ));
    for (query, own, foreign, land) in [
        (
            RulesQuery::for_engine_flow(&engine, parent).unwrap(),
            stack[0],
            stack[1],
            lands[0],
        ),
        (engine.rules_query(), stack[1], stack[0], lands[1]),
    ] {
        assert_eq!(
            query.current_resolution_opponent_choice(own),
            Some((PlayerId(1), vec![PlayerId(2)]))
        );
        assert_eq!(query.current_resolution_opponent_choice(foreign), None);
        assert_eq!(
            query.current_resolution_sacrifice_candidates(own, PlayerId(2)),
            Some(vec![land])
        );
        assert_eq!(
            query.current_resolution_sacrifice_candidates(own, PlayerId(1)),
            None
        );
        assert_eq!(
            query.current_resolution_sacrifice_candidates(foreign, PlayerId(2)),
            None
        );
        let foreign_ability = ability(
            RulesQuery::for_engine_flow(
                &engine,
                if own == stack[0] {
                    engine.state.active_flow_address()
                } else {
                    parent
                },
            )
            .unwrap(),
            foreign,
        );
        let definition = query
            .pack
            .catalog()
            .ability(foreign_ability.definition)
            .unwrap();
        assert_eq!(
            query.resolution_sacrifice_candidates(
                &foreign_ability,
                definition.resolution_sacrifice.as_ref().unwrap()
            ),
            None
        );
    }
    let meta = meta(&engine, PlayerId(1), 30);
    let outcome =
        engine.suspend_resolution_for_object_choice(meta, stack[1], PlayerId(2), vec![lands[1]]);
    assert!(matches!(outcome, MagicOutcome::SuspendedObjectChoice(_)));
    assert_eq!(
        engine.current_resolution_sacrifice_candidates(stack[1]),
        Some(vec![lands[1]])
    );
    let address = engine.in_flight.as_ref().unwrap().address;
    engine.in_flight.as_mut().unwrap().address = parent;
    assert_eq!(
        engine.current_resolution_sacrifice_candidates(stack[1]),
        None
    );
    engine.in_flight.as_mut().unwrap().address = address;
    let ObjectRole::Permanent(permanent) =
        &mut engine.state.objects_mut().get_mut(lands[1]).unwrap().role
    else {
        panic!("land")
    };
    permanent.phased_out = true;
    assert_eq!(
        engine.current_resolution_sacrifice_candidates(stack[1]),
        Some(vec![])
    );
    assert_eq!(
        RulesQuery::for_engine_flow(&engine, parent)
            .unwrap()
            .current_resolution_sacrifice_candidates(stack[0], PlayerId(2)),
        Some(vec![lands[0]])
    );
}

#[test]
fn activation_mana_colors_are_scoped_to_the_resolving_payment() {
    use crate::game::evaluator::RuntimeQueries;
    use crate::state::{CostComponentId, ManaKind, Payment, PaymentRecord};
    use vizier_core::EventSeq;

    let mut board = board(960);
    let stack = stack_objects(&mut board);
    let child = board.engine.state.active_flow_address();
    let payment = |kinds: &[(ManaKind, i64)]| PaymentRecord {
        payments: kinds
            .iter()
            .map(|(kind, amount)| Payment {
                requirement: CostComponentId(0),
                source: RulesSource::Rule(RuleTag(0)),
                produced_by: EventSeq(0),
                amount: (*amount).into(),
                riders: Vec::new(),
                kind: *kind,
                snow: false,
                restrictions: Vec::new(),
            })
            .collect(),
    };
    for (id, paid) in [
        (
            stack[0],
            payment(&[
                (ManaKind::White, 1),
                (ManaKind::Blue, 1),
                (ManaKind::Black, 1),
            ]),
        ),
        (
            stack[1],
            payment(&[
                (ManaKind::Green, 2),
                (ManaKind::Green, 1),
                (ManaKind::Blue, 1),
                (ManaKind::Colorless, 3),
                (ManaKind::Red, 0),
            ]),
        ),
    ] {
        let ObjectRole::StackAbility(ability) =
            &mut board.engine.state.objects_mut().get_mut(id).unwrap().role
        else {
            panic!("stack ability");
        };
        ability.kind = StackAbilityKind::Activated;
        ability.payment = paid;
    }
    for (address, id) in [(board.parent, stack[0]), (child, stack[1])] {
        board
            .engine
            .state
            .instances
            .get_mut(address.game)
            .unwrap()
            .flows
            .get_mut(address.flow)
            .unwrap()
            .stack
            .resolving = Some(ObjectReference::Live(id));
    }
    assert_eq!(
        RulesQuery::for_engine_flow(&board.engine, board.parent)
            .unwrap()
            .activation_mana_colors_spent(),
        Some(3),
    );
    assert_eq!(
        board.engine.rules_query().activation_mana_colors_spent(),
        Some(2)
    );
    let explicit = payment(&[(ManaKind::Red, 2), (ManaKind::Colorless, 1)]);
    assert_eq!(
        board
            .engine
            .rules_query()
            .of_activation_paid_by(&explicit)
            .activation_mana_colors_spent(),
        Some(1),
    );
    let ObjectRole::StackAbility(ability) = &mut board
        .engine
        .state
        .objects_mut()
        .get_mut(stack[1])
        .unwrap()
        .role
    else {
        panic!("stack ability");
    };
    ability.payment = payment(&[(ManaKind::Colorless, 3)]);
    assert_eq!(
        board.engine.rules_query().activation_mana_colors_spent(),
        Some(0)
    );
    board
        .engine
        .state
        .instances
        .get_mut(child.game)
        .unwrap()
        .flows
        .get_mut(child.flow)
        .unwrap()
        .stack
        .resolving = None;
    assert_eq!(
        board.engine.rules_query().activation_mana_colors_spent(),
        None
    );
}
