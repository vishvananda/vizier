//! Shared setup and issued actions for printed public library observations.
use crate::{common, knight};
use vizier_core::{ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::{ObjectRole, PhaseKind, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup};

pub(crate) const A: PlayerId = PlayerId(1);
pub(crate) const B: PlayerId = PlayerId(2);
pub(crate) const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
pub(crate) const BEARS: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
pub(crate) const SHOCK: &str = "a9d288b8-cdc1-4e55-a0c9-d6edfc95e65d";

pub(crate) fn game(source: &str, rows: Vec<(&str, PlayerId, ZoneKind)>) -> MagicEngine {
    let pack = common::wire_pack(source);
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
    let mut engine = MagicEngine::new_puzzle(
        MatchId([194; 16]),
        [194; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    loop {
        let flow = engine.state().active_flow_context().unwrap();
        let turn = &flow.flow().turn;
        if turn.phase == PhaseKind::PrecombatMain && turn.step.is_none() {
            break;
        }
        assert!(matches!(
            common::pass(&mut engine, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    engine
}

pub(crate) fn cast(engine: &mut MagicEngine, oracle: &str, id: &mut u64) {
    let object = knight::object_in(engine, Some(A), ZoneKind::Hand, oracle);
    let action = MagicCommand::CastSpell { object };
    let result = common::issued(engine, id, A, &action);
    if let MagicOutcome::SuspendedPayment(payment) = result {
        let pending = engine.pending_command_id().unwrap();
        let outcome = common::issued_payment(engine, &payment, ClientCommandId(pending.0));
        assert!(matches!(outcome, MagicOutcome::Committed(_)));
        *id = pending.0 + 1;
    } else {
        assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
    }
    for viewer in [A, B] {
        knight::root_with_graph(engine, viewer, |graph| {
            assert!(graph.visible_library.is_empty());
            assert_eq!(graph.stack.len(), 1);
        })
        .expect("stack root");
    }
}

pub(crate) fn check_permanent(
    engine: &MagicEngine,
    oracle: &str,
    controller: PlayerId,
    tapped: bool,
) {
    let id = knight::object_in(engine, None, ZoneKind::Battlefield, oracle);
    let context = engine.state().active_flow_context().unwrap();
    assert!(context.objects().any(|(object, state)| {
        object == id
            && matches!(&state.role, ObjectRole::Permanent(permanent)
            if permanent.base_controller == controller && permanent.tapped == tapped)
    }));
}
