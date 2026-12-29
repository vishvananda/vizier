//! Printed graveyard-only mana across independent recipient roots.
use crate::common::{issued_payment, pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, root_with_graph, tap_mana};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::{ManaKind, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    CommandRejection, MagicCommand, MagicEngine, MagicOutcome, ManaAbilityActivation, PuzzleCard,
    PuzzleSetup, ViewerProjection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const LORD: &str = "3a25d1e2-63d8-4a93-b0ce-f9307736b3f9";
const THINK: &str = "fa85c5a2-8e83-4624-a35a-a0bbf17ecbb4";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";

fn fixture(zone: ZoneKind) -> MagicEngine {
    let pack = wire_pack(include_str!("lord-mana-sources.jsonl"));
    let mut rows = vec![
        (LORD, A, ZoneKind::Battlefield),
        (ISLAND, A, ZoneKind::Battlefield),
        (THINK, A, zone),
        (ISLAND, A, ZoneKind::Hand),
        (THINK, B, ZoneKind::Hand),
    ];
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((ISLAND, player, ZoneKind::Library), 4));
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
        MatchId([220; 16]),
        [220; 32],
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

fn root(game: &MagicEngine, viewer: PlayerId) -> MagicEngine {
    let own = if viewer == A { ISLAND } else { THINK };
    let definition = game.card_pack().id_for_oracle(own).unwrap();
    root_with_graph(game, viewer, |graph| {
        assert!(graph.visible_other_hands.is_empty());
        assert!(
            graph
                .recipient_hand
                .iter()
                .any(|row| row.definition == definition)
        );
    })
    .expect("independent wire-round-tripped recipient root")
}

// The host accepts only the issuing recipient's serialized capability.
fn issue(game: &mut MagicEngine, id: &mut u64, command: &MagicCommand) -> MagicOutcome {
    let mut projection = ViewerProjection::for_player_view(A, 7);
    let fence = game.player_view_fence();
    let action = game
        .player_view_action_for_command(&mut projection, A, command)
        .expect("acting recipient action");
    let bytes = vizier_magic_wire::encode_recipient_action(&action);
    let decoded = vizier_magic_wire::decode_recipient_action(&bytes).unwrap();
    assert_eq!(decoded, action);
    let before = game.state().clone();
    assert!(
        game.player_view_dispatch_at(
            &fence,
            &mut ViewerProjection::for_player_view(B, 7),
            &decoded,
            ActorId(102),
            ClientCommandId(*id)
        )
        .is_err()
    );
    assert_eq!(game.state(), &before);
    let (meta, bound) = game
        .player_view_dispatch_at(
            &fence,
            &mut projection,
            &decoded,
            ActorId(101),
            ClientCommandId(*id),
        )
        .expect("acting recipient dispatch");
    assert_eq!(&bound, command);
    let outcome = game.submit(meta, bound);
    if matches!(outcome, MagicOutcome::Committed(_)) {
        *id += 1;
        let after = game.state().clone();
        assert!(
            game.player_view_dispatch_at(
                &fence,
                &mut projection,
                &decoded,
                ActorId(101),
                ClientCommandId(*id)
            )
            .is_err(),
            "stale fence must refuse replay"
        );
        assert_eq!(game.state(), &after);
    }
    outcome
}

fn make_mana(game: &mut MagicEngine, id: &mut u64) {
    let definition = game.card_pack().id_for_oracle(LORD).unwrap();
    let abilities = game.card_pack().mana_ability_definitions(definition);
    assert_eq!(abilities.len(), 1, "printed Lord has one mana ability");
    let ordinal = abilities[0].ordinal;
    for expected in [19, 18] {
        let lord = object_in(game, None, ZoneKind::Battlefield, LORD);
        let out = issue(
            game,
            id,
            &MagicCommand::ActivateManaAbility {
                activation: ManaAbilityActivation {
                    source: lord,
                    ability_ordinal: ordinal,
                    mana_kind: None,
                    counters_removed: None,
                    sacrifice: None,
                },
            },
        );
        assert!(
            matches!(out, MagicOutcome::Committed(_)),
            "life payment: {out:?}"
        );
        let player = &game.state().root_instance().players[&A];
        assert_eq!(player.life.get(), expected);
        assert_eq!(
            player
                .mana
                .iter()
                .filter(|unit| unit.kind == ManaKind::Colorless)
                .map(|unit| unit.amount.get())
                .sum::<i64>(),
            20 - expected
        );
    }
    tap_mana(game, id, A, ISLAND, 1);
}

#[test]
fn lord_printed_mana_from_graveyard_and_refusal_from_hand() {
    for zone in [ZoneKind::Graveyard, ZoneKind::Hand] {
        let original = fixture(zone);
        for viewer in [A, B] {
            let mut game = root(&original, viewer);
            let mut id = 1000 + u64::from(viewer.0) * 100;
            make_mana(&mut game, &mut id);
            for observer in [A, B] {
                let _ = root(&game, observer);
            }
            let card = object_in(&game, Some(A), zone, THINK);
            let command = MagicCommand::CastSpell { object: card };
            if zone == ZoneKind::Hand {
                let before = game.state().clone();
                assert!(
                    game.player_view_action_for_command(
                        &mut ViewerProjection::for_player_view(B, 7),
                        B,
                        &command
                    )
                    .is_err(),
                    "opponent cannot bind a hidden hand card"
                );
                let outcome = submit(&mut game, &mut id, A, command);
                assert!(
                    matches!(outcome, MagicOutcome::Rejected(CommandRejection::CannotPay)),
                    "graveyard-only mana cannot pay for the hand cast: {outcome:?}"
                );
                assert_eq!(game.state(), &before);
                object_in(&game, Some(A), ZoneKind::Hand, THINK);
                for observer in [A, B] {
                    let _ = root(&game, observer);
                }
                continue;
            }
            let outcome = issue(&mut game, &mut id, &command);
            let MagicOutcome::SuspendedPayment(payment) = outcome else {
                panic!("flashback must offer payment: {outcome:?}");
            };
            for observer in [A, B] {
                view_roundtrip_and_root(&game, observer, "lord-mana", "flashback-payment");
            }
            id = game.pending_command_id().unwrap().0;
            let outcome = issued_payment(&mut game, &payment, ClientCommandId(id));
            assert!(matches!(outcome, MagicOutcome::Committed(_)));
            id += 1;
            assert!(
                game.state().root_instance().players[&A].mana.is_empty(),
                "flashback {{2}}{{U}} consumes both restricted units and the Island"
            );
            object_in(&game, None, ZoneKind::Stack, THINK);
            for observer in [A, B] {
                let _ = root(&game, observer);
            }
            assert!(matches!(
                pass(&mut game, &mut id),
                MagicOutcome::Committed(_)
            ));
            assert!(matches!(
                pass(&mut game, &mut id),
                MagicOutcome::Committed(_)
            ));
            object_in(&game, None, ZoneKind::Exile, THINK);
            for observer in [A, B] {
                let _ = root(&game, observer);
            }
        }
    }
}
