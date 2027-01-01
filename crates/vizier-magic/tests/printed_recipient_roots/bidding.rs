//! Shared printed setup and public round checks for life bidding.
use crate::{
    common::{issued, issued_payment, pass, wire_pack},
    knight::{object_in, root, root_with_graph, tap_mana},
};
use vizier_core::{ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::{BidAction, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, SimulationError, Target,
};

pub(super) const A: PlayerId = PlayerId(1);
pub(super) const B: PlayerId = PlayerId(2);
pub(super) const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";

#[track_caller]
pub(super) fn committed(outcome: &MagicOutcome) {
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

#[track_caller]
pub(super) fn waiting(outcome: &MagicOutcome) {
    assert!(
        matches!(outcome, MagicOutcome::SuspendedVariables(_)),
        "{outcome:?}"
    );
}

pub(super) fn start(
    source: &str,
    spell: &str,
    land: &str,
    cost: usize,
    target_owner: Option<PlayerId>,
) -> MagicEngine {
    let pack = wire_pack(source);
    let mut rows = vec![(spell, A, ZoneKind::Hand)];
    if let Some(owner) = target_owner {
        rows.push((BEAR, owner, ZoneKind::Battlefield));
    }
    rows.extend(std::iter::repeat_n((land, A, ZoneKind::Battlefield), cost));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((FOREST, player, ZoneKind::Library), 6));
    }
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
        MatchId([91; 16]),
        [91; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    loop {
        let flow = game.state().active_flow_context().unwrap();
        if flow.flow().turn.phase == PhaseKind::PrecombatMain && flow.flow().turn.step.is_none() {
            break;
        }
        committed(&pass(&mut game, &mut id));
    }
    for viewer in [A, B] {
        root(&game, viewer).expect("initial printed position");
    }
    tap_mana(&mut game, &mut id, A, land, cost);
    let object = object_in(&game, Some(A), ZoneKind::Hand, spell);
    let mut result = issued(&mut game, &mut id, A, &MagicCommand::CastSpell { object });
    if target_owner.is_some() {
        let target = object_in(&game, None, ZoneKind::Battlefield, BEAR);
        let MagicOutcome::Suspended(choice) = &result else {
            panic!("missing creature target: {result:?}");
        };
        let command = choice.choose_single(Target::Object(target)).unwrap();
        result = issued(&mut game, &mut id, A, &command);
    }
    if let MagicOutcome::SuspendedPayment(payment) = &result {
        result = issued_payment(&mut game, payment, ClientCommandId(id));
        id += 1;
    }
    committed(&result);
    for viewer in [A, B] {
        root(&game, viewer).expect("announced spell and targets");
    }
    committed(&pass(&mut game, &mut id));
    waiting(&pass(&mut game, &mut id));
    game
}

pub(super) fn life(game: &MagicEngine, player: PlayerId) -> i64 {
    game.project(player)
        .players
        .iter()
        .find(|row| row.id == player)
        .unwrap()
        .life
}

pub(super) fn answer(
    game: &mut MagicEngine,
    player: PlayerId,
    amount: Option<i64>,
) -> MagicOutcome {
    let pending = game.pending_variable_decision().unwrap();
    assert_eq!((pending.player, pending.authority), (player, player));
    let command = amount.map_or_else(|| pending.cancel(), |n| pending.choose_x(n.into()).unwrap());
    let mut id = game.pending_command_id().unwrap().0;
    issued(game, &mut id, player, &command)
}

pub(super) fn question(game: &MagicEngine, player: PlayerId, minimum: i64) {
    let pending = game.pending_variable_decision().expect("numeric bid");
    assert_eq!(pending.player, player);
    assert_eq!(pending.variables[0].minimum.get(), minimum);
    assert!(pending.choose_x((minimum - 1).into()).is_none());
    assert!(pending.choose_x(10_000.into()).is_some());
    for viewer in [A, B] {
        let view = game.project(viewer);
        assert_eq!(view.variable.is_some(), viewer == player);
        if let Some(offer) = view.variable {
            assert_eq!(offer.cancelable, minimum > 0);
        }
        let copy = root(game, viewer).expect("public auction root");
        let decision = copy.pending_variable_decision().unwrap();
        assert_eq!(decision.variables, pending.variables);
        assert_eq!(decision.player, player);
        assert_eq!((life(&copy, A), life(&copy, B)), (20, 20));
        assert!(matches!(
            root_with_graph(game, viewer, |graph| graph
                .bidding
                .as_mut()
                .unwrap()
                .fixed_zero ^= true),
            Err(SimulationError::InvalidObservation)
        ));
    }
}

pub(super) fn forged_raise(game: &MagicEngine) {
    for viewer in [A, B] {
        for action in [BidAction::Offer(0), BidAction::Pass, BidAction::Leave] {
            let forged = root_with_graph(game, viewer, |graph| {
                let high = graph.bidding.as_mut().unwrap().turns.last_mut().unwrap();
                high.action = action;
            });
            assert!(matches!(forged, Err(SimulationError::InvalidObservation)));
        }
        let wrong_actor = root_with_graph(game, viewer, |graph| {
            let high = graph.bidding.as_mut().unwrap().turns.last_mut().unwrap();
            high.player = if high.player == A { B } else { A };
        });
        assert!(matches!(
            wrong_actor,
            Err(SimulationError::InvalidObservation)
        ));
    }
}
