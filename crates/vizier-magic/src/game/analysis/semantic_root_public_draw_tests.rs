//! Public declines pass the same revealed draw to the next production chooser.
use std::sync::OnceLock;

use super::{projected_view, truth};
use crate::game::analysis::AnalysisHandle;
use crate::game::analysis::simulation_actions::Context;
use crate::game::semantic_setup::SemanticSetup;
use crate::game::test_support::Driver;
use crate::state::{
    DamageState, MagicEventKind, ObjectRole, PermanentState, PlayerTopology, RegionPlacement,
    SeatId, TopologyDescriptor, ZoneChangeRequest, ZoneKind,
};
use crate::{CardPack, MagicEngine, MagicOutcome, SemanticReferenceGraph};
use vizier_core::{MatchId, PlayerId};

fn pending(count: usize, twin: bool) -> MagicEngine {
    pending_with_sources(count, twin, 1)
}

fn pending_with_sources(count: usize, twin: bool, sources: usize) -> MagicEngine {
    static PACK: OnceLock<CardPack> = OnceLock::new();
    let pack = PACK
        .get_or_init(|| {
            let source = std::fs::read_to_string(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../fixtures/cards/player-view-public-draw-denial.jsonl"
            ))
            .unwrap();
            CardPack::from_json_lines(&source).unwrap()
        })
        .clone();
    let ring = [PlayerId(30), PlayerId(5), PlayerId(90), PlayerId(2)];
    let mut topology = TopologyDescriptor::standard_two_player([ring[0], ring[1]], 20.into());
    topology.players = ring[..count]
        .iter()
        .zip([7, 2, 11, 6])
        .map(|(player, seat)| PlayerTopology {
            seat: SeatId(seat),
            player: *player,
            starting_life: 20.into(),
        })
        .collect();
    let forest = pack.id_for_name("Forest").unwrap();
    let hidden = pack
        .id_for_name(if twin { "Mountain" } else { "Forest" })
        .unwrap();
    let denial = pack.id_for_name("Public Draw Denial").unwrap();
    let decks = ring[..count]
        .iter()
        .map(|player| {
            let mut cards = vec![hidden; 8];
            cards.push(forest);
            if *player == ring[0] {
                cards.extend(std::iter::repeat_n(denial, sources));
            }
            (*player, cards)
        })
        .collect();
    let engine =
        MagicEngine::new_with_topology(MatchId([235; 16]), [236; 32], pack, &topology, decks, 0)
            .unwrap();
    let mut setup = SemanticSetup::new(engine).unwrap();
    for _ in 0..sources {
        place_denial(&mut setup, ring[0]);
    }
    let before = setup.engine().active_flow().turn.clone();
    let mut after = before.clone();
    after.turn = crate::state::TurnId(2);
    after.ordinal = 2;
    after.step_ordinal += 1;
    after.phase = crate::state::PhaseKind::Beginning;
    after.step = Some(crate::state::StepKind::Upkeep);
    setup
        .stage(vec![MagicEventKind::TurnChanged {
            game: setup.engine().state.active_game_id(),
            flow: setup.engine().active_flow_id(),
            before,
            after,
        }])
        .unwrap();
    let mut engine = setup.finish().unwrap();
    let mut driver = Driver::new();
    for _ in 0..count {
        match driver.pass_holder(&mut engine) {
            MagicOutcome::SuspendedReplacement(_) => return engine,
            MagicOutcome::Committed(_) => {}
            other @ (MagicOutcome::SuspendedValueChoice(_)
            | MagicOutcome::Rejected(_)
            | MagicOutcome::SuspendedVariables(_)
            | MagicOutcome::SuspendedModes(_)
            | MagicOutcome::Suspended(_)
            | MagicOutcome::SuspendedObjectChoice(_)
            | MagicOutcome::SuspendedTapState(_)
            | MagicOutcome::SuspendedBasicLandType(_)
            | MagicOutcome::SuspendedTextWord(_)
            | MagicOutcome::SuspendedManaAbility(_)
            | MagicOutcome::SuspendedDamageOrder(_)
            | MagicOutcome::SuspendedObjectGroup(_)
            | MagicOutcome::SuspendedProliferate(_)
            | MagicOutcome::SuspendedVenture(_)
            | MagicOutcome::SuspendedComponent(_)
            | MagicOutcome::SuspendedDiscardPlacement(_)
            | MagicOutcome::SuspendedPayment(_)
            | MagicOutcome::DecisionAborted
            | MagicOutcome::WorkYield(_)
            | MagicOutcome::Faulted(_)) => panic!("advance to revealed draw: {other:?}"),
        }
    }
    panic!("no revealed draw");
}

