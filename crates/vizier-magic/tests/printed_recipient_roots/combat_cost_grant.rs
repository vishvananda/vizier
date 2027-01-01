//! Recipient-bound checks shared by granted combat costs.
#![forbid(clippy::wildcard_enum_match_arm)]

use crate::{common, knight};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{
    CastMethod, FreerunningCost, ModeId, ObjectRole, PhaseKind, PriorityState, ProwlCost, StepKind,
    ZoneKind,
};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, SimulationError,
    ViewerProjection,
};

pub(super) const A: PlayerId = PlayerId(1);
pub(super) const B: PlayerId = PlayerId(2);
pub(super) const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
pub(super) const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";
pub(super) const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";

pub(super) fn puzzle(source: &str, battlefield: &[&str], hand: &str, life: i64) -> MagicEngine {
    let pack = common::wire_pack(source);
    let mut rows = vec![(hand, A, ZoneKind::Hand)];
    rows.extend(
        battlefield
            .iter()
            .map(|&card| (card, A, ZoneKind::Battlefield)),
    );
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((BEAR, player, ZoneKind::Library), 4));
    }
    let cards = rows
        .into_iter()
        .map(|(oracle, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            attached_to: None,
            tapped: false,
            plus_one_counters: 0,
        })
        .collect();
    MagicEngine::new_puzzle(
        MatchId([93; 16]),
        [93; 32],
        pack,
        &PuzzleSetup {
            life: [20, life],
            cards,
        },
    )
    .unwrap()
}

pub(super) fn audit(game: &MagicEngine, stage: &str) {
    for viewer in [A, B] {
        common::view_roundtrip_and_root(game, viewer, "combat cost", stage);
    }
}

/// Drive real combat through the first decision or the postcombat main phase.
pub(super) fn hit(game: &mut MagicEngine, id: &mut u64, oracle: &str) {
    let attacker = knight::object_in(game, None, ZoneKind::Battlefield, oracle);
    audit(game, "before combat");
    for _ in 0..40 {
        let context = game.state().active_flow_context().unwrap();
        let flow = context.flow();
        if flow.turn.phase == PhaseKind::PostcombatMain || game.pending_payment().is_some() {
            return;
        }
        let result = if matches!(flow.priority, PriorityState::Window { .. }) {
            common::pass(game, id)
        } else if flow.turn.step == Some(StepKind::DeclareAttackers) {
            common::issued(
                game,
                id,
                A,
                &MagicCommand::DeclareAttackers {
                    attackers: vec![attacker],
                    defender: B,
                    bands: vec![],
                    attacker_defenders: vec![],
                },
            )
        } else {
            assert_eq!(flow.turn.step, Some(StepKind::DeclareBlockers));
            common::issued(
                game,
                id,
                B,
                &MagicCommand::DeclareBlockers { blocks: vec![] },
            )
        };
        assert!(
            matches!(
                result,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedPayment(_)
            ),
            "combat boundary {result:?}"
        );
    }
    panic!("combat did not settle");
}

fn cast(game: &MagicEngine, oracle: &str) -> MagicCommand {
    MagicCommand::CastSpell {
        object: knight::object_in(game, Some(A), ZoneKind::Hand, oracle),
    }
}

pub(super) fn unavailable(game: &MagicEngine, spell: &str) {
    let action = cast(game, spell);
    let mut projection = ViewerProjection::for_player_view(A, 7);
    assert!(
        game.player_view_action_for_command(&mut projection, A, &action)
            .is_err()
    );
}

fn paid(game: &MagicEngine, oracle: &str, keyword: u32) {
    let spell = knight::object_in(game, None, ZoneKind::Stack, oracle);
    let context = game.state().active_flow_context().unwrap();
    let object = context.objects().find(|(id, _)| *id == spell).unwrap().1;
    let ObjectRole::Spell(state) = &object.role else {
        panic!("the paid spell must be on the stack")
    };
    assert!(matches!(state.cast_via, CastMethod::Alternative(tag) if tag.0 == keyword));
    assert_eq!(state.choices.prowl == ProwlCost::Paid, keyword == 702_076);
    assert_eq!(
        state.choices.freerunning == FreerunningCost::Paid,
        keyword == 702_173
    );
    assert!(state.choices.offered.is_none());
}

fn continue_cast(game: &mut MagicEngine, id: &mut u64, oracle: &str, keyword: u32) {
    let command = cast(game, oracle);
    let outcome = common::issued(game, id, A, &command);
    let MagicOutcome::SuspendedModes(decision) = outcome else {
        panic!("expected a cost election {outcome:?}");
    };
    assert_eq!(decision.modes, [ModeId(701_591), ModeId(701_600)]);
    assert!(decision.choose_modes(vec![ModeId(701_601)]).is_none());
    audit(game, "private cost election");
    assert!(matches!(
        knight::root_with_graph(game, A, |graph| {
            graph.pending_modes.as_mut().unwrap().modes[1] = ModeId(701_601);
        }),
        Err(SimulationError::InvalidObservation)
    ));
    let choose = decision.choose_modes(vec![ModeId(701_600)]).unwrap();
    *id = game.pending_command_id().unwrap().0;
    let outcome = common::issued(game, id, A, &choose);
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("expected to tap the lands {outcome:?}");
    };
    audit(game, "alternative payment");
    assert!(matches!(
        knight::root_with_graph(game, A, |graph| {
            let row = &mut graph.pending_payment.as_mut().unwrap().announcement;
            let choices = row.choices.as_mut().unwrap();
            assert!(choices.offered.is_some());
            choices.prowl = ProwlCost::Paid;
        }),
        Err(SimulationError::InvalidObservation)
    ));
    let command_id = game.pending_command_id().unwrap();
    common::issued_payment(game, &payment, command_id);
    *id = command_id.0 + 1;
    paid(game, oracle, keyword);
    for viewer in [A, B] {
        let root = knight::root(game, viewer).unwrap();
        paid(&root, oracle, keyword);
    }
    knight::resolve(game, id);
    knight::object_in(game, None, ZoneKind::Battlefield, oracle);
    audit(game, "resolved creature");
}

/// Start each recipient independently from the public postcombat position.
/// The hidden hand in the observer's root comes only from the test hypothesis.
pub(super) fn replay_cast(game: &mut MagicEngine, id: &mut u64, spell: &str, keyword: u32) {
    for viewer in [A, B] {
        let mut copy = knight::root(game, viewer).unwrap();
        continue_cast(&mut copy, &mut 80, spell, keyword);
    }
    continue_cast(game, id, spell, keyword);
}
