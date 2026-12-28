//! Printed Titans' Nest spending permissions at independent recipient roots.
use crate::common::{finish_payment, pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, root_with_graph, tap_mana};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{
    CommandRejection, MagicCommand, MagicEngine, MagicOutcome, ManaAbilityActivation,
    ManaPaymentChoice, PaymentSelection, PuzzleCard, PuzzleSetup,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const NEST: &str = "04505544-8341-4bd9-afa7-b31d6b415c47";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const BEARS: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const STONE: &str = "c97361b5-af16-4a7b-af85-a429dbaf4ad2";
const HYDRA: &str = "2b62543f-a475-457a-a96b-b5d070383d3c";
const SOURCES: &str = include_str!("titans-nest-sources.jsonl");

fn fixture(spell: &str, funded: bool) -> MagicEngine {
    let pack = wire_pack(SOURCES);
    let mut rows = vec![
        (NEST, A, ZoneKind::Battlefield),
        (FOREST, A, ZoneKind::Battlefield),
        (FOREST, A, ZoneKind::Graveyard),
        (spell, A, ZoneKind::Hand),
        (FOREST, A, ZoneKind::Hand),
        (BEARS, B, ZoneKind::Hand),
    ];
    if funded {
        rows.push((FOREST, A, ZoneKind::Battlefield));
    }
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
        MatchId([191; 16]),
        [191; 32],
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

fn rooted(game: &MagicEngine, viewer: PlayerId) -> MagicEngine {
    view_roundtrip_and_root(game, viewer, "titans-nest", "priority");
    root_with_graph(game, viewer, |graph| {
        assert!(!graph.recipient_hand.is_empty());
        assert!(
            graph.visible_other_hands.is_empty(),
            "unrelated opposing hand is private"
        );
    })
    .expect("recipient root")
}

fn produce(game: &mut MagicEngine, id: &mut u64) {
    let nest = object_in(game, None, ZoneKind::Battlefield, NEST);
    let fuel = object_in(game, Some(A), ZoneKind::Graveyard, FOREST);
    let out = submit(
        game,
        id,
        A,
        MagicCommand::ActivateManaAbility {
            activation: ManaAbilityActivation {
                source: nest,
                ability_ordinal: 1,
                mana_kind: None,
                counters_removed: None,
                sacrifice: None,
            },
        },
    );
    let MagicOutcome::SuspendedPayment(payment) = out else {
        panic!("Nest payment: {out:?}");
    };
    assert!(payment.sacrifices.contains(&fuel));
    *id = game.pending_command_id().unwrap().0;
    let out = submit(
        game,
        id,
        A,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::Pay(PaymentSelection {
                sacrifices: vec![fuel],
                ..Default::default()
            }),
        },
    );
    assert!(
        matches!(out, MagicOutcome::Committed(_)),
        "Nest activation: {out:?}"
    );
    object_in(game, None, ZoneKind::Exile, FOREST);
    tap_mana(game, id, A, FOREST, 1);
}

#[test]
fn titans_nest_printed_spending_survives_both_recipient_roots() {
    for (spell, allowed, funded) in [
        (BEARS, true, false),
        (STONE, false, false),
        (HYDRA, false, false),
        (HYDRA, true, true),
    ] {
        let base = fixture(spell, funded);
        for viewer in [A, B] {
            let mut producer = rooted(&base, viewer);
            let mut id = 1000;
            produce(&mut producer, &mut id);
            if funded {
                tap_mana(&mut producer, &mut id, A, FOREST, 1);
            }
            for next_viewer in [A, B] {
                let mut branch = rooted(&producer, next_viewer);
                let mut branch_id = 2000;
                let object = object_in(&branch, Some(A), ZoneKind::Hand, spell);
                let mut outcome = submit(
                    &mut branch,
                    &mut branch_id,
                    A,
                    MagicCommand::CastSpell { object },
                );
                outcome = match outcome {
                    MagicOutcome::SuspendedVariables(variable) => {
                        branch_id = branch.pending_command_id().unwrap().0;
                        if let Some(choice) = variable.choose_x(1.into()) {
                            submit(&mut branch, &mut branch_id, A, choice)
                        } else {
                            assert_eq!(spell, HYDRA, "only the X spell can refuse X=1");
                            assert!(!allowed, "funded X=1 must be offered");
                            let cancelled =
                                submit(&mut branch, &mut branch_id, A, variable.cancel());
                            assert!(
                                matches!(cancelled, MagicOutcome::DecisionAborted),
                                "cancel: {cancelled:?}"
                            );
                            object_in(&branch, Some(A), ZoneKind::Hand, HYDRA);
                            object_in(&branch, Some(A), ZoneKind::Hand, FOREST);
                            object_in(&branch, Some(B), ZoneKind::Hand, BEARS);
                            continue;
                        }
                    }
                    other => other,
                };
                if allowed {
                    finish_payment(&mut branch, &mut branch_id, outcome);
                    object_in(&branch, None, ZoneKind::Stack, spell);
                } else {
                    assert!(
                        matches!(outcome, MagicOutcome::Rejected(CommandRejection::CannotPay)),
                        "restricted mana cannot fund {spell}: {outcome:?}"
                    );
                    object_in(&branch, Some(A), ZoneKind::Hand, spell);
                }
                object_in(&branch, Some(A), ZoneKind::Hand, FOREST);
                object_in(&branch, Some(B), ZoneKind::Hand, BEARS);
            }
        }
    }
}

const ARK: &str = "09f09d0a-6054-4545-b81e-0295773cc5f0";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";

// Bind against a real recipient projection, dispatch the issued capability, and
// submit the resulting native command. The other player may not bind it.
fn recipient_submit(game: &mut MagicEngine, id: &mut u64, command: &MagicCommand) -> MagicOutcome {
    use vizier_core::{ActorId, ClientCommandId};
    use vizier_magic_wire::ViewerProjection;
    let mut projection = ViewerProjection::for_player_view(A, 7);
    let action = game
        .player_view_action_for_command(&mut projection, A, command)
        .expect("authority receives an action capability");
    let encoded = vizier_magic_wire::encode_recipient_action(&action);
    let decoded = vizier_magic_wire::decode_recipient_action(&encoded)
        .expect("recipient action wire round trip");
    assert_eq!(decoded, action);
    let action = decoded;
    assert!(
        game.player_view_action_for_command(
            &mut ViewerProjection::for_player_view(B, 7),
            B,
            command
        )
        .is_err(),
        "opponent cannot bind the authority's action"
    );
    assert!(
        game.player_view_dispatch(
            &mut ViewerProjection::for_player_view(B, 7),
            &action,
            ActorId(102),
            ClientCommandId(*id)
        )
        .is_err(),
        "another recipient cannot dispatch this capability"
    );
    let (meta, bound) = game
        .player_view_dispatch(&mut projection, &action, ActorId(101), ClientCommandId(*id))
        .expect("issuing recipient dispatches its capability");
    assert_eq!(&bound, command);
    let out = game.submit(meta, bound);
    if matches!(out, MagicOutcome::Committed(_)) {
        *id += 1;
        if matches!(command, MagicCommand::ChoosePayment { .. }) {
            assert!(
                game.player_view_dispatch(
                    &mut projection,
                    &action,
                    ActorId(101),
                    ClientCommandId(*id)
                )
                .is_err(),
                "a consumed payment capability cannot be dispatched again"
            );
        }
    }
    out
}

fn face_fixture() -> MagicEngine {
    let pack = wire_pack(SOURCES);
    let mut rows = vec![
        (NEST, A, ZoneKind::Battlefield),
        (PLAINS, A, ZoneKind::Battlefield),
        (FOREST, A, ZoneKind::Battlefield),
        (FOREST, A, ZoneKind::Battlefield),
        (FOREST, A, ZoneKind::Graveyard),
        (FOREST, A, ZoneKind::Graveyard),
        (ARK, A, ZoneKind::Hand),
        (FOREST, A, ZoneKind::Hand),
        (BEARS, B, ZoneKind::Hand),
    ];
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
        MatchId([192; 16]),
        [192; 32],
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

fn recipient_nest_mana(game: &mut MagicEngine, id: &mut u64) {
    let nest = object_in(game, None, ZoneKind::Battlefield, NEST);
    let fuel = object_in(game, Some(A), ZoneKind::Graveyard, FOREST);
    let outcome = recipient_submit(
        game,
        id,
        &MagicCommand::ActivateManaAbility {
            activation: ManaAbilityActivation {
                source: nest,
                ability_ordinal: 1,
                mana_kind: None,
                counters_removed: None,
                sacrifice: None,
            },
        },
    );
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("Nest cost: {outcome:?}");
    };
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, "titans-nest", "nest-payment");
    }
    *id = game.pending_command_id().unwrap().0;
    let outcome = recipient_submit(
        game,
        id,
        &MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::Pay(PaymentSelection {
                sacrifices: vec![fuel],
                ..Default::default()
            }),
        },
    );
    assert!(
        matches!(outcome, MagicOutcome::Committed(_)),
        "Nest payment: {outcome:?}"
    );
}

