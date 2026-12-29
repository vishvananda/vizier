//! Printed negative power through signed doubling and calculated power boosts.
use crate::common::{finish_payment, issued, pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, resolve, root, tap_mana};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{
    CommandRejection, MagicCommand, MagicEngine, MagicOutcome, ManaPaymentChoice, PaymentSelection,
    PuzzleCard, PuzzleSetup, SimulationError, Target, TargetSelection, ViewerProjection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const RUMBLER: &str = "758aeca5-6ef3-4463-a65a-66b39289cc86";
const FURY: &str = "4eaa100c-f1ef-4a2b-9370-5dad7f3a95f2";
const BERSERK: &str = "8b67d192-9a05-4a47-82ae-5fc4b7834d88";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";

fn paired(game: &MagicEngine, stage: &str) {
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, "stat-doubling", stage);
    }
}

fn fixture(spell: &str) -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("stat_doubling_sources.jsonl"));
    let mut rows = vec![(RUMBLER, A, ZoneKind::Hand), (spell, A, ZoneKind::Hand)];
    rows.extend(std::iter::repeat_n((MOUNTAIN, A, ZoneKind::Battlefield), 6));
    rows.push((FOREST, A, ZoneKind::Battlefield));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((FOREST, player, ZoneKind::Library), 4));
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
        MatchId([188; 16]),
        [188; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    for _ in 0..20 {
        let turn = &game.state().active_flow_context().unwrap().flow().turn;
        if turn.phase == PhaseKind::PrecombatMain && turn.step.is_none() {
            return (game, id);
        }
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    panic!("precombat main not reached");
}

fn stats(game: &MagicEngine) -> (i64, i64) {
    let subject = object_in(game, None, ZoneKind::Battlefield, RUMBLER);
    let current = game.current_characteristics(subject).unwrap();
    (
        current.power.unwrap().get(),
        current.toughness.unwrap().get(),
    )
}

fn cast_subject(game: &mut MagicEngine, id: &mut u64) {
    // Reserve the Forest and two Mountains for the later instant.
    tap_mana(game, id, A, MOUNTAIN, 4);
    let object = object_in(game, Some(A), ZoneKind::Hand, RUMBLER);
    let outcome = submit(game, id, A, MagicCommand::CastSpell { object });
    finish_payment(game, id, outcome);
    paired(game, "creature on stack");
    resolve(game, id);
    assert_eq!(stats(game), (-1, 3));
    paired(game, "creature resolved");
}

fn run_case(spell: &str, land: &str, mana: usize, expected: i64) {
    let (mut live, mut live_id) = fixture(spell);
    paired(&live, "initial");
    cast_subject(&mut live, &mut live_id);
    for viewer in [A, B] {
        let branch = root(&live, viewer).expect("independent root after creature cast");
        assert_eq!(stats(&branch), (-1, 3));
    }

    // The instant is cast from an independent recipient root, with a real
    // printed mana payment. The other recipient never receives its authority.
    let mut game = root(&live, A).expect("caster root");
    let mut id = 1000;
    tap_mana(&mut game, &mut id, A, land, mana);
    let object = object_in(&game, Some(A), ZoneKind::Hand, spell);
    let outcome = issued(&mut game, &mut id, A, &MagicCommand::CastSpell { object });
    assert!(
        matches!(outcome, MagicOutcome::Suspended(_)),
        "target choice: {outcome:?}"
    );
    paired(&game, "target decision");
    match root(&game, B) {
        Ok(observer) => {
            if let Some(decision) = observer.pending_target_decision() {
                assert_eq!(decision.authority, A);
                let subject = object_in(&observer, None, ZoneKind::Battlefield, RUMBLER);
                let command = decision.choose_single(Target::Object(subject)).unwrap();
                assert!(
                    observer
                        .player_view_action_for_command(
                            &mut ViewerProjection::for_player_view(B, 7),
                            B,
                            &command,
                        )
                        .is_err()
                );
            }
        }
        Err(SimulationError::IncompleteKnowledge) => {}
        Err(error) => panic!("observer target root: {error:?}"),
    }
    let mut game = root(&game, A).expect("target chooser's serialized root");
    let subject = object_in(&game, None, ZoneKind::Battlefield, RUMBLER);
    let decision = game.pending_target_decision().expect("target decision");
    assert_eq!(decision.authority, A);
    assert!(decision.choose_single(Target::Player(B)).is_none());
    let choice = decision
        .choose_single(Target::Object(subject))
        .expect("legal creature");
    assert!(
        game.player_view_action_for_command(
            &mut ViewerProjection::for_player_view(B, 7),
            B,
            &choice,
        )
        .is_err()
    );
    let forged = MagicCommand::ChooseTargets {
        decision_id: decision.id,
        decision_revision: decision.expected_revision,
        groups: vec![TargetSelection {
            group_id: decision.groups[0].id,
            targets: vec![Target::Player(B)],
            divisions: Vec::new(),
        }],
    };
    let mut rejected = game.clone();
    let before = rejected.state().clone();
    let mut rejected_id = rejected.pending_command_id().unwrap().0;
    assert!(matches!(
        submit(&mut rejected, &mut rejected_id, A, forged),
        MagicOutcome::Rejected(CommandRejection::IllegalTargetDecision)
    ));
    assert_eq!(rejected.state(), &before);

    id = game.pending_command_id().unwrap().0;
    let outcome = issued(&mut game, &mut id, A, &choice);
    let MagicOutcome::SuspendedPayment(_) = outcome else {
        panic!("expected serialized payment continuation: {outcome:?}");
    };
    paired(&game, "payment decision");
    match root(&game, B) {
        Ok(observer) => {
            if let Some(payment) = observer.pending_payment() {
                assert_eq!(payment.player, A);
                let command = MagicCommand::ChoosePayment {
                    decision_id: payment.id,
                    decision_revision: payment.expected_revision,
                    choice: ManaPaymentChoice::Pay(PaymentSelection {
                        floating: (0..u32::try_from(mana).unwrap()).collect(),
                        ..Default::default()
                    }),
                };
                assert!(
                    observer
                        .player_view_action_for_command(
                            &mut ViewerProjection::for_player_view(B, 7),
                            B,
                            &command,
                        )
                        .is_err()
                );
            }
        }
        Err(SimulationError::IncompleteKnowledge) => {}
        Err(error) => panic!("observer payment root: {error:?}"),
    }
    let mut game = root(&game, A).expect("payer's serialized root");
    let payment = game.pending_payment().expect("payment continuation");
    assert_eq!(payment.player, A);
    let command = MagicCommand::ChoosePayment {
        decision_id: payment.id,
        decision_revision: payment.expected_revision,
        choice: ManaPaymentChoice::Pay(PaymentSelection {
            floating: (0..u32::try_from(mana).unwrap()).collect(),
            ..Default::default()
        }),
    };
    assert!(
        game.player_view_action_for_command(
            &mut ViewerProjection::for_player_view(B, 7),
            B,
            &command,
        )
        .is_err()
    );
    id = game.pending_command_id().unwrap().0;
    let outcome = issued(&mut game, &mut id, A, &command);
    assert!(
        matches!(outcome, MagicOutcome::Committed(_)),
        "payment: {outcome:?}"
    );
    paired(&game, "instant on stack");
    for viewer in [A, B] {
        let mut branch = root(&game, viewer).expect("independent stack root");
        assert_eq!(stats(&branch), (-1, 3));
        let mut branch_id = 2000 + u64::from(viewer.0) * 100;
        resolve(&mut branch, &mut branch_id);
        assert_eq!(stats(&branch), (expected, 3));
        object_in(&branch, Some(A), ZoneKind::Graveyard, spell);
        paired(&branch, "instant resolved");
        for observer in [A, B] {
            let resolved = root(&branch, observer).expect("independent resolved root");
            assert_eq!(stats(&resolved), (expected, 3));
        }
    }
    assert_eq!(
        stats(&live),
        (-1, 3),
        "branches leave the original history unchanged"
    );
}

#[test]
fn printed_unleash_fury_doubles_negative_power_in_recipient_roots() {
    run_case(FURY, MOUNTAIN, 2, -2);
}

#[test]
fn printed_berserk_floors_calculated_negative_power_in_recipient_roots() {
    run_case(BERSERK, FOREST, 1, -1);
}
