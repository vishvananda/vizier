//! A conditional timing permission restricts the proposal, never the resolved copy.
use crate::common::{issued, issued_payment, pass, submit, wire_pack};
use crate::knight::{object_in, resolve, root, root_with_graph};
use vizier_core::{ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::{ObjectRole, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    CommandRejection, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup,
    SemanticObjectReference, SemanticReferenceTarget, SimulationError, Target, TargetSelection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const PHOTO: &str = "a92ae7b0-cbbb-44a8-bfd8-2a68f4c1ce1a";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const CRAB: &str = "075fd933-689c-4199-85bd-e7994d936145";

fn position(zone: ZoneKind, caster: PlayerId) -> MagicEngine {
    let pack = wire_pack(include_str!("target_flash.jsonl"));
    let opponent = if caster == A { B } else { A };
    let mut rows = vec![
        (PHOTO, caster, zone),
        (BEAR, caster, ZoneKind::Battlefield),
        (CRAB, opponent, ZoneKind::Battlefield),
    ];
    let price = if zone == ZoneKind::Hand { 4 } else { 6 };
    rows.extend(std::iter::repeat_n(
        (ISLAND, caster, ZoneKind::Battlefield),
        price,
    ));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((BEAR, player, ZoneKind::Library), 4));
    }
    let cards = rows
        .into_iter()
        .map(|(name, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(name).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([74; 16]),
        [74; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    while game
        .state()
        .active_flow_context()
        .unwrap()
        .flow()
        .turn
        .phase
        != PhaseKind::PrecombatMain
    {
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    if caster == B {
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    game
}

fn assert_copy(game: &MagicEngine, caster: PlayerId) {
    let flow = game.state().active_flow_context().unwrap();
    let mut powers = flow
        .objects()
        .filter_map(|(id, value)| {
            if !matches!(&value.role, ObjectRole::Permanent(p) if p.base_controller == caster) {
                return None;
            }
            game.current_characteristics(id)
                .unwrap()
                .power
                .map(vizier_core::CheckedI64::get)
        })
        .collect::<Vec<_>>();
    powers.sort_unstable();
    assert_eq!(powers, if caster == A { [1, 2] } else { [2, 2] });
}

fn announce(game: &mut MagicEngine, caster: PlayerId) {
    let pending = game.pending_target_decision().unwrap();
    let bear = object_in(game, None, ZoneKind::Battlefield, BEAR);
    let crab = object_in(game, None, ZoneKind::Battlefield, CRAB);
    let mut id = game.pending_command_id().unwrap().0;
    assert!(pending.choose_single(Target::Object(bear)).is_some());
    assert_eq!(
        pending.choose_single(Target::Object(crab)).is_some(),
        caster == A
    );
    if caster == B {
        let forged = MagicCommand::ChooseTargets {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
            groups: vec![TargetSelection {
                group_id: pending.groups[0].id,
                targets: vec![Target::Object(crab)],
                divisions: Vec::new(),
            }],
        };
        let mut clone = game.clone();
        assert!(matches!(
            submit(&mut clone, &mut id, caster, forged),
            MagicOutcome::Rejected(CommandRejection::IllegalTargetDecision)
        ));
        assert_eq!(game.state(), clone.state());
    }
    let target = if caster == A { crab } else { bear };
    let choice = pending.choose_single(Target::Object(target)).unwrap();
    assert!(matches!(
        issued(game, &mut id, caster, &choice),
        MagicOutcome::SuspendedPayment(_)
    ));
}

fn pay_and_resolve(game: &mut MagicEngine, caster: PlayerId, zone: ZoneKind) {
    let payment = game.pending_payment().unwrap();
    let ClientCommandId(mut id) = game.pending_command_id().unwrap();
    assert!(matches!(
        issued_payment(game, &payment, ClientCommandId(id)),
        MagicOutcome::Committed(_)
    ));
    id += 1;
    let flow = game.state().active_flow_context().unwrap();
    let tapped = flow.objects().filter(|(_, value)| {
        matches!(&value.role, ObjectRole::Permanent(permanent) if permanent.tapped)
    }).count();
    assert_eq!(tapped, if zone == ZoneKind::Hand { 4 } else { 6 });
    for viewer in [A, B] {
        root(game, viewer).expect("announced spell");
    }
    resolve(game, &mut id);
    assert_copy(game, caster);
    for viewer in [A, B] {
        assert_copy(&root(game, viewer).expect("resolved token"), caster);
    }
}

fn exercise(zone: ZoneKind, caster: PlayerId) {
    let initial = position(zone, caster);
    let observer = if caster == A { B } else { A };
    for viewer in [A, B] {
        let mut game = root(&initial, viewer).expect("priority root");
        let mut id = 100;
        let object = object_in(&game, Some(caster), zone, PHOTO);
        assert!(matches!(
            issued(
                &mut game,
                &mut id,
                caster,
                &MagicCommand::CastSpell { object }
            ),
            MagicOutcome::Suspended(_)
        ));
        assert!(matches!(
            root(&game, observer),
            Err(SimulationError::IncompleteKnowledge)
        ));
        if caster == B {
            let forged = root_with_graph(&game, caster, |graph| {
                let crab = graph
                    .battlefield
                    .iter()
                    .find(|row| row.characteristics.controller == Some(observer))
                    .unwrap()
                    .handle;
                graph.pending_targets.as_mut().unwrap().groups[0]
                    .legal_targets
                    .push(SemanticReferenceTarget::Object(
                        SemanticObjectReference::Present(crab),
                    ));
            });
            assert!(matches!(forged, Err(SimulationError::InvalidObservation)));
        }
        let mut targeting = root(&game, caster).expect("target root");
        announce(&mut targeting, caster);
        assert!(matches!(
            root(&targeting, observer),
            Err(SimulationError::IncompleteKnowledge)
        ));
        if caster == B {
            let forged = root_with_graph(&targeting, caster, |graph| {
                let crab = graph
                    .battlefield
                    .iter()
                    .find(|row| row.characteristics.controller == Some(observer))
                    .unwrap()
                    .handle;
                let payment = graph.pending_payment.as_mut().unwrap();
                payment.announcement.target_groups[0] = vec![SemanticReferenceTarget::Object(
                    SemanticObjectReference::Present(crab),
                )];
            });
            assert!(matches!(forged, Err(SimulationError::InvalidObservation)));
        }
        let mut payment = root(&targeting, caster).expect("payment root");
        pay_and_resolve(&mut payment, caster, zone);
    }
}

#[test]
fn hand_target_timing_and_copy_in_both_roots() {
    exercise(ZoneKind::Hand, A);
    exercise(ZoneKind::Hand, B);
}

#[test]
fn flashback_target_timing_and_copy_in_both_roots() {
    exercise(ZoneKind::Graveyard, A);
    exercise(ZoneKind::Graveyard, B);
}
