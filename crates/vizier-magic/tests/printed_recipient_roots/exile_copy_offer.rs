//! Independent roots for the choice of an exiled card and its cast offer.
use crate::common::{advance_quietly, issued, issued_payment, pass, wire_pack};
use crate::knight::{object_in, root, root_with_graph};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, SemanticObjectReference,
    SimulationError, Target,
};

pub(super) const A: PlayerId = PlayerId(1);
pub(super) const B: PlayerId = PlayerId(2);
pub(super) const BOLT: &str = "4457ed35-7c10-48c8-9776-456485fdf070";
pub(super) const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";

pub(super) fn fixture(
    source: &str,
    spell: &str,
    lands: usize,
    graveyard: &[&str],
) -> (MagicEngine, u64) {
    let pack = wire_pack(source);
    let mut rows = vec![(spell, A, ZoneKind::Hand), (BOLT, A, ZoneKind::Exile)];
    rows.extend(std::iter::repeat_n(
        (MOUNTAIN, A, ZoneKind::Battlefield),
        lands,
    ));
    rows.extend(graveyard.iter().map(|&card| (card, A, ZoneKind::Graveyard)));
    rows.extend(std::iter::repeat_n((BOLT, A, ZoneKind::Library), 16));
    rows.extend(std::iter::repeat_n((MOUNTAIN, B, ZoneKind::Library), 6));
    let cards = rows
        .into_iter()
        .map(|(oracle, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([88; 16]),
        [88; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    main_phase(&mut game, &mut id);
    roots(&game);
    let object = object_in(&game, Some(A), ZoneKind::Hand, spell);
    let cast = issued(&mut game, &mut id, A, &MagicCommand::CastSpell { object });
    let MagicOutcome::SuspendedPayment(payment) = &cast else {
        panic!("printed mana cost {cast:?}")
    };
    let command_id = game.pending_command_id().unwrap();
    committed(&issued_payment(&mut game, payment, command_id));
    id = command_id.0 + 1;
    roots(&game);
    (game, id)
}

pub(super) fn main_phase(game: &mut MagicEngine, id: &mut u64) {
    for _ in 0..160 {
        let context = game.state().active_flow_context().unwrap();
        let turn = &context.flow().turn;
        if turn.normal_turn_player == A
            && turn.phase == PhaseKind::PrecombatMain
            && turn.step.is_none()
        {
            return;
        }
        committed(&advance_quietly(game, id));
    }
    panic!("did not reach the next precombat main phase")
}

#[track_caller]
pub(super) fn committed(outcome: &MagicOutcome) {
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

pub(super) fn life(game: &MagicEngine, player: PlayerId) -> i64 {
    game.state().active_instance().players[&player].life.get()
}

pub(super) fn count(game: &MagicEngine, zone: ZoneKind) -> usize {
    let flow = game.state().active_flow_context().unwrap();
    flow.objects_in(flow.location(zone, None).unwrap())
        .unwrap()
        .len()
}

pub(super) fn roots(game: &MagicEngine) {
    for viewer in [A, B] {
        let restored = root(game, viewer).expect("priority root");
        for player in [A, B] {
            assert_eq!(life(&restored, player), life(game, player));
        }
        for zone in [ZoneKind::Exile, ZoneKind::Stack, ZoneKind::Battlefield] {
            assert_eq!(count(&restored, zone), count(game, zone));
        }
    }
}

/// The observer sees the public cards, but cannot act on private playability.
fn at_choice(game: &MagicEngine) -> MagicEngine {
    let mut hidden = false;
    let other = root_with_graph(game, B, |graph| {
        hidden = graph.is_private_wait_for(B);
        assert!(graph.pending);
        assert_eq!(graph.decision_control.unwrap().authority, A);
        assert!(graph.draw_cast_source.is_none());
    });
    if hidden {
        assert!(matches!(other, Err(SimulationError::IncompleteKnowledge)));
    } else {
        assert!(other.is_ok());
    }
    root(game, A).expect("choice root")
}

pub(super) fn answer(game: &mut MagicEngine, id: &mut u64, command: &MagicCommand) -> MagicOutcome {
    *id = game.pending_command_id().unwrap().0;
    issued(game, id, A, command)
}

pub(super) fn choose_original(game: &mut MagicEngine, id: &mut u64, candidates: usize) {
    committed(&pass(game, id));
    let outcome = pass(game, id);
    assert!(
        matches!(
            &outcome,
            MagicOutcome::SuspendedObjectGroup(_) | MagicOutcome::Committed(_)
        ),
        "{outcome:?}"
    );
    let decision = game.pending_object_group_decision().unwrap();
    assert_eq!(decision.candidates.len(), candidates);
    assert_eq!((decision.minimum, decision.maximum), (1, 1));
    assert!(decision.choose(vec![]).is_none());
    let forged = root_with_graph(game, A, |graph| {
        graph.pending_object_group.as_mut().unwrap().minimum = 0;
    });
    assert!(matches!(forged, Err(SimulationError::InvalidObservation)));
    *game = at_choice(game);
    let decision = game.pending_object_group_decision().unwrap();
    let command = decision.choose(vec![decision.candidates[0]]).unwrap();
    let outcome = answer(game, id, &command);
    assert!(
        matches!(
            &outcome,
            MagicOutcome::SuspendedObjectChoice(_) | MagicOutcome::Committed(_)
        ),
        "{outcome:?}"
    );
    assert!(game.pending_object_choice_decision().is_some());
}

pub(super) fn offer(
    game: &mut MagicEngine,
    id: &mut u64,
    copies: usize,
    cast: bool,
) -> MagicOutcome {
    let forged = root_with_graph(game, A, |graph| {
        let progress = graph.resolution_progress.as_ref().unwrap();
        let Some(SemanticObjectReference::Present(original)) =
            progress.selections.last().unwrap()[0]
        else {
            panic!("public choice of an exiled card")
        };
        graph.draw_cast_source.as_mut().unwrap().drawn[0] = original;
        graph.pending_object_choice.as_mut().unwrap().candidates[0] = original;
    });
    assert!(matches!(forged, Err(SimulationError::InvalidObservation)));
    let forged = root_with_graph(game, A, |graph| {
        graph.draw_cast_source.as_mut().unwrap().count -= 1;
    });
    assert!(matches!(forged, Err(SimulationError::InvalidObservation)));
    let forged = root_with_graph(game, A, |graph| {
        graph
            .resolution_progress
            .as_mut()
            .unwrap()
            .selections
            .clear();
    });
    assert!(matches!(forged, Err(SimulationError::InvalidObservation)));
    *game = at_choice(game);
    let decision = game.pending_object_choice_decision().unwrap();
    assert_eq!(decision.candidates.len(), copies);
    let command = if cast {
        decision.choose(decision.candidates[0]).unwrap()
    } else {
        decision.cancel()
    };
    answer(game, id, &command)
}

pub(super) fn bolt(game: &mut MagicEngine, id: &mut u64, remaining: usize, player: PlayerId) {
    let outcome = offer(game, id, remaining, true);
    assert!(
        matches!(
            &outcome,
            MagicOutcome::Suspended(_) | MagicOutcome::Committed(_)
        ),
        "{outcome:?}"
    );
    *game = at_choice(game);
    let target = game.pending_target_decision().unwrap();
    let command = target.choose_single(Target::Player(player)).unwrap();
    let outcome = answer(game, id, &command);
    if remaining == 1 {
        committed(&outcome);
    } else {
        assert!(
            matches!(
                &outcome,
                MagicOutcome::SuspendedObjectChoice(_) | MagicOutcome::Committed(_)
            ),
            "{outcome:?}"
        );
        assert_eq!(
            game.pending_object_choice_decision()
                .unwrap()
                .candidates
                .len(),
            remaining - 1
        );
    }
}