fn place_denial(setup: &mut SemanticSetup, player: PlayerId) {
    let engine = setup.engine();
    let definition = engine.pack.id_for_name("Public Draw Denial").unwrap();
    let object = engine
        .objects_in(engine.location(ZoneKind::Library, Some(player)))
        .iter()
        .copied()
        .find(|object| engine.card_definition(*object) == Some(definition))
        .unwrap();
    let timestamp = engine.state.next_timestamp;
    let request = ZoneChangeRequest::move_to(
        object,
        engine.state.active_game_id(),
        engine.location(ZoneKind::Battlefield, None),
        RegionPlacement::Top,
        ObjectRole::Permanent(PermanentState {
            base_controller: player,
            controlled_since: timestamp,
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
        }),
    );
    let batch = engine.zone_batch(&[request]).unwrap();
    setup
        .stage(vec![MagicEventKind::ZoneChanged(batch)])
        .unwrap();
}

fn answer(engine: &mut MagicEngine, pay: bool) -> MagicOutcome {
    answer_option(engine, u32::from(pay))
}

fn answer_option(engine: &mut MagicEngine, option: u32) -> MagicOutcome {
    let pending = engine.pending_replacement_decision().unwrap();
    let mut driver = Driver::new();
    driver.next_command = engine.in_flight.as_ref().unwrap().meta.command_id.0;
    driver.checkpoint(engine);
    driver.submit(
        engine,
        pending.player,
        pending.choose(option).unwrap(),
        String::new(),
    )
}

#[test]
fn selecting_a_public_replacement_reveals_the_card_before_the_first_payment() {
    let mut engine = pending_with_sources(2, false, 2);
    let drawing = engine.pending_replacement_decision().unwrap();
    assert_eq!(drawing.player, PlayerId(30));
    assert_eq!(drawing.options.len(), 2);
    let view = projected_view(&engine, drawing.player);
    let graph = view.recipient().graph();
    assert!(graph.revealed_draw.is_none());
    assert!(graph.prior_revealed_draws.is_empty());
    let mut root = complete(&engine, graph);

    assert!(matches!(
        answer_option(&mut engine, drawing.options[1].id),
        MagicOutcome::SuspendedReplacement(_)
    ));
    assert!(matches!(
        answer_option(&mut root, drawing.options[1].id),
        MagicOutcome::SuspendedReplacement(_)
    ));
    let payer = engine.pending_replacement_decision().unwrap();
    assert_eq!(payer.player, PlayerId(5));
    assert_eq!(payer.options[0].source, drawing.options[1].source);
    let view = projected_view(&engine, payer.player);
    assert!(view.recipient().graph().revealed_draw.is_some());
    assert_eq!(
        projected_view(&root, payer.player).recipient().graph(),
        view.recipient().graph()
    );
    assert_payment_root(&engine, payer.player);

    assert!(matches!(
        answer(&mut engine, false),
        MagicOutcome::SuspendedReplacement(_)
    ));
    let remaining = engine.pending_replacement_decision().unwrap();
    assert_eq!(remaining.player, payer.player);
    assert_eq!(remaining.options[0].source, drawing.options[0].source);
}

fn complete(engine: &MagicEngine, graph: &SemanticReferenceGraph) -> MagicEngine {
    let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([237; 16]),
        [238; 32],
        engine.pack.clone(),
        graph,
        &truth(engine, graph),
    )
    .unwrap_or_else(|error| {
        panic!(
            "complete viewer {:?} prior {}: {error:?}",
            graph.viewer,
            graph.pending_draw_replacement.as_ref().unwrap().prior.len()
        )
    });
    let (context, _) = Context::semantic_seed(&root, &bindings, graph.viewer).unwrap();
    assert_eq!(super::super::export(&root, &context).unwrap(), *graph);
    root
}

fn assert_payment_root(engine: &MagicEngine, viewer: PlayerId) {
    let player = projected_view(engine, viewer);
    let graph = player.recipient().graph();
    let facts = crate::RecipientPaymentFacts::from_view(
        engine.card_pack(),
        graph,
        player.recipient().knowledge(),
        player.recipient().rights(),
    )
    .unwrap();
    let (root, bindings) = MagicEngine::from_payment_facts_with_bindings(
        MatchId([237; 16]),
        [238; 32],
        engine.pack.clone(),
        graph,
        &facts,
    )
    .unwrap();
    root.validate_cost_query_regions().unwrap();
    let (context, _) = Context::semantic_seed(&root, &bindings, viewer).unwrap();
    assert_eq!(super::super::export(&root, &context).unwrap(), *graph);
}

