//! Printed Eerie from a graveyard, including the private returned card.
use crate::common::{pass, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, resolve, root, root_with_graph, tap_mana};
use vizier_core::{ActorId, ClientCommandId, Hash256, MatchId, PlayerId};
use vizier_magic_wire::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, ManaPaymentChoice, PaymentOutcomeScope,
    PaymentPlanningLimits, PuzzleCard, PuzzleSetup, RecipientPaymentFactsSource, SemanticLocation,
    SemanticRegionHandle, ViewerProjection, plan_recipient_payment,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const FEAR: &str = "018327d1-a3ba-4912-9c88-f0f0c54a1750";
const SEAL: &str = "e41a68b3-e1cb-4f51-bd54-68882d2cc015";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";

fn fixture(opponent_bear: bool) -> MagicEngine {
    let pack = wire_pack(include_str!("fear-of-infinity-sources.jsonl"));
    let mut rows = vec![
        (FEAR, A, ZoneKind::Graveyard),
        (SEAL, A, ZoneKind::Hand),
        (ISLAND, A, ZoneKind::Hand),
        (if opponent_bear { BEAR } else { FOREST }, B, ZoneKind::Hand),
        (FOREST, A, ZoneKind::Battlefield),
        (FOREST, A, ZoneKind::Battlefield),
        (ISLAND, A, ZoneKind::Battlefield),
        (SWAMP, A, ZoneKind::Battlefield),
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
        MatchId([231; 16]),
        [231; 32],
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

fn private_root(game: &MagicEngine, viewer: PlayerId) -> MagicEngine {
    root_with_graph(game, viewer, |graph| {
        assert!(!graph.recipient_hand.is_empty());
        assert!(
            graph.visible_other_hands.is_empty(),
            "opponent's hand is concealed"
        );
    })
    .expect("serialized recipient root")
}

// Dispatch the capability actually issued to A; B must not receive or use it.
fn issued(game: &mut MagicEngine, id: &mut u64, command: &MagicCommand) -> MagicOutcome {
    let mut projection = ViewerProjection::for_player_view(A, 7);
    let action = game
        .player_view_action_for_command(&mut projection, A, command)
        .expect("owner can bind command");
    let action = vizier_magic_wire::decode_recipient_action(
        &vizier_magic_wire::encode_recipient_action(&action),
    )
    .expect("action wire round trip");
    assert!(
        game.player_view_action_for_command(
            &mut ViewerProjection::for_player_view(B, 7),
            B,
            command,
        )
        .is_err()
    );
    assert!(
        game.player_view_dispatch(
            &mut ViewerProjection::for_player_view(B, 7),
            &action,
            ActorId(102),
            ClientCommandId(*id),
        )
        .is_err()
    );
    let (meta, bound) = game
        .player_view_dispatch(&mut projection, &action, ActorId(101), ClientCommandId(*id))
        .expect("owner can dispatch capability");
    assert_eq!(&bound, command);
    let out = game.submit(meta, bound);
    if matches!(out, MagicOutcome::Committed(_)) {
        *id += 1;
        if matches!(
            command,
            MagicCommand::ChooseObject { .. } | MagicCommand::DecisionCancellation { .. }
        ) {
            assert!(
                game.player_view_dispatch(
                    &mut projection,
                    &action,
                    ActorId(101),
                    ClientCommandId(*id)
                )
                .is_err(),
                "consumed continuation must be stale"
            );
        }
    }
    out
}

// AutoPay is not a recipient command. Plan against the wire-round-tripped
// recipient view, then dispatch the single complete payment it issued.
fn pay_floating(game: &mut MagicEngine, id: &mut u64) -> MagicOutcome {
    let mut projection = ViewerProjection::for_player_view(A, 7);
    let cursor = ObservationCursor::new(
        StreamScope {
            session: game.match_id().0,
            recipient: A,
            rules: game.card_pack().ruleset().hash(),
            content: game.card_pack().canonical_hash(),
            schema: CURSOR_SCHEMA,
        },
        Position {
            sequence: 0,
            digest: Hash256::ZERO,
        },
    )
    .unwrap();
    let view = game
        .player_view(&mut projection, cursor, |player, kind| {
            Some(SemanticLocation {
                region: SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                container: None,
            })
        })
        .unwrap();
    let view = vizier_magic_wire::decode_player_view(
        &vizier_magic_wire::encode_player_view(&view).unwrap(),
        game.card_pack(),
    )
    .unwrap();
    let facts = RecipientPaymentFactsSource;
    let request = view.recipient().search_request(&facts, &[], 1, [0; 32]);
    let report = plan_recipient_payment(
        game.card_pack(),
        &request,
        PaymentPlanningLimits {
            outcome_scope: PaymentOutcomeScope::CostBoundary,
            work_per_transition: 4096,
            ..PaymentPlanningLimits::default()
        },
    )
    .expect("recipient payment planning");
    assert!(!report.truncated, "payment search must be complete");
    let plan = report.plan.expect("floating mana pays the cost");
    let [action] = plan.decision.steps.as_slice() else {
        panic!("one complete payment")
    };
    let action = vizier_magic_wire::decode_recipient_action(
        &vizier_magic_wire::encode_recipient_action(action),
    )
    .expect("payment action wire round trip");
    assert!(
        game.player_view_dispatch(
            &mut ViewerProjection::for_player_view(B, 7),
            &action,
            ActorId(102),
            ClientCommandId(*id),
        )
        .is_err(),
        "opponent cannot spend the owner's payment"
    );
    let (meta, command) = game
        .player_view_dispatch(&mut projection, &action, ActorId(101), ClientCommandId(*id))
        .expect("dispatch planned payment");
    let MagicCommand::ChoosePayment {
        choice: ManaPaymentChoice::Pay(selection),
        ..
    } = &command
    else {
        panic!("planner must issue a complete payment: {command:?}");
    };
    assert!(
        selection.sources.is_empty()
            && selection.special_sources.is_empty()
            && selection.sacrifices.is_empty()
            && selection.phyrexian_life == 0,
        "the explicitly floated mana must pay without consuming later sources"
    );
    let outcome = game.submit(meta, command);
    if matches!(outcome, MagicOutcome::Committed(_)) {
        *id += 1;
        assert!(game.player_view_dispatch(
            &mut projection, &action, ActorId(101), ClientCommandId(*id),
        ).is_err(), "consumed payment must be stale");
    }
    outcome
}

fn return_choice(game: &MagicEngine, accept: bool) -> MagicCommand {
    let choice = game
        .pending_object_choice_decision()
        .expect("optional return");
    assert_eq!(choice.authority, A);
    assert_eq!(choice.player, A);
    assert!(game.offers_optional_resolution(choice.source));
    assert_eq!(choice.candidates.as_slice(), &[choice.source]);
    if accept {
        choice.choose(choice.source).expect("accept offered return")
    } else {
        choice.cancel()
    }
}

fn pending_from(mut game: MagicEngine) -> MagicEngine {
    let mut id = 1000;
    tap_mana(&mut game, &mut id, A, FOREST, 1);
    let seal = object_in(&game, Some(A), ZoneKind::Hand, SEAL);
    let payment = issued(
        &mut game,
        &mut id,
        &MagicCommand::CastSpell { object: seal },
    );
    if let MagicOutcome::SuspendedPayment(_) = payment {
        for viewer in [A, B] {
            view_roundtrip_and_root(&game, viewer, "fear-of-infinity", "entry payment");
        }
        id = game.pending_command_id().unwrap().0;
        let outcome = pay_floating(&mut game, &mut id);
        assert!(
            matches!(outcome, MagicOutcome::Committed(_)),
            "entry payment: {outcome:?}"
        );
    } else {
        assert!(
            matches!(payment, MagicOutcome::Committed(_)),
            "entry cast: {payment:?}"
        );
    }
    for _ in 0..10 {
        if game.pending_object_choice_decision().is_some() {
            return game;
        }
        let out = pass(&mut game, &mut id);
        assert!(
            matches!(
                out,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedObjectChoice(_)
            ),
            "waiting for Eerie choice: {out:?}"
        );
    }
    panic!("printed Eerie did not offer its optional return");
}

#[test]
fn printed_fear_of_infinity_entry_return_decline_and_recast_recipient_roots() {
    let initial = fixture(true);
    for first_viewer in [A, B] {
        view_roundtrip_and_root(&initial, first_viewer, "fear-of-infinity", "initial");
        let base = private_root(&initial, first_viewer);
        let pending = pending_from(base);
        for viewer in [A, B] {
            view_roundtrip_and_root(&pending, viewer, "fear-of-infinity", "optional return");
        }
        let chooser = root(&pending, A).expect("chooser root");
        for answer in [false, true] {
            let mut branch = chooser.clone();
            let command = return_choice(&branch, answer);
            let mut id = branch.pending_command_id().unwrap().0;
            let outcome = issued(&mut branch, &mut id, &command);
            assert!(
                matches!(outcome, MagicOutcome::Committed(_)),
                "return choice: {outcome:?}"
            );
            if !answer {
                object_in(&branch, Some(A), ZoneKind::Graveyard, FEAR);
                for viewer in [A, B] {
                    private_root(&branch, viewer);
                }
                continue;
            }
            object_in(&branch, Some(A), ZoneKind::Hand, FEAR);
            for viewer in [A, B] {
                view_roundtrip_and_root(&branch, viewer, "fear-of-infinity", "returned to hand");
                let mut recast = private_root(&branch, viewer);
                let mut cast_id = 3000;
                tap_mana(&mut recast, &mut cast_id, A, FOREST, 1);
                tap_mana(&mut recast, &mut cast_id, A, ISLAND, 1);
                tap_mana(&mut recast, &mut cast_id, A, SWAMP, 1);
                let fear = object_in(&recast, Some(A), ZoneKind::Hand, FEAR);
                let outcome = issued(
                    &mut recast,
                    &mut cast_id,
                    &MagicCommand::CastSpell { object: fear },
                );
                if let MagicOutcome::SuspendedPayment(_) = outcome {
                    for observer in [A, B] {
                        view_roundtrip_and_root(
                            &recast,
                            observer,
                            "fear-of-infinity",
                            "recast payment",
                        );
                    }
                    cast_id = recast.pending_command_id().unwrap().0;
                    let outcome = pay_floating(&mut recast, &mut cast_id);
                    assert!(
                        matches!(outcome, MagicOutcome::Committed(_)),
                        "payment: {outcome:?}"
                    );
                } else {
                    assert!(
                        matches!(outcome, MagicOutcome::Committed(_)),
                        "cast: {outcome:?}"
                    );
                }
                object_in(&recast, None, ZoneKind::Stack, FEAR);
                for observer in [A, B] {
                    private_root(&recast, observer);
                }
                resolve(&mut recast, &mut cast_id);
                object_in(&recast, None, ZoneKind::Battlefield, FEAR);
                object_in(&recast, Some(A), ZoneKind::Hand, ISLAND);
                object_in(&recast, Some(B), ZoneKind::Hand, BEAR);
                for observer in [A, B] {
                    private_root(&recast, observer);
                }
            }
        }
    }
}

// Replay the same public decisions with only B's concealed hand changed. A's
// graph must not reveal which card B has before, during, or after the recast.
#[test]
fn printed_fear_of_infinity_recast_concealed_hand_twins() {
    let mut games = [fixture(true), fixture(false)];
    assert_eq!(
        games[0].semantic_reference_graph(A).unwrap(),
        games[1].semantic_reference_graph(A).unwrap()
    );
    games = games.map(pending_from);
    assert_eq!(
        games[0].semantic_reference_graph(A).unwrap(),
        games[1].semantic_reference_graph(A).unwrap()
    );
    for game in &mut games {
        let command = return_choice(game, true);
        let mut id = game.pending_command_id().unwrap().0;
        let result = issued(game, &mut id, &command);
        assert!(
            matches!(result, MagicOutcome::Committed(_)),
            "return: {result:?}"
        );
    }
    assert_eq!(
        games[0].semantic_reference_graph(A).unwrap(),
        games[1].semantic_reference_graph(A).unwrap()
    );
    for game in &mut games {
        let mut id = 5000;
        tap_mana(game, &mut id, A, FOREST, 1);
        tap_mana(game, &mut id, A, ISLAND, 1);
        tap_mana(game, &mut id, A, SWAMP, 1);
        let fear = object_in(game, Some(A), ZoneKind::Hand, FEAR);
        let result = issued(game, &mut id, &MagicCommand::CastSpell { object: fear });
        if let MagicOutcome::SuspendedPayment(_) = result {
            id = game.pending_command_id().unwrap().0;
            let result = pay_floating(game, &mut id);
            assert!(
                matches!(result, MagicOutcome::Committed(_)),
                "payment: {result:?}"
            );
        } else {
            assert!(
                matches!(result, MagicOutcome::Committed(_)),
                "cast: {result:?}"
            );
        }
        resolve(game, &mut id);
        object_in(game, None, ZoneKind::Battlefield, FEAR);
    }
    assert_eq!(
        games[0].semantic_reference_graph(A).unwrap(),
        games[1].semantic_reference_graph(A).unwrap()
    );
}

const THEATER: &str = "c46a02db-13d6-477f-9da0-822599470168";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";

fn room_fixture() -> MagicEngine {
    let pack = wire_pack(include_str!("fear-of-infinity-sources.jsonl"));
    let mut rows = vec![
        (FEAR, A, ZoneKind::Graveyard),
        (FEAR, B, ZoneKind::Graveyard),
        (THEATER, A, ZoneKind::Hand),
        (ISLAND, A, ZoneKind::Hand),
        (BEAR, B, ZoneKind::Hand),
    ];
    rows.extend(std::iter::repeat_n((PLAINS, A, ZoneKind::Battlefield), 7));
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
        MatchId([232; 16]),
        [232; 32],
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

fn unlock(game: &mut MagicEngine, id: &mut u64, ordinal: u32) {
    use vizier_magic_wire::AbilityActivation;
    let room = object_in(game, None, ZoneKind::Battlefield, THEATER);
    let out = issued(
        game,
        id,
        &MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: room,
                ability_ordinal: ordinal,
            },
        },
    );
    if let MagicOutcome::SuspendedPayment(_) = out {
        for viewer in [A, B] {
            view_roundtrip_and_root(game, viewer, "fear-of-infinity", "room payment");
        }
        *id = game.pending_command_id().unwrap().0;
        let out = pay_floating(game, id);
        assert!(
            matches!(out, MagicOutcome::Committed(_)),
            "unlock payment: {out:?}"
        );
    } else {
        assert!(matches!(out, MagicOutcome::Committed(_)), "unlock: {out:?}");
    }
}

#[test]
fn printed_fear_of_infinity_full_room_unlock_recipient_roots() {
    let initial = room_fixture();
    for viewer in [A, B] {
        view_roundtrip_and_root(&initial, viewer, "fear-of-infinity", "Room in hand");
        let mut game = private_root(&initial, viewer);
        let mut id = 6000;
        // Cast Prop Room normally. Its entry triggers Eerie; decline that
        // trigger so the later choice can only come from the full unlock.
        tap_mana(&mut game, &mut id, A, PLAINS, 3);
        let room = object_in(&game, Some(A), ZoneKind::Hand, THEATER);
        let out = issued(
            &mut game,
            &mut id,
            &MagicCommand::CastSpell { object: room },
        );
        let MagicOutcome::SuspendedModes(modes) = out else {
            panic!("Room face choice: {out:?}")
        };
        id = game.pending_command_id().unwrap().0;
        let out = issued(
            &mut game,
            &mut id,
            &modes
                .choose_modes(vec![vizier_magic_wire::state::ModeId(2)])
                .unwrap(),
        );
        if let MagicOutcome::SuspendedPayment(_) = out {
            for observer in [A, B] {
                view_roundtrip_and_root(&game, observer, "fear-of-infinity", "Room cast payment");
            }
            id = game.pending_command_id().unwrap().0;
            let out = pay_floating(&mut game, &mut id);
            assert!(
                matches!(out, MagicOutcome::Committed(_)),
                "Room cast payment: {out:?}"
            );
        } else {
            assert!(
                matches!(out, MagicOutcome::Committed(_)),
                "Room cast: {out:?}"
            );
        }
        for _ in 0..10 {
            if game.pending_object_choice_decision().is_some() {
                break;
            }
            let out = pass(&mut game, &mut id);
            assert!(
                matches!(
                    out,
                    MagicOutcome::Committed(_) | MagicOutcome::SuspendedObjectChoice(_)
                ),
                "Room entry: {out:?}"
            );
        }
        for observer in [A, B] {
            view_roundtrip_and_root(&game, observer, "fear-of-infinity", "Room entry choice");
        }
        let command = return_choice(&game, false);
        id = game.pending_command_id().unwrap().0;
        let out = issued(&mut game, &mut id, &command);
        assert!(
            matches!(out, MagicOutcome::Committed(_)),
            "decline entry: {out:?}"
        );
        object_in(&game, Some(A), ZoneKind::Graveyard, FEAR);
        object_in(&game, Some(B), ZoneKind::Graveyard, FEAR);
        for observer in [A, B] {
            view_roundtrip_and_root(&game, observer, "fear-of-infinity", "one door");
        }
        tap_mana(&mut game, &mut id, A, PLAINS, 4);
        unlock(&mut game, &mut id, 1);
        for _ in 0..10 {
            if game.pending_object_choice_decision().is_some() {
                break;
            }
            let out = pass(&mut game, &mut id);
            assert!(
                matches!(
                    out,
                    MagicOutcome::Committed(_) | MagicOutcome::SuspendedObjectChoice(_)
                ),
                "await Room-triggered return: {out:?}"
            );
        }
        assert!(
            game.pending_object_choice_decision().is_some(),
            "full unlock must offer return"
        );
        for observer in [A, B] {
            view_roundtrip_and_root(&game, observer, "fear-of-infinity", "Room return choice");
        }
        for answer in [false, true] {
            let mut chooser = root(&game, A).expect("chooser root at Room return");
            let command = return_choice(&chooser, answer);
            let mut choice_id = chooser.pending_command_id().unwrap().0;
            let out = issued(&mut chooser, &mut choice_id, &command);
            assert!(matches!(out, MagicOutcome::Committed(_)), "return: {out:?}");
            object_in(
                &chooser,
                Some(A),
                if answer {
                    ZoneKind::Hand
                } else {
                    ZoneKind::Graveyard
                },
                FEAR,
            );
            object_in(&chooser, Some(B), ZoneKind::Graveyard, FEAR);
            for observer in [A, B] {
                view_roundtrip_and_root(
                    &chooser,
                    observer,
                    "fear-of-infinity",
                    "Room return complete",
                );
                private_root(&chooser, observer);
            }
        }
    }
}
