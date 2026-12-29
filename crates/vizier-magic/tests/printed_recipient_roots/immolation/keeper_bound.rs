//! The greatest controlled toughness and the creature paying blight are distinct.
use super::{A, B, BEAR, MOUNTAIN, SPELL, SPELL_SOURCE};
use crate::common::{issued, pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, resolve, root, tap_mana};
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{
    CounterKindId, MagicEventKind, ObjectRole, PhaseKind, VariableId, ZoneKind,
};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, ManaPaymentChoice, PuzzleCard, PuzzleSetup,
    VariableSelection,
};

const KEEPERS: &str = "6f2f4c31-74dc-4a52-96ad-94c3d51398d1";
const DREADMAW: &str = "08c7db90-c0cf-4482-b7ee-bb033e5996d2";
const SUPPORT: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cards/supported-playtest.jsonl"
));

fn printed(source: &str, oracle: &str) -> String {
    let rows = source
        .lines()
        .filter(|line| line.contains(oracle))
        .filter(|line| {
            let value: serde_json::Value = serde_json::from_str(line).expect("printed source row");
            value["oracle_id"].as_str() == Some(oracle)
        })
        .collect::<Vec<_>>();
    assert_eq!(rows.len(), 1, "one printed source for {oracle}");
    rows[0].to_owned()
}

fn setup(keepers: bool, bears: bool) -> MagicEngine {
    let common = include_str!("../mishra-command-sources.jsonl");
    let source = [
        serde_json::to_string(
            &vizier_content_magic_compiler::decode_scryfall_json_line(SPELL_SOURCE)
                .expect("supplied printed Soul Immolation"),
        )
        .unwrap(),
        printed(common, BEAR),
        printed(common, MOUNTAIN),
        printed(SUPPORT, KEEPERS),
        printed(SUPPORT, DREADMAW),
    ]
    .join("\n");
    let pack = wire_pack(&source);
    let mut rows = vec![
        (SPELL, A, ZoneKind::Hand),
        (DREADMAW, B, ZoneKind::Battlefield),
        (BEAR, B, ZoneKind::Battlefield),
    ];
    if keepers {
        rows.push((KEEPERS, A, ZoneKind::Battlefield));
    }
    if bears {
        rows.push((BEAR, A, ZoneKind::Battlefield));
    }
    rows.extend(std::iter::repeat_n((MOUNTAIN, A, ZoneKind::Battlefield), 5));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n(
            (MOUNTAIN, player, ZoneKind::Library),
            4,
        ));
    }
    let cards = rows
        .into_iter()
        .map(|(oracle, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).expect("printed definition"),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([237; 16]),
        [237; 32],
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
    tap_mana(&mut game, &mut id, A, MOUNTAIN, 5);
    game
}

fn controlled(game: &MagicEngine, oracle: &str, controller: PlayerId) -> ObjectId {
    let definition = game.card_pack().id_for_oracle(oracle).unwrap();
    let flow = game.state().active_flow_context().unwrap();
    flow.objects_in(flow.location(ZoneKind::Battlefield, None).unwrap())
        .unwrap()
        .iter()
        .copied()
        .find(|object| {
            let state = flow.objects().find(|(id, _)| id == object).unwrap().1;
            state
                .representation
                .card_like()
                .and_then(vizier_magic_wire::state::CardLikeRepresentation::card_definition)
                == Some(definition)
                && game.current_characteristics(*object).unwrap().controller == Some(controller)
        })
        .expect("controlled printed permanent")
}

fn begin(game: &mut MagicEngine, id: &mut u64) {
    let object = object_in(game, Some(A), ZoneKind::Hand, SPELL);
    let result = issued(game, id, A, &MagicCommand::CastSpell { object });
    assert!(
        matches!(result, MagicOutcome::SuspendedVariables(_)),
        "{result:?}"
    );
}

fn life(game: &MagicEngine, player: PlayerId) -> i64 {
    game.state().root_instance().players[&player].life.get()
}