#[test]
fn public_draw_declines_rebuild_multiplayer_roots_and_checkpoint_futures() {
    for count in [3, 4] {
        let mut engine = pending(count, false);
        for declines in 0..count - 1 {
            let viewer = engine.pending_replacement_decision().unwrap().player;
            let player = projected_view(&engine, viewer);
            let graph = player.recipient().graph();
            let choice = graph.pending_draw_replacement.as_ref().unwrap();
            assert_eq!(choice.prior.len(), declines);
            assert!(choice.prior.iter().all(|answer| answer.source.is_none()));
            let root = complete(&engine, graph);
            assert_payment_root(&engine, viewer);
            for pay in [false, true] {
                let mut native = engine.clone();
                let mut rebuilt = root.clone();
                let before = native.player(viewer).unwrap().life;
                let native_outcome = answer(&mut native, pay);
                let root_outcome = answer(&mut rebuilt, pay);
                assert_eq!(
                    std::mem::discriminant(&root_outcome),
                    std::mem::discriminant(&native_outcome)
                );
                assert_eq!(
                    projected_view(&rebuilt, viewer).recipient().graph(),
                    projected_view(&native, viewer).recipient().graph()
                );
                // A payment does not end the offers: each later player still
                // answers, and the life is paid after the last answer.
                while let Some(next) = native.pending_replacement_decision() {
                    assert_eq!(native.player(viewer).unwrap().life, before);
                    let player = projected_view(&native, next.player);
                    let graph = player.recipient().graph();
                    let choice = graph.pending_draw_replacement.as_ref().unwrap();
                    let paid = choice.prior.iter().filter(|prior| prior.source.is_some());
                    assert_eq!(paid.count(), usize::from(pay));
                    complete(&native, graph);
                    assert_payment_root(&native, next.player);
                    answer(&mut native, false);
                    answer(&mut rebuilt, false);
                    assert_eq!(
                        projected_view(&rebuilt, viewer).recipient().graph(),
                        projected_view(&native, viewer).recipient().graph()
                    );
                }
                assert_eq!(
                    native.player(viewer).unwrap().life.get(),
                    before.get() - if pay { 2 } else { 0 }
                );
            }
            answer(&mut engine, false);
        }
        assert!(engine.pending_replacement_decision().is_none());
    }
}

#[test]
fn public_draw_progress_hides_unrevealed_library_twins() {
    for count in [3, 4] {
        let mut engine = pending(count, false);
        let mut twin = pending(count, true);
        for _ in 0..count - 1 {
            let viewer = engine.pending_replacement_decision().unwrap().player;
            assert_eq!(
                projected_view(&engine, viewer),
                projected_view(&twin, viewer)
            );
            for &other in &engine.active_game().player_ring {
                if other != viewer {
                    assert!(
                        projected_view(&engine, other)
                            .recipient()
                            .graph()
                            .pending_draw_replacement
                            .is_none()
                    );
                }
            }
            answer(&mut engine, false);
            answer(&mut twin, false);
        }
    }
}

#[test]
fn public_draw_progress_refuses_forged_chooser_prefix_and_offer() {
    let mut engine = pending(4, false);
    answer(&mut engine, false);
    answer(&mut engine, false);
    let viewer = engine.pending_replacement_decision().unwrap().player;
    let player = projected_view(&engine, viewer);
    let graph = player.recipient().graph();
    for mutation in 0..6 {
        let mut invalid = graph.clone();
        let choice = invalid.pending_draw_replacement.as_mut().unwrap();
        match mutation {
            0 => {
                choice.prior.pop();
            }
            1 => choice.prior.push(choice.prior[0]),
            2 => choice.prior[0].source = Some(AnalysisHandle(u64::MAX)),
            3 => choice.prior[0].player = viewer,
            4 => choice.prior[0].occurrence = 1,
            5 => choice.decision_player = choice.draw_player,
            _ => unreachable!(),
        }
        assert!(
            MagicEngine::from_semantic_graph(
                MatchId([237; 16]),
                [238; 32],
                engine.pack.clone(),
                &invalid,
                &truth(&engine, graph),
            )
            .is_err(),
            "forgery {mutation}"
        );
    }
    let cursor = engine.in_flight.as_ref().unwrap();
    let crate::game::in_flight::InFlightStage::ReplacementChoice { proposal, options } =
        &cursor.stage
    else {
        panic!("draw offer");
    };
    let mut forged = options.clone();
    forged[0].source = None;
    assert_eq!(
        crate::game::skip_replacement::public_draw_replacement_chooser(
            &engine,
            proposal,
            &forged,
            &cursor.rule_replacement_selections,
        ),
        None
    );
}