#[test]
fn titans_nest_recipient_capabilities_chosen_adventure_and_main_face() {
    use vizier_magic_wire::state::ModeId;
    let original = face_fixture();
    for viewer in [A, B] {
        let mut produced = rooted(&original, viewer);
        let mut id = 3000;
        recipient_nest_mana(&mut produced, &mut id);
        recipient_nest_mana(&mut produced, &mut id);
        // Ordered floating mana: two Nest colorless, one white, two green.
        tap_mana(&mut produced, &mut id, A, PLAINS, 1);
        tap_mana(&mut produced, &mut id, A, FOREST, 2);
        for recipient in [A, B] {
            for (mode, allowed) in [(2, true), (1, false)] {
                let mut branch = rooted(&produced, recipient);
                let mut branch_id = 4000;
                let ark = object_in(&branch, Some(A), ZoneKind::Hand, ARK);
                let outcome = recipient_submit(
                    &mut branch,
                    &mut branch_id,
                    &MagicCommand::CastSpell { object: ark },
                );
                let MagicOutcome::SuspendedModes(modes) = outcome else {
                    panic!("face choice: {outcome:?}");
                };
                branch_id = branch.pending_command_id().unwrap().0;
                let choice = modes.choose_modes(vec![ModeId(mode)]);
                if choice.is_none() {
                    assert!(!allowed, "the payable Adventure must be offered");
                    let forged = MagicCommand::ChooseModes {
                        decision_id: modes.id,
                        decision_revision: modes.expected_revision,
                        modes: vec![ModeId(mode)],
                    };
                    assert!(
                        branch
                            .player_view_action_for_command(
                                &mut vizier_magic_wire::ViewerProjection::for_player_view(A, 7),
                                A,
                                &forged
                            )
                            .is_err(),
                        "an unoffered main face cannot be bound"
                    );
                    continue;
                }
                let outcome = recipient_submit(&mut branch, &mut branch_id, &choice.unwrap());
                if allowed {
                    let MagicOutcome::SuspendedPayment(payment) = outcome else {
                        panic!("Adventure payment: {outcome:?}");
                    };
                    for viewer in [A, B] {
                        view_roundtrip_and_root(
                            &branch,
                            viewer,
                            "titans-nest",
                            "adventure-payment",
                        );
                    }
                    branch_id = branch.pending_command_id().unwrap().0;
                    let outcome = recipient_submit(
                        &mut branch,
                        &mut branch_id,
                        &MagicCommand::ChoosePayment {
                            decision_id: payment.id,
                            decision_revision: payment.expected_revision,
                            choice: ManaPaymentChoice::Pay(PaymentSelection {
                                floating: vec![0, 1, 2],
                                ..Default::default()
                            }),
                        },
                    );
                    assert!(
                        matches!(outcome, MagicOutcome::Committed(_)),
                        "Adventure paid with Nest mana: {outcome:?}"
                    );
                    object_in(&branch, None, ZoneKind::Stack, ARK);
                } else {
                    assert!(
                        matches!(outcome, MagicOutcome::Rejected(CommandRejection::CannotPay)),
                        "colorless main face must refuse restricted mana: {outcome:?}"
                    );
                }
                object_in(&branch, Some(A), ZoneKind::Hand, FOREST);
                object_in(&branch, Some(B), ZoneKind::Hand, BEARS);
            }
        }
    }
}
