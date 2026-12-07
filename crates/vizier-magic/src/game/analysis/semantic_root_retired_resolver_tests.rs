//! A departed resolving ability stays an ability, without a card successor.
use super::{choice_futures::every_answer, projected_view, truth};
use crate::game::semantic_setup::SemanticSetup;
use crate::game::test_support::Driver;
use crate::state::{
    DamageState, MagicEventKind, ObjectRole, PermanentState, PhaseKind, PlayerTopology,
    RegionPlacement, SeatId, StepKind, Timestamp, TopologyDescriptor, TurnId, ZoneChangeRequest,
    ZoneKind,
};
use crate::{
    CardPack, MagicCommand, MagicEngine, MagicOutcome, SemanticAbilityHandle,
    SemanticPendingSubject, SemanticResolvingReference, SemanticTargetChoicePurpose, Target,
};
use std::sync::OnceLock;
use vizier_core::{MatchId, PlayerId};

const PLAYERS: [PlayerId; 4] = [PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)];

fn pending(twin: bool) -> (MagicEngine, Driver) {
    static PACK: OnceLock<CardPack> = OnceLock::new();
    let pack = PACK
        .get_or_init(|| {
            let source = std::fs::read_to_string(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../fixtures/cards/player-view-retired-resolver.jsonl"
            ))
            .unwrap();
            CardPack::from_json_lines(&source).unwrap()
        })
        .clone();
    let mut topology = TopologyDescriptor::standard_two_player([PLAYERS[0], PLAYERS[1]], 20.into());
    topology.players = PLAYERS
        .iter()
        .enumerate()
        .map(|(index, player)| PlayerTopology {
            player: *player,
            seat: SeatId(u32::try_from(index).unwrap()),
            starting_life: 20.into(),
        })
        .collect();
    let shape = pack.id_for_name("Shapeshifter").unwrap();
    let decks = PLAYERS
        .iter()
        .map(|player| {
            let hidden = pack
                .id_for_name(if twin && *player != PLAYERS[2] {
                    "Island"
                } else {
                    "Forest"
                })
                .unwrap();
            let mut cards = vec![hidden; 8];
            if *player == PLAYERS[0] {
                cards.push(shape);
            }
            (*player, cards)
        })
        .collect();
    let engine =
        MagicEngine::new_with_topology(MatchId([246; 16]), [247; 32], pack, &topology, decks, 0)
            .unwrap();
    let mut setup = SemanticSetup::new(engine).unwrap();
    let engine = setup.engine();
    let source = engine
        .objects_in(engine.location(ZoneKind::Library, Some(PLAYERS[0])))
        .iter()
        .copied()
        .find(|object| engine.card_definition(*object) == Some(shape))
        .unwrap();
    let timestamp = engine.state.next_timestamp;
    let role = ObjectRole::Permanent(PermanentState {
        base_controller: PLAYERS[1],
        controlled_since: Timestamp(0),
        tapped: false,
        tap_state_epoch: timestamp,
        phased_out: false,
        damage: DamageState {
            marked: 0.into(),
            deathtouch_sources: Vec::new(),
            last_marked_at: None,
        },
        battlefield_timestamp: timestamp,
        last_declared_attacker_turn: None,
    });
    let mut moves = vec![ZoneChangeRequest::move_to(
        source,
        engine.state.active_game_id(),
        engine.location(ZoneKind::Battlefield, None),
        RegionPlacement::Top,
        role,
    )];
    for player in PLAYERS {
        let card = engine
            .objects_in(engine.location(ZoneKind::Library, Some(player)))
            .iter()
            .copied()
            .find(|object| *object != source)
            .unwrap();
        moves.push(ZoneChangeRequest::move_to(
            card,
            engine.state.active_game_id(),
            engine.location(ZoneKind::Hand, Some(player)),
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        ));
    }
    let batch = engine.zone_batch(&moves).unwrap();
    let before = engine.active_flow().turn.clone();
    let mut after = before.clone();
    after.turn = TurnId(2);
    after.ordinal = 2;
    after.step_ordinal += 1;
    after.phase = PhaseKind::Ending;
    after.step = Some(StepKind::End);
    setup
        .stage(vec![
            MagicEventKind::ZoneChanged(batch),
            MagicEventKind::TurnChanged {
                game: setup.engine().state.active_game_id(),
                flow: setup.engine().active_flow_id(),
                before,
                after,
            },
        ])
        .unwrap();
    let mut engine = setup.finish().unwrap();
    let mut driver = Driver::new();
    for _ in 0..16 {
        let outcome = driver.pass_holder(&mut engine);
        if matches!(outcome, MagicOutcome::SuspendedVariables(_)) {
            assert_eq!(
                engine.pending_variable_decision().unwrap().player,
                PLAYERS[1]
            );
            driver.checkpoint(&engine);
            driver.commit(&mut engine, PLAYERS[1], MagicCommand::Concede);
            driver.checkpoint(&engine);
            engine.validate_in_flight().unwrap();
            return (engine, driver);
        }
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    }
    panic!("number choice not reached");
}

