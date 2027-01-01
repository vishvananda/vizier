//! A source's entry captures one public number before target selection.
use crate::common::{issued, issued_payment, pass, wire_pack};
use crate::knight::{object_in, root, root_with_graph};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{ModeId, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    CommandRejection, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup,
    SemanticTriggerCapture, SimulationError, Target, TargetSelection, ViewerProjection,
};

pub(crate) const A: PlayerId = PlayerId(1);
pub(crate) const B: PlayerId = PlayerId(2);
pub(crate) const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
pub(crate) const WASTES: &str = "05d24b0c-904a-46b6-b42a-96a4d91a0dd4";
pub(crate) const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
pub(crate) const RELIC: &str = "2bda1fb1-528c-4e66-89f1-bb1a85e9181e";
pub(crate) const INGOT: &str = "a2529491-7389-4cfa-92d2-145eda779603";

pub(crate) fn setup(source: &str, rows: &[(&str, PlayerId, ZoneKind)]) -> (MagicEngine, u64) {
    let pack = wire_pack(source);
    let mut rows = rows.to_vec();
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((BEAR, player, ZoneKind::Library), 3));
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
        MatchId([160; 16]),
        [160; 32],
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
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    for viewer in [A, B] {
        root(&game, viewer).expect("initial recipient");
    }
    (game, id)
}

pub(crate) fn pay(game: &mut MagicEngine, id: &mut u64, outcome: MagicOutcome) {
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
        return;
    };
    let command = game.pending_command_id().unwrap();
    let outcome = issued_payment(game, &payment, command);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    *id = command.0 + 1;
}

pub(crate) fn cast(game: &mut MagicEngine, id: &mut u64, oracle: &str, mode: Option<u32>) {
    let object = object_in(game, Some(A), ZoneKind::Hand, oracle);
    cast_object(game, id, object, mode);
}

pub(crate) fn cast_object(
    game: &mut MagicEngine,
    id: &mut u64,
    object: vizier_core::ObjectId,
    mode: Option<u32>,
) {
    let mut outcome = issued(game, id, A, &MagicCommand::CastSpell { object });
    if let Some(ordinal) = mode {
        let MagicOutcome::SuspendedModes(decision) = outcome else {
            panic!("expected warp election")
        };
        let command = decision.choose_modes(vec![ModeId(ordinal)]).unwrap();
        *id = game.pending_command_id().unwrap().0;
        outcome = issued(game, id, A, &command);
    }
    pay(game, id, outcome);
    for viewer in [A, B] {
        root(game, viewer).expect("paid creature spell");
    }
    assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    let outcome = pass(game, id);
    assert!(
        matches!(
            outcome,
            MagicOutcome::Suspended(_) | MagicOutcome::Committed(_)
        ),
        "{outcome:?}"
    );
    assert!(game.pending_target_decision().is_some());
}

pub(crate) fn capture(game: &MagicEngine, amount: i64, invalid: i64) {
    for viewer in [A, B] {
        root_with_graph(game, viewer, |graph| {
            let trigger = graph.stack[0].references.triggered.as_ref().unwrap();
            assert_eq!(trigger.controller, A);
            assert_eq!(
                trigger.captures,
                [SemanticTriggerCapture::Integer(amount.into())]
            );
        })
        .expect("announced trigger");
        for malformed in [
            vec![],
            vec![SemanticTriggerCapture::Integer(invalid.into())],
            vec![SemanticTriggerCapture::Player(A)],
            vec![SemanticTriggerCapture::Integer(amount.into()); 2],
        ] {
            let rejected = root_with_graph(game, viewer, |graph| {
                graph.stack[0]
                    .references
                    .triggered
                    .as_mut()
                    .unwrap()
                    .captures = malformed;
            });
            assert!(rejected.is_err());
        }
    }
}

pub(crate) fn choose(
    game: &mut MagicEngine,
    zone: ZoneKind,
    legal: &[&str],
    illegal: &[(Option<PlayerId>, &str)],
) -> u64 {
    let player = (zone == ZoneKind::Graveyard).then_some(A);
    let pending = game.pending_target_decision().expect("target prompt");
    assert_eq!(pending.authority, A);
    assert_eq!(pending.groups.len(), 1);
    assert_eq!(pending.groups[0].legal_targets.len(), legal.len());
    for &oracle in legal {
        let target = Target::Object(object_in(game, player, zone, oracle));
        assert!(pending.choose_single(target).is_some(), "{oracle}");
    }
    for &(owner, oracle) in illegal {
        let target = Target::Object(object_in(game, owner, zone, oracle));
        assert!(pending.choose_single(target).is_none(), "{oracle}");
    }
    let command = pending
        .choose_single(Target::Object(object_in(game, player, zone, legal[0])))
        .unwrap();
    let forged = MagicCommand::ChooseTargets {
        decision_id: pending.id,
        decision_revision: pending.expected_revision,
        groups: vec![TargetSelection {
            group_id: pending.groups[0].id,
            targets: vec![Target::Object(object_in(
                game,
                illegal[0].0,
                zone,
                illegal[0].1,
            ))],
            divisions: Vec::new(),
        }],
    };
    let mut twin = game.clone();
    let before = twin.state().canonical_hash();
    let mut id = game.pending_command_id().unwrap().0;
    assert!(matches!(
        crate::common::submit(&mut twin, &mut id, A, forged),
        MagicOutcome::Rejected(CommandRejection::IllegalTargetDecision)
    ));
    assert_eq!(twin.state().canonical_hash(), before);
    let result = issued(game, &mut id, A, &command);
    assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
    id
}

pub(crate) fn target_roots(game: &MagicEngine, zone: ZoneKind, legal: &str) -> MagicEngine {
    let copy = root(game, A).expect("chooser's independent prompt");
    match root(game, B) {
        Ok(observer) => {
            if let Some(pending) = observer.pending_target_decision() {
                assert_eq!(pending.authority, A);
                let player = (zone == ZoneKind::Graveyard).then_some(A);
                let object = object_in(&observer, player, zone, legal);
                let answer = pending.choose_single(Target::Object(object)).unwrap();
                assert!(
                    observer
                        .player_view_action_for_command(
                            &mut ViewerProjection::for_player_view(B, 7),
                            B,
                            &answer,
                        )
                        .is_err()
                );
            }
        }
        Err(SimulationError::IncompleteKnowledge) => {}
        Err(error) => panic!("observer target root: {error:?}"),
    }
    copy
}
