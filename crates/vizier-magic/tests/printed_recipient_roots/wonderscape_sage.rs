//! The paid land return remains available to the resolving ability in recipient roots.
use crate::common::{
    issued_payment_with_picks, pass, region, submit, view_roundtrip_and_root, wire_pack,
};
use crate::knight::{object_in, root};
use vizier_core::{ClientCommandId, Hash256, MatchId, PlayerId};
use vizier_magic_wire::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup,
    ViewerProjection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SAGE: &str = "99994c36-21ec-4a28-b850-d3f2ba8b7f19";
const DESERT: &str = "195107ad-879d-4b02-a44a-a3ba70fedf88";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const SOURCE: &str = r#"{"oracle_id":"99994c36-21ec-4a28-b850-d3f2ba8b7f19","name":"Wonderscape Sage","layout":"normal","mana_cost":"{1}{U}","type_line":"Creature — Moonfolk Wizard","oracle_text":"Flying\n{T}, Return a land you control to its owner's hand: Draw a card. Then discard a card unless that land had a nonbasic land type.","power":"1","toughness":"3","keywords":["Flying"],"colors":["U"],"color_identity":["U"],"games":["paper"],"set":"m3c","collector_number":"49"}
{"oracle_id":"195107ad-879d-4b02-a44a-a3ba70fedf88","name":"Desert","layout":"normal","mana_cost":"","type_line":"Land — Desert","oracle_text":"{T}: Add {C}.\n{T}: This land deals 1 damage to target attacking creature. Activate only during the end of combat step.","keywords":[],"colors":[],"color_identity":[],"games":["paper"],"set":"TSB","collector_number":"118"}
{"oracle_id":"56719f6a-1a6c-4c0a-8d21-18f7d7350b68","name":"Swamp","layout":"normal","mana_cost":"","type_line":"Basic Land — Swamp","oracle_text":"({T}: Add {B}.)","keywords":[],"colors":[],"color_identity":["B"],"games":["paper"],"set":"2ed","collector_number":"294"}
{"oracle_id":"14c8f55d-d177-4c25-a931-ebeb9e6062a0","name":"Grizzly Bears","layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Bear","oracle_text":"","power":"2","toughness":"2","keywords":[],"colors":["G"],"color_identity":["G"],"games":["paper"],"set":"2ed","collector_number":"200"}"#;

fn fixture(land: &str) -> (MagicEngine, u64) {
    let pack = wire_pack(SOURCE);
    let mut rows = vec![
        (SAGE, A, ZoneKind::Battlefield),
        (land, A, ZoneKind::Battlefield),
        (BEAR, A, ZoneKind::Hand),
        (SWAMP, B, ZoneKind::Hand),
    ];
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((BEAR, player, ZoneKind::Library), 4));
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
    (game, id)
}

