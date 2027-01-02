//! Tools for exercising printed standing cast grants with both recipients.
use crate::common::{advance_quietly, issued, issued_payment, pass, wire_pack};
use crate::knight::object_in;
use vizier_core::{ClientCommandId, MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup};

pub(super) const A: PlayerId = PlayerId(1);
pub(super) const B: PlayerId = PlayerId(2);

pub(super) fn setup(
    source: &str,
    rows: &[(&str, PlayerId, ZoneKind, usize)],
) -> (MagicEngine, u64) {
    let pack = wire_pack(source);
    let cards = rows
        .iter()
        .flat_map(|&(name, owner, zone, count)| {
            let definition = pack.id_for_name(name).unwrap();
            (0..count).map(move |_| PuzzleCard {
                definition,
                owner,
                zone,
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            })
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([93; 16]),
        [93; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    main_phase(&mut game, &mut id, A);
    (game, id)
}

pub(super) fn main_phase(game: &mut MagicEngine, id: &mut u64, active: PlayerId) {
    for _ in 0..80 {
        let context = game.state().active_flow_context().unwrap();
        let turn = &context.flow().turn;
        if turn.normal_turn_player == active
            && turn.phase == PhaseKind::PrecombatMain
            && turn.step.is_none()
        {
            return;
        }
        committed(&advance_quietly(game, id));
    }
    panic!("did not reach main phase");
}

pub(super) fn shared(game: &MagicEngine, zone: ZoneKind) -> Vec<ObjectId> {
    let context = game.state().active_flow_context().unwrap();
    context
        .objects_in(context.location(zone, None).unwrap())
        .unwrap()
        .to_vec()
}

pub(super) fn cast(game: &mut MagicEngine, id: &mut u64, zone: ZoneKind, oracle: &str) {
    let object = object_in(game, Some(A), zone, oracle);
    let outcome = issued(game, id, A, &MagicCommand::CastSpell { object });
    if let MagicOutcome::SuspendedPayment(payment) = &outcome {
        *id = game.pending_command_id().unwrap().0;
        committed(&issued_payment(game, payment, ClientCommandId(*id)));
        *id += 1;
    } else {
        committed(&outcome);
    }
}

#[track_caller]
fn committed(outcome: &MagicOutcome) {
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

pub(super) fn resolve(game: &mut MagicEngine, id: &mut u64) {
    committed(&pass(game, id));
    committed(&pass(game, id));
}

pub(super) fn prompt(game: &mut MagicEngine, id: &mut u64) {
    committed(&pass(game, id));
    let outcome = pass(game, id);
    // The offer of a cast can follow the committed exile of a cascade.
    assert!(
        matches!(
            &outcome,
            MagicOutcome::Committed(_) | MagicOutcome::SuspendedObjectChoice(_)
        ),
        "{outcome:?}"
    );
    assert!(game.pending_object_choice_decision().is_some());
}

pub(super) fn answer(game: &mut MagicEngine, accept: bool) -> u64 {
    let decision = game.pending_object_choice_decision().unwrap();
    assert_eq!(decision.authority, A);
    assert_eq!(decision.candidates.len(), 1);
    let command = if accept {
        decision.choose(decision.candidates[0]).unwrap()
    } else {
        decision.cancel()
    };
    let mut id = game.pending_command_id().unwrap().0;
    committed(&issued(game, &mut id, A, &command));
    id
}
