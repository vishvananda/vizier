//! Regal Behemoth's printed entry and triggered mana choice through recipient roots.
use crate::common::{pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, resolve, root, tap_mana};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::{
    CardLikeRepresentation, ManaKind, ModeId, ObjectRole, PhaseKind, ZoneKind,
};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, ManaAbilityActivation, ManaPaymentChoice,
    PaymentSelection, PuzzleCard, PuzzleSetup, ViewerProjection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const BEHEMOTH: &str = "797c2b1c-c373-4735-b397-f561559c7c61";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const HAWK: &str = "a8d31e2f-7b2e-4135-8074-9e6ef778bd80";
const BEARS: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";

fn fixture() -> MagicEngine {
    let pack = wire_pack(include_str!("regal-behemoth-sources.jsonl"));
    let mut rows = vec![
        (BEHEMOTH, A, ZoneKind::Hand),
        (BEARS, A, ZoneKind::Hand),
        (HAWK, A, ZoneKind::Hand),
    ];
    rows.extend(std::iter::repeat_n((FOREST, A, ZoneKind::Battlefield), 7));
    rows.push((FOREST, B, ZoneKind::Battlefield));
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
        MatchId([201; 16]),
        [201; 32],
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
        || game
            .state()
            .active_flow_context()
            .unwrap()
            .flow()
            .turn
            .step
            .is_some()
    {
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    game
}

// Round-trip the issued capability, bind it only to its owner, and reject reuse
// after the decision or action has committed.
fn dispatch(game: &mut MagicEngine, id: &mut u64, command: &MagicCommand) -> MagicOutcome {
    let mut projection = ViewerProjection::for_player_view(A, 7);
    let action = game
        .player_view_action_for_command(&mut projection, A, command)
        .unwrap();
    let bytes = vizier_magic_wire::encode_recipient_action(&action);
    let decoded = vizier_magic_wire::decode_recipient_action(&bytes).unwrap();
    assert_eq!(decoded, action);
    assert!(
        game.player_view_dispatch(
            &mut ViewerProjection::for_player_view(B, 7),
            &decoded,
            ActorId(102),
            ClientCommandId(*id)
        )
        .is_err()
    );
    let (meta, bound) = game
        .player_view_dispatch(
            &mut projection,
            &decoded,
            ActorId(101),
            ClientCommandId(*id),
        )
        .unwrap();
    assert_eq!(&bound, command);
    let result = game.submit(meta, bound);
    if matches!(result, MagicOutcome::Committed(_)) {
        *id += 1;
        assert!(
            game.player_view_dispatch(
                &mut projection,
                &decoded,
                ActorId(101),
                ClientCommandId(*id)
            )
            .is_err(),
            "consumed action must be stale"
        );
    }
    result
}

fn mana(game: &MagicEngine, kind: ManaKind) -> i64 {
    game.state().root_instance().players[&A]
        .mana
        .iter()
        .filter(|unit| unit.kind == kind)
        .map(|unit| unit.amount.get())
        .sum()
}

#[test]
fn regal_behemoth_printed_entry_and_chosen_mana_survive_recipient_roots() {
    let initial = fixture();
    for viewer in [A, B] {
        view_roundtrip_and_root(&initial, viewer, "Regal Behemoth", "initial");
        let mut control = root(&initial, viewer).expect("pre-entry control root");
        let mut control_id = 900;
        tap_mana(&mut control, &mut control_id, A, FOREST, 1);
        assert_eq!(
            mana(&control, ManaKind::Green),
            1,
            "no Behemoth and no crown"
        );
        let mut game = root(&initial, viewer).expect("initial independent recipient root");
        let mut id = 1000;
        // Float exactly six lands, leaving the seventh for the printed trigger.
        tap_mana(&mut game, &mut id, A, FOREST, 6);
        let behemoth = object_in(&game, Some(A), ZoneKind::Hand, BEHEMOTH);
        let outcome = dispatch(
            &mut game,
            &mut id,
            &MagicCommand::CastSpell { object: behemoth },
        );
        let MagicOutcome::SuspendedPayment(_) = outcome else {
            panic!("cast payment: {outcome:?}")
        };
        for recipient in [A, B] {
            view_roundtrip_and_root(&game, recipient, "Regal Behemoth", "cast payment");
        }
        let mut game = root(&game, A).expect("payer's pending root");
        let payment = game.pending_payment().unwrap();
        id = game.pending_command_id().unwrap().0;
        let outcome = dispatch(
            &mut game,
            &mut id,
            &MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: ManaPaymentChoice::Pay(PaymentSelection {
                    floating: vec![0, 1, 2, 3, 4, 5],
                    ..Default::default()
                }),
            },
        );
        assert!(
            matches!(outcome, MagicOutcome::Committed(_)),
            "payment: {outcome:?}"
        );
        resolve(&mut game, &mut id); // creature resolves
        resolve(&mut game, &mut id); // entry trigger makes A the monarch
        object_in(&game, None, ZoneKind::Battlefield, BEHEMOTH);
        let view = game.project(A);
        assert!(
            view.players
                .iter()
                .find(|player| player.id == A)
                .unwrap()
                .monarch
        );
        assert!(
            !view
                .players
                .iter()
                .find(|player| player.id == B)
                .unwrap()
                .monarch
        );
        for recipient in [A, B] {
            view_roundtrip_and_root(&game, recipient, "Regal Behemoth", "entry resolved");
        }
        // Another player's land must not produce a Behemoth reward for A.
        let mut other = root(&game, viewer).expect("opponent land root");
        let mut other_id = 7000;
        assert!(matches!(
            pass(&mut other, &mut other_id),
            MagicOutcome::Committed(_)
        ));
        tap_mana(&mut other, &mut other_id, B, FOREST, 1);
        let b_mana = &other.state().root_instance().players[&B].mana;
        assert_eq!(b_mana.iter().map(|unit| unit.amount.get()).sum::<i64>(), 1);
        assert_eq!(mana(&other, ManaKind::Green), 0);
        let definition = game.card_pack().id_for_oracle(FOREST).unwrap();
        let flow = game.state().active_flow_context().unwrap();
        let untapped: Vec<_> = flow
            .objects()
            .filter_map(|(id, state)| {
                let forest = state
                    .representation
                    .card_like()
                    .and_then(CardLikeRepresentation::card_definition)
                    == Some(definition);
                (forest
                    && matches!(&state.role, ObjectRole::Permanent(p)
                        if p.base_controller == A && !p.tapped))
                .then_some(id)
            })
            .collect();
        let [source] = untapped.as_slice() else {
            panic!("expected one untapped Forest for A")
        };
        let outcome = dispatch(
            &mut game,
            &mut id,
            &MagicCommand::ActivateManaAbility {
                activation: ManaAbilityActivation {
                    source: *source,
                    ability_ordinal: 0,
                    mana_kind: None,
                    counters_removed: None,
                    sacrifice: None,
                },
            },
        );
        let MagicOutcome::SuspendedModes(_) = outcome else {
            panic!("trigger color: {outcome:?}")
        };
        for recipient in [A, B] {
            view_roundtrip_and_root(&game, recipient, "Regal Behemoth", "trigger color");
        }
        for (mode, expected_kind) in [(ModeId(1), ManaKind::White), (ModeId(5), ManaKind::Green)] {
            let mut chosen = root(&game, A).expect("color chooser root");
            let choice = chosen.pending_mode_decision().unwrap();
            assert!(
                choice.choose_modes(vec![ModeId(6)]).is_none(),
                "colorless is not a color"
            );
            let command = choice.choose_modes(vec![mode]).expect("offered color");
            let mut next = chosen.pending_command_id().unwrap().0;
            let outcome = dispatch(&mut chosen, &mut next, &command);
            assert!(
                matches!(outcome, MagicOutcome::Committed(_)),
                "color: {outcome:?}"
            );
            assert_eq!(
                mana(&chosen, ManaKind::Green),
                if mode == ModeId(5) { 2 } else { 1 }
            );
            if expected_kind != ManaKind::Green {
                assert_eq!(mana(&chosen, expected_kind), 1);
            }
            // A white spell distinguishes an actual white election from green;
            // both branches contain the same original Forest mana.
            let mut color_control = root(&chosen, A).expect("color spending root");
            let hawk = object_in(&color_control, Some(A), ZoneKind::Hand, HAWK);
            let mut control_id = 8000;
            let outcome = submit(
                &mut color_control,
                &mut control_id,
                A,
                MagicCommand::CastSpell { object: hawk },
            );
            if expected_kind == ManaKind::White {
                let MagicOutcome::SuspendedPayment(payment) = outcome else {
                    panic!("white spell: {outcome:?}")
                };
                control_id = color_control.pending_command_id().unwrap().0;
                let white = color_control.state().root_instance().players[&A]
                    .mana
                    .iter()
                    .position(|unit| unit.kind == ManaKind::White)
                    .unwrap();
                let white = u32::try_from(white).unwrap();
                let outcome = dispatch(
                    &mut color_control,
                    &mut control_id,
                    &MagicCommand::ChoosePayment {
                        decision_id: payment.id,
                        decision_revision: payment.expected_revision,
                        choice: ManaPaymentChoice::Pay(PaymentSelection {
                            floating: vec![white],
                            ..Default::default()
                        }),
                    },
                );
                assert!(
                    matches!(outcome, MagicOutcome::Committed(_)),
                    "white payment: {outcome:?}"
                );
                resolve(&mut color_control, &mut control_id);
                object_in(&color_control, None, ZoneKind::Battlefield, HAWK);
            } else {
                assert!(
                    matches!(
                        outcome,
                        MagicOutcome::Rejected(vizier_magic_wire::CommandRejection::CannotPay)
                    ),
                    "green cannot pay a white cost: {outcome:?}"
                );
                object_in(&color_control, Some(A), ZoneKind::Hand, HAWK);
            }
            for recipient in [A, B] {
                view_roundtrip_and_root(&chosen, recipient, "Regal Behemoth", "mana produced");
                let mut branch = root(&chosen, recipient).expect("produced mana root");
                let bears = object_in(&branch, Some(A), ZoneKind::Hand, BEARS);
                let mut branch_id = 5000;
                let outcome = dispatch(
                    &mut branch,
                    &mut branch_id,
                    &MagicCommand::CastSpell { object: bears },
                );
                let MagicOutcome::SuspendedPayment(_) = outcome else {
                    panic!("bears payment: {outcome:?}")
                };
                for recipient in [A, B] {
                    view_roundtrip_and_root(&branch, recipient, "Regal Behemoth", "Bear payment");
                }
                let mut branch = root(&branch, A).expect("Bear payment root");
                let payment = branch.pending_payment().unwrap();
                branch_id = branch.pending_command_id().unwrap().0;
                let outcome = dispatch(
                    &mut branch,
                    &mut branch_id,
                    &MagicCommand::ChoosePayment {
                        decision_id: payment.id,
                        decision_revision: payment.expected_revision,
                        choice: ManaPaymentChoice::Pay(PaymentSelection {
                            floating: vec![0, 1],
                            ..Default::default()
                        }),
                    },
                );
                assert!(
                    matches!(outcome, MagicOutcome::Committed(_)),
                    "spend exact mana: {outcome:?}"
                );
                resolve(&mut branch, &mut branch_id);
                object_in(&branch, None, ZoneKind::Battlefield, BEARS);
                for recipient in [A, B] {
                    view_roundtrip_and_root(&branch, recipient, "Regal Behemoth", "Bear resolved");
                }
            }
            // Unspent mana expires when the current main phase ends.
            assert!(matches!(
                pass(&mut chosen, &mut next),
                MagicOutcome::Committed(_)
            ));
            assert!(matches!(
                pass(&mut chosen, &mut next),
                MagicOutcome::Committed(_)
            ));
            assert_eq!(mana(&chosen, ManaKind::Green), 0);
            assert_eq!(mana(&chosen, expected_kind), 0);
            for recipient in [A, B] {
                view_roundtrip_and_root(&chosen, recipient, "Regal Behemoth", "mana expired");
                let expired = root(&chosen, recipient).expect("expired mana root");
                assert_eq!(mana(&expired, ManaKind::Green), 0);
                assert_eq!(mana(&expired, expected_kind), 0);
            }
        }
    }
}
