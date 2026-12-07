use super::*;
use crate::game::{
    controlled_play, in_flight::InFlightAction, library_search, library_top_reorder,
    ordered_zone_move,
};
use crate::state::SpellState;

const TUTOR: &str = "82004860-e589-4e38-8d61-8c0210e4ea39";
const SELECTION: &str = "57f90b30-bcb0-447e-8788-5c5ded187207";
const WORD: &str = "e8ad3a77-b293-4d69-b080-27ca9f95d443";
const RESTORATION: &str = "24a78116-d5e0-4e30-b192-d8bffe347a0c";
const ORNITHOPTER: &str = "a3a98bc9-caa0-49b7-951c-fe4e4f54e4ba";

struct Board {
    engine: MagicEngine,
    parent: FlowAddress,
    spells: [ObjectId; 2],
}

fn unlimited_mana(engine: &mut MagicEngine) {
    let game = engine.state.active_game_id();
    for player in engine
        .state
        .instances
        .get_mut(game)
        .unwrap()
        .players
        .values_mut()
    {
        player.unlimited_mana = true;
    }
    reset_history(engine);
}

fn cast(engine: &mut MagicEngine, oracle: &str, object: ObjectId) -> ObjectId {
    if oracle == TUTOR {
        submit(
            engine,
            PlayerId(1),
            &mut 10,
            MagicCommand::CastSpell { object },
        );
    } else if oracle == RESTORATION {
        cast_restoration(engine, object);
    } else {
        cast_target(
            engine,
            PlayerId(1),
            &mut 10,
            object,
            Target::Player(PlayerId(2)),
        );
    }
    *engine.stack_objects().last().unwrap()
}

fn cast_restoration(engine: &mut MagicEngine, object: ObjectId) {
    let player = PlayerId(1);
    let command_meta = meta(engine, player, 10);
    let MagicOutcome::Suspended(choice) =
        engine.submit(command_meta, MagicCommand::CastSpell { object })
    else {
        panic!("restoration targets");
    };
    let cards = engine.objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(2))));
    let groups = vec![
        TargetSelection {
            group_id: choice.groups[0].id,
            targets: vec![Target::Player(PlayerId(2))],
            divisions: Vec::new(),
        },
        TargetSelection {
            group_id: choice.groups[1].id,
            targets: cards.iter().copied().map(Target::Object).collect(),
            divisions: Vec::new(),
        },
    ];
    committed(&engine.submit(
        command_meta,
        MagicCommand::ChooseTargets {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            groups,
        },
    ));
}

fn board(oracle: &str) -> Board {
    let source = include_str!("../../../../fixtures/cards/unlimited-candidates.jsonl")
        .lines()
        .chain(include_str!("../../../../fixtures/cards/sets/ATQ/candidates.jsonl").lines())
        .filter(|line| {
            [TUTOR, SELECTION, WORD, FOREST, RESTORATION, ORNITHOPTER]
                .iter()
                .any(|id| line.contains(id))
        })
        .collect::<Vec<_>>()
        .join("\n");
    let pack = CardPack::from_json_lines(&source).unwrap();
    let spell = pack.id_for_oracle(oracle).unwrap();
    let (filler, source_zone) = if oracle == RESTORATION {
        (ORNITHOPTER, ZoneKind::Graveyard)
    } else {
        (FOREST, ZoneKind::Library)
    };
    let filler_definition = pack.id_for_oracle(filler).unwrap();
    let mut deck = vec![spell, spell];
    deck.extend([filler_definition; 7]);
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"library-scope-01"),
        [31; 32],
        pack,
        [(PlayerId(1), deck.clone()), (PlayerId(2), deck)],
        9,
    )
    .unwrap();
    unlimited_mana(&mut engine);
    for player in [PlayerId(1), PlayerId(2)] {
        for _ in 0..3 {
            let card = object_in(&engine, Some(player), ZoneKind::Hand, filler);
            move_card(&mut engine, card, source_zone);
        }
    }
    let card = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, oracle);
    let parent_spell = cast(&mut engine, oracle, card);
    let parent = engine.state.active_flow_address();
    let child_card = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, oracle);
    let mut transfers = Vec::new();
    for player in [PlayerId(1), PlayerId(2)] {
        transfers.extend(
            engine
                .objects_in(engine.location(ZoneKind::Hand, Some(player)))
                .iter()
                .copied()
                .filter(|id| engine.card_definition(*id) == Some(filler_definition))
                .enumerate()
                .map(|(index, id)| {
                    (
                        id,
                        if index < 3 {
                            source_zone
                        } else {
                            ZoneKind::Hand
                        },
                    )
                }),
        );
    }
    select_child(&mut engine);
    let child_card = move_card(&mut engine, child_card, ZoneKind::Hand);
    for (card, zone) in transfers {
        move_card(&mut engine, card, zone);
    }
    unlimited_mana(&mut engine);
    let child_spell = cast(&mut engine, oracle, child_card);
    Board {
        engine,
        parent,
        spells: [parent_spell, child_spell],
    }
}