fn assert_observer_redacted(game: &MagicEngine) {
    let cursor = ObservationCursor::new(
        StreamScope {
            session: game.match_id().0,
            recipient: B,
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
        .player_view(
            &mut ViewerProjection::for_player_view(B, 7),
            cursor,
            |player, kind| {
                Some(vizier_magic_wire::SemanticLocation {
                    region: vizier_magic_wire::SemanticRegionHandle(
                        u64::from(player.0) * 10 + kind as u64 + 1,
                    ),
                    container: None,
                })
            },
        )
        .unwrap();
    let decoded = vizier_magic_wire::decode_player_view(
        &vizier_magic_wire::encode_player_view(&view).unwrap(),
        game.card_pack(),
    )
    .unwrap();
    assert_eq!(view, decoded);
    let graph = decoded.recipient().graph();
    assert!(graph.visible_other_hands.is_empty());
    if let Some(choice) = &graph.pending_object_group {
        assert!(choice.candidates.is_empty());
    }
    if let Some(choice) = &graph.pending_object_choice {
        assert!(choice.candidates.is_empty());
    }
}

fn discard_command(game: &MagicEngine, valid: bool) -> MagicCommand {
    let selected = if valid {
        object_in(game, Some(A), ZoneKind::Hand, BEAR)
    } else {
        object_in(game, None, ZoneKind::Battlefield, SAGE)
    };
    if let Some(choice) = game.pending_object_group_decision() {
        assert_eq!(choice.player, A);
        MagicCommand::ChooseObjectGroup {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            objects: vec![selected],
        }
    } else {
        let choice = game
            .pending_object_choice_decision()
            .expect("private discard choice");
        assert_eq!(choice.player, A);
        MagicCommand::ChooseObject {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            object: selected,
        }
    }
}

#[test]
fn printed_wonderscape_sage_paid_return_and_private_discard_survive_recipient_roots() {
    for (land, discard) in [(DESERT, false), (SWAMP, true)] {
        let (mut game, mut id) = fixture(land);
        for viewer in [A, B] {
            view_roundtrip_and_root(&game, viewer, "wonderscape-sage", "initial");
        }
        let sage = object_in(&game, None, ZoneKind::Battlefield, SAGE);
        let outcome = submit(
            &mut game,
            &mut id,
            A,
            MagicCommand::ActivateAbility {
                activation: AbilityActivation {
                    source: sage,
                    ability_ordinal: 1,
                },
            },
        );
        let MagicOutcome::SuspendedPayment(_) = outcome else {
            panic!("return payment: {outcome:?}")
        };
        for viewer in [A, B] {
            view_roundtrip_and_root(&game, viewer, "wonderscape-sage", "payment");
        }
        let mut payer = root(&game, A).expect("payer root");
        let payment = payer.pending_payment().expect("return payment");
        let payment_id = payer.pending_command_id().unwrap();
        let returned_land = object_in(&payer, None, ZoneKind::Battlefield, land);
        issued_payment_with_picks(
            &mut payer,
            &payment,
            ClientCommandId(payment_id.0),
            &[returned_land],
        );
        object_in(&payer, Some(A), ZoneKind::Hand, land);
        assert_eq!(region(&payer, A, ZoneKind::Hand).len(), 2);
        for viewer in [A, B] {
            view_roundtrip_and_root(&payer, viewer, "wonderscape-sage", "paid");
            let mut branch = root(&payer, viewer).expect("paid ability root");
            let mut bid = 3000;
            assert!(matches!(
                pass(&mut branch, &mut bid),
                MagicOutcome::Committed(_)
            ));
            let result = pass(&mut branch, &mut bid);
            assert_eq!(region(&branch, A, ZoneKind::Library).len(), 3);
            if !discard {
                assert!(
                    matches!(result, MagicOutcome::Committed(_)),
                    "nonbasic subtype skips discard: {result:?}"
                );
                assert_eq!(region(&branch, A, ZoneKind::Hand).len(), 3);
                assert!(region(&branch, A, ZoneKind::Graveyard).is_empty());
                for recipient in [A, B] {
                    view_roundtrip_and_root(&branch, recipient, "wonderscape-sage", "resolved");
                }
                continue;
            }
            // The draw commits before the private discard is answered.
            assert!(matches!(result, MagicOutcome::Committed(_)));
            assert!(
                branch.pending_object_group_decision().is_some()
                    || branch.pending_object_choice_decision().is_some()
            );
            assert_eq!(region(&branch, A, ZoneKind::Hand).len(), 3);
            assert_observer_redacted(&branch);
            for recipient in [A, B] {
                view_roundtrip_and_root(&branch, recipient, "wonderscape-sage", "discard");
            }
            let mut chooser = root(&branch, A).expect("chooser root");
            let invalid = discard_command(&chooser, false);
            let before = chooser.state().canonical_hash();
            // The Sage is visible and can be bound, but is not in hand.
            // The command must be rejected without consuming the choice.
            let mut cid = chooser.pending_command_id().unwrap().0;
            let fence = chooser.player_view_fence();
            assert!(matches!(
                crate::common::issued(&mut chooser, &mut cid, A, &invalid),
                MagicOutcome::Rejected(_)
            ));
            assert!(chooser.player_view_fence() == fence);
            assert_eq!(chooser.state().canonical_hash(), before);
            let valid = discard_command(&chooser, true);
            assert!(matches!(
                crate::common::issued(&mut chooser, &mut cid, A, &valid),
                MagicOutcome::Committed(_)
            ));
            assert_eq!(region(&chooser, A, ZoneKind::Hand).len(), 2);
            object_in(&chooser, Some(A), ZoneKind::Graveyard, BEAR);
            for recipient in [A, B] {
                view_roundtrip_and_root(&chooser, recipient, "wonderscape-sage", "discarded");
            }
        }
        let _ = payment;
    }
}
