//! Printed Lord of the Forsaken: a chosen creature and black mana pay for mill.
use crate::common::{issued, pass, region, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, resolve, root};
use vizier_core::{CardDefId, MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{ManaKind, ObjectRole, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, ManaAbilityActivation,
    ManaPaymentChoice, PaymentSelection, PuzzleCard, PuzzleSetup, Target, ViewerProjection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const LORD: &str = "3a25d1e2-63d8-4a93-b0ce-f9307736b3f9";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";
const THINK: &str = "fa85c5a2-8e83-4624-a35a-a0bbf17ecbb4";
const FLAME: &str = "2f01c3d9-e0fc-4cdf-b4db-daeb8bb24bc3";

fn setup(with_swamp: bool) -> MagicEngine {
    let pack = wire_pack(include_str!("lord-mill-sources.jsonl"));
    let mut rows = vec![
        (LORD, A, ZoneKind::Battlefield),
        (BEAR, A, ZoneKind::Battlefield),
        (BEAR, B, ZoneKind::Battlefield),
        (THINK, A, ZoneKind::Hand),
        (FLAME, B, ZoneKind::Hand),
    ];
    if with_swamp {
        rows.push((SWAMP, A, ZoneKind::Battlefield));
    }
    for player in [A, B] {
        rows.extend([
            (BEAR, player, ZoneKind::Library),
            (THINK, player, ZoneKind::Library),
            (FLAME, player, ZoneKind::Library),
            (SWAMP, player, ZoneKind::Library),
        ]);
    }
    let cards = rows
        .into_iter()
        .map(|(oracle, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).expect("verified printed source"),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([186; 16]),
        [186; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .expect("printed puzzle");
    let mut id = 1;
    while {
        let turn = &game.state().active_flow_context().unwrap().flow().turn;
        turn.phase != PhaseKind::PrecombatMain || turn.step.is_some()
    } {
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    game
}

fn definition(game: &MagicEngine, object: ObjectId) -> CardDefId {
    game.state()
        .active_flow_context()
        .unwrap()
        .objects()
        .find(|(id, _)| *id == object)
        .unwrap()
        .1
        .representation
        .card_like()
        .and_then(vizier_magic_wire::state::CardLikeRepresentation::card_definition)
        .unwrap()
}

fn bear(game: &MagicEngine, owner: PlayerId) -> ObjectId {
    let flow = game.state().active_flow_context().unwrap();
    let def = game.card_pack().id_for_oracle(BEAR).unwrap();
    flow.objects_in(flow.location(ZoneKind::Battlefield, None).unwrap())
        .unwrap()
        .iter()
        .copied()
        .find(|object| {
            definition(game, *object) == def && flow.objects().any(|(id, state)| {
                id == *object
                    && matches!(&state.role, ObjectRole::Permanent(p) if p.base_controller == owner)
            })
        })
        .expect("controlled bear")
}

fn privacy(game: &MagicEngine) {
    for viewer in [A, B] {
        let other = if viewer == A { B } else { A };
        let view = game.project(viewer);
        for (owner, zone) in [
            (other, ZoneKind::Hand),
            (A, ZoneKind::Library),
            (B, ZoneKind::Library),
        ] {
            assert!(
                view.zones
                    .iter()
                    .find(|z| z.kind == zone && z.owner == Some(owner))
                    .unwrap()
                    .cards
                    .is_empty(),
                "hidden cards: viewer {viewer:?}, owner {owner:?}, {zone:?}"
            );
        }
    }
}

fn activate(game: &mut MagicEngine, id: &mut u64) {
    let swamp = object_in(game, None, ZoneKind::Battlefield, SWAMP);
    let mana = MagicCommand::ActivateManaAbility {
        activation: ManaAbilityActivation {
            source: swamp,
            ability_ordinal: 0,
            mana_kind: None,
            counters_removed: None,
            sacrifice: None,
        },
    };
    assert!(matches!(
        issued(game, id, A, &mana),
        MagicOutcome::Committed(_)
    ));
    let lord = object_in(game, None, ZoneKind::Battlefield, LORD);
    let action = MagicCommand::ActivateAbility {
        activation: AbilityActivation {
            source: lord,
            ability_ordinal: 1,
        },
    };
    let MagicOutcome::Suspended(choice) = issued(game, id, A, &action) else {
        panic!("printed mill target choice")
    };
    assert_eq!(choice.authority, A);
    assert!(choice.choose_single(Target::Player(A)).is_some());
    assert!(choice.choose_single(Target::Player(B)).is_some());
    privacy(game);
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, "lord-mill", "target choice");
    }
    let mut chooser = root(game, A).expect("target chooser root");
    let choice = chooser
        .pending_target_decision()
        .expect("target continuation");
    *id = chooser.pending_command_id().unwrap().0;
    let result = issued(
        &mut chooser,
        id,
        A,
        &choice.choose_single(Target::Player(B)).unwrap(),
    );
    assert!(
        matches!(result, MagicOutcome::SuspendedPayment(_)),
        "payment: {result:?}"
    );
    *game = chooser;
}

fn pay(game: &mut MagicEngine, id: &mut u64) {
    privacy(game);
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, "lord-mill", "sacrifice payment");
    }
    let mut payer = root(game, A).expect("payment authority root");
    let pending = payer.pending_payment().expect("payment continuation");
    assert_eq!(pending.player, A);
    assert_eq!(pending.authority, A);
    let own = bear(&payer, A);
    let enemy = bear(&payer, B);
    let lord = object_in(&payer, None, ZoneKind::Battlefield, LORD);
    let land = object_in(&payer, None, ZoneKind::Battlefield, SWAMP);
    assert!(pending.sacrifices.contains(&own));
    for wrong in [enemy, lord, land] {
        assert!(!pending.sacrifices.contains(&wrong));
        let mut attempt = payer.clone();
        let before = attempt.state().clone();
        let mut attempt_id = attempt.pending_command_id().unwrap().0;
        let forged = MagicCommand::ChoosePayment {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
            choice: ManaPaymentChoice::AutoPay {
                sacrifices: vec![wrong],
            },
        };
        assert!(matches!(
            submit(&mut attempt, &mut attempt_id, A, forged),
            MagicOutcome::Rejected(_)
        ));
        assert_eq!(attempt.state(), &before);
    }
    let projected = payer.project_with(&mut ViewerProjection::for_player_view(A, 7));
    let offer = projected.payment.as_ref().expect("recipient payment offer");
    assert_eq!(offer.authority, A);
    assert_eq!(offer.floating.len(), 1);
    assert_eq!(offer.floating[0].kind, ManaKind::Black);
    let command = MagicCommand::ChoosePayment {
        decision_id: pending.id,
        decision_revision: pending.expected_revision,
        choice: ManaPaymentChoice::Pay(PaymentSelection {
            floating: vec![offer.floating[0].unit],
            sacrifices: vec![own],
            ..PaymentSelection::default()
        }),
    };
    *id = payer.pending_command_id().unwrap().0;
    assert!(matches!(
        issued(&mut payer, id, A, &command),
        MagicOutcome::Committed(_)
    ));
    object_in(&payer, Some(A), ZoneKind::Graveyard, BEAR);
    assert!(payer.state().root_instance().players[&A].mana.is_empty());
    assert_eq!(payer.state().root_instance().players[&A].life.get(), 20);
    assert_eq!(region(&payer, B, ZoneKind::Graveyard).len(), 0);
    assert_eq!(region(&payer, B, ZoneKind::Library).len(), 4);
    *game = payer;
}

#[test]
fn printed_lord_mill_sacrifice_and_privacy_survive_both_recipient_roots() {
    let original = setup(true);
    for viewer in [A, B] {
        privacy(&original);
        view_roundtrip_and_root(&original, viewer, "lord-mill", "initial");
        let mut game = root(&original, viewer).expect("independent initial root");
        let mut id = 3000 + u64::from(viewer.0) * 100;
        let mut expected = region(&game, B, ZoneKind::Library)
            .into_iter()
            .rev()
            .take(3)
            .map(|object| definition(&game, object))
            .collect::<Vec<_>>();
        expected.sort();
        activate(&mut game, &mut id);
        pay(&mut game, &mut id);
        privacy(&game);
        for observer in [A, B] {
            view_roundtrip_and_root(&game, observer, "lord-mill", "paid ability");
            let mut resolved = root(&game, observer).expect("paid ability root");
            let mut next = 5000 + u64::from(observer.0) * 100;
            resolve(&mut resolved, &mut next);
            let mut actual = region(&resolved, B, ZoneKind::Graveyard)
                .into_iter()
                .map(|object| definition(&resolved, object))
                .collect::<Vec<_>>();
            actual.sort();
            assert_eq!(
                actual, expected,
                "exactly the three top cards move to the target's graveyard"
            );
            assert_eq!(region(&resolved, B, ZoneKind::Library).len(), 1);
            object_in(&resolved, Some(A), ZoneKind::Graveyard, BEAR);
            bear(&resolved, B);
            privacy(&resolved);
            for recipient in [A, B] {
                view_roundtrip_and_root(&resolved, recipient, "lord-mill", "resolved");
            }
        }
    }
}

#[test]
fn printed_lord_cannot_pay_without_black_mana_in_either_root() {
    let original = setup(false);
    for viewer in [A, B] {
        let mut game = root(&original, viewer).expect("independent underfunded root");
        let mut id = 7000 + u64::from(viewer.0) * 100;
        let lord = object_in(&game, None, ZoneKind::Battlefield, LORD);
        let player = &game.state().root_instance().players[&A];
        assert!(player.mana.is_empty());
        assert!(!player.unlimited_mana);
        let before = game.state().clone();
        let action = MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: lord,
                ability_ordinal: 1,
            },
        };
        let outcome = submit(&mut game, &mut id, A, action);
        let outcome = match outcome {
            MagicOutcome::Suspended(choice) => {
                id = game.pending_command_id().unwrap().0;
                submit(
                    &mut game,
                    &mut id,
                    A,
                    choice.choose_single(Target::Player(B)).unwrap(),
                )
            }
            other => other,
        };
        let outcome = if let MagicOutcome::SuspendedPayment(payment) = outcome {
            let own = bear(&game, A);
            assert!(payment.sacrifices.contains(&own));
            id = game.pending_command_id().unwrap().0;
            submit(
                &mut game,
                &mut id,
                A,
                MagicCommand::ChoosePayment {
                    decision_id: payment.id,
                    decision_revision: payment.expected_revision,
                    choice: ManaPaymentChoice::AutoPay {
                        sacrifices: vec![own],
                    },
                },
            )
        } else {
            outcome
        };
        assert!(
            matches!(
                outcome,
                MagicOutcome::Rejected(vizier_magic_wire::CommandRejection::CannotPay)
            ),
            "underfunded: {outcome:?}"
        );
        assert_eq!(game.state(), &before);
        bear(&game, A);
        assert!(region(&game, A, ZoneKind::Graveyard).is_empty());
        assert!(region(&game, B, ZoneKind::Graveyard).is_empty());
    }
}