fn candidates(query: RulesQuery<'_>, source: ObjectId, oracle: &str) -> Option<Vec<ObjectId>> {
    match oracle {
        TUTOR => library_search::current_candidates(query, source),
        SELECTION => library_top_reorder::current_candidates(query, source, &[]),
        WORD => controlled_play::current_candidates(query, source),
        RESTORATION => ordered_zone_move::current_candidates(query, source, &[]),
        _ => panic!("fixture action"),
    }
}

#[test]
fn library_and_controlled_hand_choices_use_only_their_source_game() {
    for oracle in [TUTOR, SELECTION, WORD, RESTORATION] {
        let Board {
            engine,
            parent,
            spells,
        } = board(oracle);
        for (query, own, foreign) in [
            (
                RulesQuery::for_engine_flow(&engine, parent).unwrap(),
                spells[0],
                spells[1],
            ),
            (engine.rules_query(), spells[1], spells[0]),
        ] {
            let (zone, player) = match oracle {
                TUTOR => (ZoneKind::Library, PlayerId(1)),
                SELECTION => (ZoneKind::Library, PlayerId(2)),
                WORD => (ZoneKind::Hand, PlayerId(2)),
                RESTORATION => (ZoneKind::Graveyard, PlayerId(2)),
                _ => unreachable!(),
            };
            let mut expected = query
                .objects_in(query.location(zone, Some(player)))
                .to_vec();
            let mut actual = candidates(query, own, oracle).unwrap();
            assert!(!actual.is_empty());
            actual.sort_unstable();
            expected.sort_unstable();
            assert_eq!(actual, expected);
            for rejected in [foreign, ObjectId::from_parts(own.slot, own.generation + 1)] {
                assert_eq!(candidates(query, rejected, oracle), None);
                assert_eq!(library_search::current_choice(query, rejected), None);
                assert_eq!(controlled_play::decision_player(query, rejected), None);
                assert_eq!(library_top_reorder::decision_player(query, rejected), None);
                assert_eq!(ordered_zone_move::decision_player(query, rejected), None);
                assert_eq!(
                    library_top_reorder::visible_region_objects(
                        query,
                        rejected,
                        query.location(ZoneKind::Library, Some(player)).region,
                    ),
                    None
                );
            }
        }
    }
}

fn spell(query: RulesQuery<'_>, source: ObjectId) -> SpellState {
    let ObjectRole::Spell(spell) = &query.object(source).unwrap().role else {
        panic!("spell")
    };
    spell.as_ref().clone()
}

#[test]
fn search_resume_rejects_parent_sources_and_cards_without_mutation() {
    crate::game::entry_search_tests::optional_entry_search_preserves_choices_views_and_replay();
    crate::game::library_search::tests::scheduled_search_keeps_three_choices_from_four_candidates();
    let Board {
        mut engine,
        parent,
        spells,
    } = board(TUTOR);
    let parent_card = library_search::current_candidates(
        RulesQuery::for_engine_flow(&engine, parent).unwrap(),
        spells[0],
    )
    .unwrap()[0];
    let child_card = library_search::current_candidates(&engine, spells[1]).unwrap()[0];
    let before = engine.serialization_record();
    for (source, selected) in [(spells[0], child_card), (spells[1], parent_card)] {
        let command_meta = meta(&engine, PlayerId(1), 11);
        assert!(matches!(
            library_search::finish_suspended(&mut engine, command_meta, source, selected,),
            MagicOutcome::Faulted(_)
        ));
        assert_eq!(engine.serialization_record(), before);
    }
    let command_meta = meta(&engine, PlayerId(1), 11);
    committed(&library_search::finish_suspended(
        &mut engine,
        command_meta,
        spells[1],
        child_card,
    ));
    assert_eq!(
        MagicEngine::production_replay(engine.initial_state().clone(), engine.batches()).unwrap(),
        engine.state
    );
    assert_eq!(
        engine.state.instances.get(parent.game),
        before.state.instances.get(parent.game)
    );
}