fn marked(game: &MagicEngine, object: ObjectId) -> i64 {
    let flow = game.state().active_flow_context().unwrap();
    let state = flow.objects().find(|(id, _)| *id == object).unwrap().1;
    let ObjectRole::Permanent(permanent) = &state.role else {
        panic!("permanent")
    };
    permanent.damage.marked.get()
}

#[test]
fn greatest_toughness_and_distinct_payer_survive_recipient_roots() {
    // The second case is an independent lawful control without Keepers.
    for (keepers, x, maximum) in [(true, 4_i64, 4_i64), (false, 1_i64, 2_i64)] {
        let original = setup(keepers, true);
        for initial_recipient in [A, B] {
            view_roundtrip_and_root(&original, initial_recipient, "immolation-bound", "initial");
            let mut game = root(&original, initial_recipient).expect("initial recipient root");
            let mut id = 3000 + u64::from(initial_recipient.0) * 100;
            begin(&mut game, &mut id);
            for viewer in [A, B] {
                view_roundtrip_and_root(&game, viewer, "immolation-bound", "X choice");
            }
            let mut game = root(&game, A).expect("chooser root");
            let choice = game.pending_variable_decision().expect("X choice");
            assert_eq!(choice.variables[0].maximum.get(), maximum);
            assert!(choice.choose_x(x.into()).is_some());
            assert!(choice.choose_x((maximum + 1).into()).is_none());
            let mut rejected = game.clone();
            let before = rejected.state().clone();
            let before_batches = rejected.batches().len();
            let mut pending_id = rejected.pending_command_id().unwrap().0;
            let forged = MagicCommand::ChooseVariables {
                decision_id: choice.id,
                decision_revision: choice.expected_revision,
                variables: vec![VariableSelection {
                    variable: VariableId(0),
                    value: (maximum + 1).into(),
                }],
            };
            assert!(matches!(
                submit(&mut rejected, &mut pending_id, A, forged),
                MagicOutcome::Rejected(_)
            ));
            assert_eq!(rejected.state(), &before);
            assert_eq!(rejected.batches().len(), before_batches);

            id = game.pending_command_id().unwrap().0;
            let result = issued(&mut game, &mut id, A, &choice.choose_x(x.into()).unwrap());
            assert!(
                matches!(result, MagicOutcome::SuspendedPayment(_)),
                "{result:?}"
            );
            for viewer in [A, B] {
                view_roundtrip_and_root(&game, viewer, "immolation-bound", "payment choice");
            }
            let mut game = root(&game, A).expect("payer root");
            let payer = controlled(&game, BEAR, A);
            let enemy = controlled(&game, DREADMAW, B);
            let opposing_bears = controlled(&game, BEAR, B);
            let payment = game.pending_payment().expect("payment continuation");
            assert_eq!(payment.player, A);
            assert!(payment.sacrifices.contains(&payer));
            assert!(!payment.sacrifices.contains(&enemy));
            assert!(!payment.sacrifices.contains(&opposing_bears));
            let mut invalid = vec![
                enemy,
                opposing_bears,
                object_in(&game, None, ZoneKind::Battlefield, MOUNTAIN),
            ];
            if keepers {
                let protected = controlled(&game, KEEPERS, A);
                assert!(!payment.sacrifices.contains(&protected));
                invalid.push(protected);
            }
            for wrong in invalid {
                let mut attempt = game.clone();
                let before = attempt.state().clone();
                let count = attempt.batches().len();
                let mut pending_id = attempt.pending_command_id().unwrap().0;
                let forged = MagicCommand::ChoosePayment {
                    decision_id: payment.id,
                    decision_revision: payment.expected_revision,
                    choice: ManaPaymentChoice::AutoPay {
                        sacrifices: vec![wrong],
                    },
                };
                assert!(matches!(
                    submit(&mut attempt, &mut pending_id, A, forged),
                    MagicOutcome::Rejected(_)
                ));
                assert_eq!(attempt.state(), &before);
                assert_eq!(attempt.batches().len(), count);
            }
            let before_batches = game.batches().len();
            id = game.pending_command_id().unwrap().0;
            super::payment::pay_blight(&mut game, &mut id, &payment, payer);
            let changes = game.batches()[before_batches..].iter().flat_map(|batch| &batch.events)
                .filter(|event| matches!(&event.kind,
                    MagicEventKind::ObjectCounterChanged { object, kind, before, after, .. }
                    if *object == payer && *kind == CounterKindId(6) && before.get() == 0 && after.get() == x))
                .count();
            assert_eq!(changes, 1, "one committed blight payment");
            assert_eq!((life(&game, A), life(&game, B)), (20, 20));
            object_in(&game, None, ZoneKind::Stack, SPELL);
            if x == 4 {
                object_in(&game, Some(A), ZoneKind::Graveyard, BEAR);
                assert_eq!(marked(&game, controlled(&game, KEEPERS, A)), 0);
            } else {
                assert_eq!(
                    game.current_characteristics(payer)
                        .unwrap()
                        .toughness
                        .unwrap()
                        .get(),
                    1
                );
            }
            for viewer in [A, B] {
                view_roundtrip_and_root(&game, viewer, "immolation-bound", "paid spell");
                let mut resolved = root(&game, viewer).expect("paid recipient root");
                let mut next = id + 1000 + u64::from(viewer.0) * 100;
                resolve(&mut resolved, &mut next);
                assert_eq!((life(&resolved, A), life(&resolved, B)), (20, 20 - x));
                let enemy = controlled(&resolved, DREADMAW, B);
                assert_eq!(marked(&resolved, enemy), x);
                object_in(&resolved, Some(A), ZoneKind::Graveyard, SPELL);
                if x == 4 {
                    object_in(&resolved, Some(A), ZoneKind::Graveyard, BEAR);
                    object_in(&resolved, Some(B), ZoneKind::Graveyard, BEAR);
                    assert_eq!(marked(&resolved, controlled(&resolved, KEEPERS, A)), 0);
                } else {
                    assert_eq!(marked(&resolved, controlled(&resolved, BEAR, B)), 1);
                    assert_eq!(
                        resolved
                            .current_characteristics(controlled(&resolved, BEAR, A))
                            .unwrap()
                            .toughness
                            .unwrap()
                            .get(),
                        1
                    );
                }
                for observer in [A, B] {
                    view_roundtrip_and_root(
                        &resolved,
                        observer,
                        "immolation-bound",
                        "resolved spell",
                    );
                }
            }
        }
    }
}

