//! Printed counter retention fixtures share only construction and issued actions.
use crate::{common, knight};
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target};

pub(super) const A: PlayerId = PlayerId(1);
pub(super) const B: PlayerId = PlayerId(2);
pub(super) const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
pub(super) const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";
pub(super) const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
pub(super) const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";

pub(super) fn setup(source: &str, rows: &[(&str, ZoneKind, u32)]) -> (MagicEngine, u64) {
    let pack = common::wire_pack(source);
    let card = |owner, oracle: &str, zone, plus_one_counters| PuzzleCard {
        definition: pack.id_for_oracle(oracle).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters,
        attached_to: None,
    };
    let mut cards = rows
        .iter()
        .map(|&(oracle, zone, amount)| card(A, oracle, zone, amount))
        .collect::<Vec<_>>();
    for player in [A, B] {
        cards.extend((0..4).map(|_| card(player, BEAR, ZoneKind::Library, 0)));
    }
    let mut game = MagicEngine::new_puzzle(
        MatchId([83; 16]),
        [83; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    for _ in 0..12 {
        let context = game.state().active_flow_context().unwrap();
        let turn = &context.flow().turn;
        if turn.phase == PhaseKind::PrecombatMain && turn.step.is_none() {
            return (game, id);
        }
        assert!(matches!(
            common::pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    panic!("did not reach first main phase")
}

pub(super) fn cast_target(game: &mut MagicEngine, id: &mut u64, spell: &str, target: ObjectId) {
    let object = knight::object_in(game, Some(A), ZoneKind::Hand, spell);
    let MagicOutcome::Suspended(pending) =
        common::issued(game, id, A, &MagicCommand::CastSpell { object })
    else {
        panic!("target required")
    };
    let command = pending.choose_single(Target::Object(target)).unwrap();
    *id = game.pending_command_id().unwrap().0;
    let outcome = common::issued(game, id, A, &command);
    if let MagicOutcome::SuspendedPayment(payment) = outcome {
        let command = game.pending_command_id().unwrap();
        assert!(matches!(
            common::issued_payment(game, &payment, command),
            MagicOutcome::Committed(_)
        ));
        *id = command.0 + 1;
    } else {
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    }
    for viewer in [A, B] {
        knight::root(game, viewer).expect("public targeted spell");
    }
    knight::resolve(game, id);
}
