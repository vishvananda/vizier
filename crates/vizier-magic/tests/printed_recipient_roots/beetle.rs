//! Printed Time Beetle combat and time-travel recipient continuations.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::common::{finish_payment, pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, resolve, root, tap_mana};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::{CounterKindId, DecisionValue, PriorityState, StepKind, ZoneKind};
use vizier_magic_wire::{
    BlockAssignment, CommandRejection, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard,
    PuzzleSetup, SimulationError, ViewerProjection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const BEETLE: &str = "247a0c13-c611-4c00-bedf-ecf7ea6bb956";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const DWARF: &str = "b40c5f3e-7080-4828-9215-79727c7a911f";
const FIRE: &str = "f07a8c8d-73a1-44cc-9313-05f3bcf1a67c";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";

fn fixture(hidden: &str) -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("beetle-sources.jsonl"));
    let mut rows = vec![
        (BEETLE, A, ZoneKind::Battlefield),
        (BEAR, B, ZoneKind::Battlefield),
        (DWARF, B, ZoneKind::Battlefield),
        (FIRE, A, ZoneKind::Hand),
        (hidden, B, ZoneKind::Hand),
    ];
    rows.extend(std::iter::repeat_n((ISLAND, A, ZoneKind::Battlefield), 3));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((ISLAND, player, ZoneKind::Library), 4));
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
        MatchId([0x85; 16]),
        [0x85; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    tap_mana(&mut game, &mut id, A, ISLAND, 3);
    let fireplace = object_in(&game, Some(A), ZoneKind::Hand, FIRE);
    let result = submit(
        &mut game,
        &mut id,
        A,
        MagicCommand::CastSpell { object: fireplace },
    );
    finish_payment(&mut game, &mut id, result);
    resolve(&mut game, &mut id);
    assert_eq!(time_counters(&game), 1, "printed entry counter");
    (game, id)
}

fn time_counters(game: &MagicEngine) -> i64 {
    let object = object_in(game, None, ZoneKind::Battlefield, FIRE);
    let flow = game.state().active_flow_context().unwrap();
    flow.objects()
        .find(|(id, _)| *id == object)
        .unwrap()
        .1
        .counters
        .get(&CounterKindId(11))
        .map_or(0, |n| n.get())
}

fn advance(game: &mut MagicEngine, id: &mut u64, done: impl Fn(&MagicEngine) -> bool) {
    for _ in 0..100 {
        if done(game) {
            return;
        }
        assert!(matches!(
            pass(game, id),
            MagicOutcome::Committed(_) | MagicOutcome::SuspendedValueChoice(_)
        ));
    }
    panic!("combat boundary not reached");
}

fn blockers(game: &mut MagicEngine, id: &mut u64) {
    advance(game, id, |game| {
        let flow = game.state().active_flow_context().unwrap();
        flow.flow().turn.step == Some(StepKind::DeclareAttackers)
            && flow.flow().priority == PriorityState::Unavailable
    });
    let beetle = object_in(game, None, ZoneKind::Battlefield, BEETLE);
    assert!(matches!(
        submit(
            game,
            id,
            A,
            MagicCommand::DeclareAttackers {
                attackers: vec![beetle],
                defender: B,
                bands: vec![],
                attacker_defenders: vec![],
            }
        ),
        MagicOutcome::Committed(_)
    ));
    advance(game, id, |game| {
        let flow = game.state().active_flow_context().unwrap();
        flow.flow().turn.step == Some(StepKind::DeclareBlockers)
            && flow.flow().priority == PriorityState::Unavailable
    });
}

fn wire_action(
    game: &MagicEngine,
    player: PlayerId,
    command: &MagicCommand,
) -> (ViewerProjection, vizier_magic_wire::SimulationAction) {
    let mut projection = ViewerProjection::for_player_view(player, 7);
    let action = game
        .player_view_action_for_command(&mut projection, player, command)
        .expect("issued action");
    let bytes = vizier_magic_wire::encode_recipient_action(&action);
    (
        projection,
        vizier_magic_wire::decode_recipient_action(&bytes).unwrap(),
    )
}

fn unblocked_to_choice(game: &mut MagicEngine, id: &mut u64) {
    let command = MagicCommand::DeclareBlockers { blocks: vec![] };
    let fence = game.player_view_fence();
    let (mut projection, action) = wire_action(game, B, &command);
    let (meta, bound) = game
        .player_view_dispatch_at(
            &fence,
            &mut projection,
            &action,
            ActorId(102),
            ClientCommandId(*id),
        )
        .unwrap();
    assert!(matches!(
        game.submit(meta, bound),
        MagicOutcome::Committed(_)
    ));
    *id += 1;
    advance(game, id, |game| game.pending_value_decision().is_some());
}

fn choose(game: &mut MagicEngine, value: bool) -> MagicOutcome {
    let pending = game.pending_value_decision().expect("time travel choice");
    assert_eq!(pending.authority, A);
    let command = MagicCommand::ChooseValue {
        decision_id: pending.id,
        decision_revision: pending.expected_revision,
        value: DecisionValue::Bool(value),
    };
    let fence = game.player_view_fence();
    let (mut projection, action) = wire_action(game, A, &command);
    let before = game.state().clone();
    assert!(matches!(
        game.player_view_dispatch_at(
            &fence,
            &mut ViewerProjection::for_player_view(B, 7),
            &action,
            ActorId(102),
            ClientCommandId(1400)
        ),
        Err(SimulationError::InvalidAction)
    ));
    assert_eq!(game.state(), &before);
    let id = game.pending_command_id().unwrap();
    let (meta, bound) = game
        .player_view_dispatch_at(&fence, &mut projection, &action, ActorId(101), id)
        .unwrap();
    let result = game.submit(meta, bound);
    let after = game.state().clone();
    assert!(matches!(
        game.player_view_dispatch_at(&fence, &mut projection, &action, ActorId(101), id),
        Err(SimulationError::InvalidAction)
    ));
    assert_eq!(game.state(), &after);
    result
}

#[path = "beetle_continuation.rs"]
mod continuation;

#[path = "beetle_combat.rs"]
mod combat;