#[test]
fn keepers_alone_cannot_pay_positive_blight_from_either_root() {
    let original = setup(true, false);
    for viewer in [A, B] {
        view_roundtrip_and_root(&original, viewer, "immolation-no-payer", "initial");
        let mut game = root(&original, viewer).expect("initial recipient root");
        let mut id = 5000 + u64::from(viewer.0) * 100;
        begin(&mut game, &mut id);
        for observer in [A, B] {
            view_roundtrip_and_root(&game, observer, "immolation-no-payer", "X choice");
        }
        let mut game = root(&game, A).expect("chooser root");
        let choice = game.pending_variable_decision().expect("X choice");
        assert!(choice.choose_x(1_i64.into()).is_none());
        let before = game.state().clone();
        let count = game.batches().len();
        id = game.pending_command_id().unwrap().0;
        let forged = MagicCommand::ChooseVariables {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            variables: vec![VariableSelection {
                variable: VariableId(0),
                value: 1_i64.into(),
            }],
        };
        assert!(matches!(
            submit(&mut game, &mut id, A, forged),
            MagicOutcome::Rejected(_)
        ));
        assert_eq!(game.state(), &before);
        assert_eq!(game.batches().len(), count);
        assert_eq!((life(&game, A), life(&game, B)), (20, 20));
    }
}
