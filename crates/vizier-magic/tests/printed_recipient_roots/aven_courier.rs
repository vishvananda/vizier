//! Printed Aven Courier: announced target, then donor and counter-kind choices.
use crate::common::{pass, wire_pack};
use crate::knight::{object_in, root, root_with_graph};
use vizier_content_magic::CounterKind;
use vizier_core::{ActorId, ClientCommandId, MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{DecisionValue, StepKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target, ViewerProjection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const COURIER: &str = "a01746f3-8e6f-47ce-a95b-e44556d1f73e";
const DONOR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const RECIPIENT: &str = "342199e0-15b6-4824-83da-25caef2592b3";
const OPPONENT: &str = "e1ca5c24-bbd8-4eed-bb2b-17163f90e72b";
const PRINTED: &str = r#"{"id":"7bb0e478-c359-4523-a1e1-ba711a8cb8e0","oracle_id":"a01746f3-8e6f-47ce-a95b-e44556d1f73e","name":"Aven Courier","original_set_codes":[],"layout":"normal","mana_cost":"{1}{U}","type_line":"Creature — Bird Advisor","oracle_text":"Flying\nWhenever this creature attacks, choose a counter on a permanent you control. Put a counter of that kind on target permanent you control if it doesn't have a counter of that kind on it.","power":"1","toughness":"1","loyalty":null,"defense":null,"keywords":["Flying"],"produced_mana":null,"colors":["U"],"color_identity":["U"],"color_indicator":null,"games":["paper","mtgo"],"set":"ncc","collector_number":"22","scryfall_uri":null,"all_parts":[],"card_faces":[]}"#;

fn fixture(has_counter: bool) -> MagicEngine {
    let sources = format!("{}\n{}", include_str!("training-sources.jsonl"), PRINTED);
    let pack = wire_pack(&sources);
    let mut rows = vec![
        (COURIER, A, ZoneKind::Battlefield, u32::from(has_counter)),
        (DONOR, A, ZoneKind::Battlefield, u32::from(has_counter)),
        (RECIPIENT, A, ZoneKind::Battlefield, 0),
        (OPPONENT, B, ZoneKind::Battlefield, 1),
        (RECIPIENT, A, ZoneKind::Hand, 0),
        (DONOR, B, ZoneKind::Hand, 0),
    ];
    for player in [A, B] {
        rows.extend(std::iter::repeat_n(
            (DONOR, player, ZoneKind::Library, 0),
            4,
        ));
    }
    let cards = rows
        .into_iter()
        .map(|(oracle, owner, zone, plus_one_counters)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters,
            attached_to: None,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([153; 16]),
        [153; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    for _ in 0..30 {
        if game.state().active_flow_context().unwrap().flow().turn.step
            == Some(StepKind::DeclareAttackers)
        {
            return game;
        }
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    panic!("declare attackers step");
}

fn object(game: &MagicEngine, oracle: &str) -> ObjectId {
    object_in(game, None, ZoneKind::Battlefield, oracle)
}

fn counters(game: &MagicEngine, oracle: &str) -> i64 {
    let object = object(game, oracle);
    let flow = game.state().active_flow_context().unwrap();
    let state = flow.objects().find(|(id, _)| *id == object).unwrap().1;
    state
        .counters
        .get(&vizier_magic_wire::counter_kind_id(
            CounterKind::PlusOnePlusOne,
        ))
        .map_or(0, |count| count.get())
}

// Encode the exact offered response, bind it for the authority, and verify
// the other recipient and the original fence cannot dispatch it.
fn answer(game: &mut MagicEngine, command: &MagicCommand) -> MagicOutcome {
    let mut projection = ViewerProjection::for_player_view(A, 7);
    let fence = game.player_view_fence();
    let action = game
        .player_view_action_for_command(&mut projection, A, command)
        .unwrap();
    let bytes = vizier_magic_wire::encode_recipient_action(&action);
    let decoded = vizier_magic_wire::decode_recipient_action(&bytes).unwrap();
    assert_eq!(action, decoded);
    let id = game.pending_command_id().unwrap();
    assert!(
        game.player_view_dispatch_at(
            &fence,
            &mut ViewerProjection::for_player_view(B, 7),
            &decoded,
            ActorId(102),
            id
        )
        .is_err()
    );
    let (meta, rebound) = game
        .player_view_dispatch_at(&fence, &mut projection, &decoded, ActorId(101), id)
        .unwrap();
    assert_eq!(&rebound, command);
    let result = game.submit(meta, rebound);
    let before = game.state().canonical_hash();
    assert!(
        game.player_view_dispatch_at(
            &fence,
            &mut projection,
            &decoded,
            ActorId(101),
            ClientCommandId(id.0 + 1)
        )
        .is_err()
    );
    assert_eq!(game.state().canonical_hash(), before);
    result
}

fn attack_and_target(game: &mut MagicEngine, target: &str) {
    let mut id = 200;
    let attack = MagicCommand::DeclareAttackers {
        attackers: vec![object(game, COURIER)],
        defender: B,
        bands: Vec::new(),
        attacker_defenders: Vec::new(),
    };
    let outcome = crate::common::issued(game, &mut id, A, &attack);
    assert!(
        matches!(
            outcome,
            MagicOutcome::Committed(_) | MagicOutcome::Suspended(_)
        ),
        "{outcome:?}"
    );
    for _ in 0..4 {
        if game.pending_target_decision().is_some() {
            break;
        }
        let outcome = pass(game, &mut id);
        assert!(
            matches!(
                outcome,
                MagicOutcome::Committed(_) | MagicOutcome::Suspended(_)
            ),
            "{outcome:?}"
        );
    }
    let choice = game
        .pending_target_decision()
        .expect("target chosen at trigger placement");
    assert_eq!(choice.authority, A);
    assert!(
        choice
            .choose_single(Target::Object(object(game, OPPONENT)))
            .is_none()
    );
    let command = choice
        .choose_single(Target::Object(object(game, target)))
        .unwrap();
    let outcome = answer(game, &command);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

fn resolve_to_choice(game: &mut MagicEngine) {
    let mut id = 300;
    for _ in 0..4 {
        if game.pending_object_group_decision().is_some() {
            return;
        }
        let outcome = pass(game, &mut id);
        assert!(
            matches!(
                outcome,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedObjectGroup(_)
            ),
            "{outcome:?}"
        );
    }
}

#[test]
fn aven_courier_printed_choices_and_recipient_roots() {
    for target in [RECIPIENT, DONOR] {
        let mut live = fixture(true);
        for viewer in [A, B] {
            root_with_graph(&live, viewer, |graph| {
                assert!(graph.visible_other_hands.is_empty());
            })
            .expect("initial private view and independent root");
        }
        attack_and_target(&mut live, target);
        for viewer in [A, B] {
            let mut resolving = root(&live, viewer).expect("announced trigger root");
            resolve_to_choice(&mut resolving);
            for recipient in [A, B] {
                crate::common::view_roundtrip_and_root(
                    &resolving,
                    recipient,
                    "Aven Courier",
                    "donor choice",
                );
            }
            {
                let donor_viewer = A;
                let mut donor_root = root(&resolving, donor_viewer).expect("donor choice root");
                let choice = donor_root
                    .pending_object_group_decision()
                    .expect("donor choice");
                assert_eq!((choice.player, choice.authority), (A, A));
                let donor = object(&donor_root, DONOR);
                assert_eq!((choice.minimum, choice.maximum), (1, 1));
                assert!(choice.choose(Vec::new()).is_none());
                assert_eq!(choice.candidates.len(), 2);
                assert!(choice.candidates.contains(&donor));
                assert!(choice.candidates.contains(&object(&donor_root, COURIER)));
                assert!(!choice.candidates.contains(&object(&donor_root, OPPONENT)));
                let command = choice.choose(vec![donor]).unwrap();
                let outcome = answer(&mut donor_root, &command);
                assert!(
                    matches!(outcome, MagicOutcome::SuspendedValueChoice(_)),
                    "{outcome:?}"
                );
                for recipient in [A, B] {
                    crate::common::view_roundtrip_and_root(
                        &donor_root,
                        recipient,
                        "Aven Courier",
                        "kind choice",
                    );
                }
                {
                    let kind_viewer = A;
                    let mut kind_root =
                        root(&donor_root, kind_viewer).expect("counter-kind choice root");
                    let choice = kind_root
                        .pending_value_decision()
                        .expect("counter kind choice");
                    assert_eq!((choice.player, choice.authority), (A, A));
                    let kind = DecisionValue::CounterKind(vizier_magic_wire::counter_kind_id(
                        CounterKind::PlusOnePlusOne,
                    ));
                    assert_eq!(choice.candidates, vec![kind]);
                    let command = MagicCommand::ChooseValue {
                        decision_id: choice.id,
                        decision_revision: choice.expected_revision,
                        value: kind,
                    };
                    let outcome = answer(&mut kind_root, &command);
                    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
                    assert_eq!(counters(&kind_root, DONOR), 1);
                    assert_eq!(
                        counters(&kind_root, RECIPIENT),
                        i64::from(target == RECIPIENT)
                    );
                    assert_eq!(counters(&kind_root, OPPONENT), 1);
                    for final_viewer in [A, B] {
                        let final_root = root(&kind_root, final_viewer).expect("resolved root");
                        assert_eq!(
                            counters(&final_root, RECIPIENT),
                            i64::from(target == RECIPIENT)
                        );
                        assert_eq!(counters(&final_root, DONOR), 1);
                    }
                }
            }
        }
    }
}

#[test]
fn aven_courier_no_controlled_counter_opens_no_resolution_choice() {
    let mut game = fixture(false);
    attack_and_target(&mut game, RECIPIENT);
    for viewer in [A, B] {
        let mut resumed = root(&game, viewer).expect("trigger root");
        let mut id = 500;
        for _ in 0..2 {
            let outcome = pass(&mut resumed, &mut id);
            assert!(
                matches!(outcome, MagicOutcome::Committed(_)),
                "no donor choice: {outcome:?}"
            );
        }
        assert!(resumed.pending_object_group_decision().is_none());
        assert!(resumed.pending_value_decision().is_none());
        assert_eq!(counters(&resumed, RECIPIENT), 0);
        assert_eq!(counters(&resumed, OPPONENT), 1);
    }
}