#[test]
fn retired_ability_roots_preserve_replacement_choosers_and_every_number_future() {
    let (engine, _) = pending(false);
    let graph = projected_view(&engine, PLAYERS[2])
        .recipient()
        .graph()
        .clone();
    let Some(SemanticResolvingReference::Ability(handle)) = graph.resolving else {
        panic!("retired resolver: {:?}", graph.resolving);
    };
    assert_eq!(graph.ability_snapshots.len(), 1);
    assert_eq!(graph.ability_snapshots[0].handle, handle);
    let choice = graph.pending_targets.as_ref().unwrap();
    assert_eq!(
        choice.subject,
        SemanticPendingSubject::RetainedResolutionAbility(handle)
    );
    assert_eq!(
        choice.purpose,
        SemanticTargetChoicePurpose::ResolutionNumber
    );
    for answered in every_answer(&engine, PLAYERS[2], 3) {
        let chooser = answered.pending_variable_decision().unwrap().player;
        let graph = projected_view(&answered, chooser)
            .recipient()
            .graph()
            .clone();
        assert_eq!(
            graph.pending_variables.as_ref().unwrap().subject,
            SemanticPendingSubject::RetainedResolutionAbility(handle)
        );
        for finished in every_answer(&answered, chooser, 9) {
            assert!(finished.in_flight.is_none());
            assert!(finished.active_flow().stack.resolving.is_none());
            assert!(finished.stack_objects().is_empty());
        }
    }
}

#[test]
fn retired_ability_roots_keep_a_second_departure_and_reject_foreign_subjects() {
    let (mut engine, mut driver) = pending(false);
    driver.next_command = engine.in_flight.as_ref().unwrap().meta.command_id.0;
    let target = engine.pending_target_decision().unwrap();
    let outcome = driver.submit(
        &mut engine,
        PLAYERS[2],
        target.choose_single(Target::Player(PLAYERS[3])).unwrap(),
        String::new(),
    );
    assert!(
        matches!(outcome, MagicOutcome::SuspendedVariables(_)),
        "{outcome:?}"
    );
    driver.checkpoint(&engine);
    driver.next_command += 1;
    driver.commit(&mut engine, PLAYERS[3], MagicCommand::Concede);
    driver.checkpoint(&engine);
    every_answer(&engine, PLAYERS[2], 2);
    let graph = projected_view(&engine, PLAYERS[2])
        .recipient()
        .graph()
        .clone();
    for mutation in 0..6 {
        let mut forged = graph.clone();
        let pending = forged.pending_targets.as_mut().unwrap();
        match mutation {
            0 => forged.resolving = None,
            1 => {
                forged.resolving = Some(SemanticResolvingReference::Ability(
                    SemanticAbilityHandle(u64::MAX),
                ));
            }
            2 => forged.ability_snapshots.clear(),
            3 => {
                pending.subject = SemanticPendingSubject::RetainedResolutionAbility(
                    SemanticAbilityHandle(u64::MAX),
                );
            }
            4 => {
                pending.subject =
                    SemanticPendingSubject::ResolutionAbility(crate::AnalysisHandle(1));
            }
            5 => pending.decision_player = PLAYERS[1],
            _ => unreachable!(),
        }
        assert!(
            MagicEngine::from_semantic_graph(
                MatchId([248; 16]),
                [249; 32],
                engine.pack.clone(),
                &forged,
                &truth(&engine, &graph)
            )
            .is_err(),
            "forgery {mutation}"
        );
    }
}

#[test]
fn retired_ability_roots_keep_other_hands_libraries_and_outside_cards_private() {
    let (first, _) = pending(false);
    let (second, _) = pending(true);
    for viewer in [PLAYERS[0], PLAYERS[2], PLAYERS[3]] {
        // C's own cards are fixed. Other seats' inventories remain hypothesis inputs.
        if viewer == PLAYERS[2] {
            assert_eq!(
                projected_view(&first, viewer).recipient(),
                projected_view(&second, viewer).recipient()
            );
        }
        let graph = projected_view(&first, viewer).recipient().graph().clone();
        if viewer != PLAYERS[2] {
            assert!(graph.pending_targets.is_none());
        }
        assert!(matches!(
            graph.resolving,
            Some(SemanticResolvingReference::Ability(_))
        ));
    }
}