#[test]
fn reorder_resume_rejects_a_foreign_flow_even_with_current_objects() {
    crate::game::resolution_evaluation::return_precedes_surveil_and_subset_choices_resume_without_repeating_it();
    library_top_reorder::scry::tests::check_scry_choice_separates_bottom_selection_from_top_order();
    library_top_reorder::assert_surveil_choice_sequences();
    for (oracle, player) in [(SELECTION, PlayerId(1)), (RESTORATION, PlayerId(2))] {
        let Board {
            mut engine,
            parent,
            spells,
        } = board(oracle);
        let current = candidates(engine.rules_query(), spells[1], oracle).unwrap();
        let command_meta = meta(&engine, player, 11);
        let mut pending = InFlightAction::for_spell_resolution_object_choice(
            &engine.state,
            command_meta,
            spells[1],
            player,
            current.clone(),
        )
        .unwrap();
        let address = pending.address;
        pending.address = parent;
        let before = engine.serialization_record();
        let stale = pending.clone();
        assert!(matches!(
            resume_ordering(
                &mut engine,
                command_meta,
                spells[1],
                current[0],
                &mut pending,
                oracle,
            ),
            MagicOutcome::Faulted(crate::EngineFault::InvalidInFlightCursor)
        ));
        assert_eq!(pending, stale);
        assert_eq!(engine.serialization_record(), before);
        pending.address = address;
        assert!(matches!(
            resume_ordering(
                &mut engine,
                command_meta,
                spells[1],
                current[0],
                &mut pending,
                oracle,
            ),
            MagicOutcome::SuspendedObjectChoice(_)
        ));
    }
}

fn resume_ordering(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    source: ObjectId,
    selected: ObjectId,
    pending: &mut InFlightAction,
    oracle: &str,
) -> MagicOutcome {
    if oracle == SELECTION {
        library_top_reorder::finish_suspended(engine, meta, source, Some(selected), &[], pending)
    } else {
        ordered_zone_move::finish_suspended(engine, meta, source, selected, &[], pending)
    }
}

#[test]
fn controlled_resolution_authority_does_not_cross_games_or_cursor_addresses() {
    let Board {
        mut engine,
        parent,
        spells,
    } = board(SELECTION);
    let ids = engine.state.effects().next_ids(2).unwrap();
    let events = [parent, engine.state.active_flow_address()]
        .into_iter()
        .zip(spells)
        .zip(ids)
        .map(|((address, source), id)| {
            let query = RulesQuery::for_engine_flow(&engine, address).unwrap();
            let spell = spell(query, source);
            controlled_play::resolution_control_event(
                query,
                id,
                controlled_play::InstructionContext {
                    instruction_source: source,
                    controller: PlayerId(2),
                    player: PlayerId(1),
                    program: spell.program,
                },
                source,
                spell.program,
            )
        })
        .collect();
    committed(&engine.commit(
        meta(&engine, PlayerId(1), 11),
        RulesSource::Rule(RuleTag(998)),
        events,
    ));
    for (query, own, foreign) in [
        (
            RulesQuery::for_engine_flow(&engine, parent).unwrap(),
            spells[0],
            spells[1],
        ),
        (engine.rules_query(), spells[1], spells[0]),
    ] {
        assert_eq!(
            controlled_play::resolving_spell_authority(query, PlayerId(1), own),
            Some(PlayerId(2))
        );
        assert_eq!(
            controlled_play::resolving_spell_authority(query, PlayerId(1), foreign),
            None
        );
        assert_eq!(
            controlled_play::resolving_spell_authority(query, PlayerId(99), own),
            None
        );
    }
    let candidates = library_top_reorder::current_candidates(&engine, spells[1], &[]).unwrap();
    let mut pending = InFlightAction::for_spell_resolution_object_choice(
        &engine.state,
        meta(&engine, PlayerId(1), 12),
        spells[1],
        PlayerId(1),
        candidates,
    )
    .unwrap();
    engine.in_flight = Some(pending.clone());
    assert_eq!(
        controlled_play::decision_authority(&engine, PlayerId(1)),
        Some(PlayerId(2))
    );
    pending.address = parent;
    engine.in_flight = Some(pending);
    assert_eq!(
        controlled_play::decision_authority(&engine, PlayerId(1)),
        None
    );
    engine.in_flight = None;
    assert_eq!(
        MagicEngine::production_replay(engine.initial_state().clone(), engine.batches()).unwrap(),
        engine.state
    );
    MagicEngine::from_serialization_record(engine.pack.clone(), engine.serialization_record())
        .unwrap();
}
