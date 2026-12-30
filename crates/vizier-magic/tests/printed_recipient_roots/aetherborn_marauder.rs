//! The printed entry trigger moves only +1/+1 counters from other controlled permanents.
use crate::common::{finish_payment, issued, pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, resolve, root, tap_mana};
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{CounterKindId, DecisionValue, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, ManaPaymentChoice, PuzzleCard,
    PuzzleSetup, SimulationError, ViewerProjection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const MARAUDER: &str = "ff6427f6-d2b1-4e33-984d-c06bd15d7c2c";
const GIANT: &str = "342199e0-15b6-4824-83da-25caef2592b3";
const BAUBLE: &str = "17dbbca3-ac1c-4d4e-9618-3e66ac3ccd24";
const SHIP: &str = "dfe8f77a-cc26-438b-92ae-2ca7a91f813b";
const OPPONENT: &str = "fcb2a95b-cef0-4b29-8b2b-538f380aff2b";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";
// OTC 125, from the supplied printing. The rest of the fixture uses existing printed sources.
const PRINTING: &str = r#"{"id":"4c861a13-4e02-41fb-a2c0-29d3a7ae3922","oracle_id":"ff6427f6-d2b1-4e33-984d-c06bd15d7c2c","name":"Aetherborn Marauder","original_set_codes":[],"layout":"normal","mana_cost":"{3}{B}","type_line":"Creature — Aetherborn Rogue","oracle_text":"Flying, lifelink\nWhen this creature enters, move any number of +1/+1 counters from other permanents you control onto this creature.","power":"2","toughness":"2","loyalty":null,"defense":null,"keywords":["Flying","Lifelink"],"produced_mana":null,"colors":["B"],"color_identity":["B"],"color_indicator":null,"games":["paper","mtgo"],"set":"otc","collector_number":"125","scryfall_uri":"https://scryfall.com/card/otc/125/aetherborn-marauder?utm_source=api","all_parts":[],"card_faces":[]}"#;

fn pair(game: &MagicEngine, stage: &str) {
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, "Aetherborn Marauder", stage);
    }
}

// Checkpoint the authoritative engine, including any retained decision.
fn checkpoint(game: &MagicEngine) -> MagicEngine {
    let bytes = vizier_magic_wire::encode_checkpoint_bytes(game);
    let restored = vizier_magic_wire::decode_checkpoint_bytes(&bytes, game.card_pack().clone())
        .expect("authoritative counter-choice checkpoint");
    assert_eq!(vizier_magic_wire::encode_checkpoint_bytes(&restored), bytes);
    assert_eq!(restored.state(), game.state());
    match (
        game.pending_value_decision(),
        restored.pending_value_decision(),
    ) {
        (Some(before), Some(after)) => {
            assert_eq!(before.id, after.id);
            assert_eq!(before.expected_revision, after.expected_revision);
            assert_eq!(before.authority, after.authority);
            assert_eq!(before.candidates, after.candidates);
            assert_eq!(game.pending_command_id(), restored.pending_command_id());
        }
        (None, None) => {}
        _ => panic!("checkpoint changed counter choice availability"),
    }
    restored
}

fn fixture() -> (MagicEngine, u64) {
    let swamp_sources = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/game/testdata/printed-knight-hexproof-sources.jsonl"
    ));
    let swamp = swamp_sources
        .lines()
        .find(|line| line.contains(SWAMP))
        .unwrap();
    let source = [PRINTING, include_str!("hexmage-sources.jsonl"), swamp].join("\n");
    let pack = wire_pack(&source);
    let mut rows = vec![
        (MARAUDER, A, ZoneKind::Hand, 0),
        (GIANT, A, ZoneKind::Battlefield, 2),
        (BAUBLE, A, ZoneKind::Battlefield, 1),
        (SHIP, A, ZoneKind::Battlefield, 2),
        (OPPONENT, B, ZoneKind::Battlefield, 4),
    ];
    rows.extend(std::iter::repeat_n((SWAMP, A, ZoneKind::Battlefield, 0), 4));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n(
            (SWAMP, player, ZoneKind::Library, 0),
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
        MatchId([217; 16]),
        [217; 32],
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
    panic!("precombat main");
}

fn counters(game: &MagicEngine, object: ObjectId) -> Vec<(CounterKindId, i64)> {
    let flow = game.state().active_flow_context().unwrap();
    flow.objects()
        .find(|(id, _)| *id == object)
        .unwrap()
        .1
        .counters
        .iter()
        .map(|(&kind, count)| (kind, count.get()))
        .collect()
}

fn plus(game: &MagicEngine, oracle: &str) -> i64 {
    let object = object_in(game, None, ZoneKind::Battlefield, oracle);
    counters(game, object)
        .into_iter()
        .find(|(kind, _)| *kind == CounterKindId(1))
        .map_or(0, |(_, count)| count)
}

fn make_mixed_holder(game: &mut MagicEngine, id: &mut u64) {
    // Station uses the Giant's current power (5) to put a different kind on the Ship.
    let ship = object_in(game, None, ZoneKind::Battlefield, SHIP);
    let giant = object_in(game, None, ZoneKind::Battlefield, GIANT);
    let MagicOutcome::SuspendedPayment(payment) = submit(
        game,
        id,
        A,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: ship,
                ability_ordinal: 0,
            },
        },
    ) else {
        panic!("station payment")
    };
    let outcome = submit(
        game,
        id,
        A,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::AutoPay {
                sacrifices: vec![giant],
            },
        },
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    resolve(game, id);
    let bag = counters(game, ship);
    assert_eq!(
        bag.iter()
            .find(|(kind, _)| *kind == CounterKindId(1))
            .unwrap()
            .1,
        2
    );
    assert_eq!(
        bag.iter()
            .filter(|(kind, _)| *kind != CounterKindId(1))
            .map(|(_, n)| *n)
            .collect::<Vec<_>>(),
        vec![5]
    );
}

fn cast_and_await_choice(game: &mut MagicEngine, id: &mut u64) {
    tap_mana(game, id, A, SWAMP, 4);
    let object = object_in(game, Some(A), ZoneKind::Hand, MARAUDER);
    let outcome = submit(game, id, A, MagicCommand::CastSpell { object });
    finish_payment(game, id, outcome);
    resolve(game, id);
    pair(game, "entry trigger on stack");
    for _ in 0..8 {
        if game.pending_value_decision().is_some() {
            return;
        }
        let outcome = pass(game, id);
        assert!(
            matches!(
                outcome,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedValueChoice(_)
            ),
            "entry trigger: {outcome:?}"
        );
    }
    panic!("counter number choice");
}

fn answer(game: &mut MagicEngine, number: u16) -> MagicCommand {
    let choice = game.pending_value_decision().expect("counter number");
    assert_eq!(choice.authority, A);
    assert!(choice.candidates.contains(&DecisionValue::VoteOption(0)));
    assert!(choice.candidates.contains(&DecisionValue::VoteOption(1)));
    let command = MagicCommand::ChooseValue {
        decision_id: choice.id,
        decision_revision: choice.expected_revision,
        value: DecisionValue::VoteOption(number),
    };
    assert!(
        choice
            .candidates
            .contains(&DecisionValue::VoteOption(number))
    );
    assert!(
        game.player_view_action_for_command(
            &mut ViewerProjection::for_player_view(B, 7),
            B,
            &command,
        )
        .is_err()
    );
    let mut id = game.pending_command_id().unwrap().0;
    let outcome = issued(game, &mut id, A, &command);
    assert!(
        matches!(
            outcome,
            MagicOutcome::Committed(_) | MagicOutcome::SuspendedValueChoice(_)
        ),
        "number answer: {outcome:?}"
    );
    command
}

#[test]
fn printed_aetherborn_marauder_counter_choices_and_application_survive_recipient_roots() {
    let (mut game, mut id) = fixture();
    pair(&game, "initial");
    make_mixed_holder(&mut game, &mut id);
    pair(&game, "mixed counters");
    cast_and_await_choice(&mut game, &mut id);

    // The authoritative checkpoint retains the first holder question.
    game = checkpoint(&game);
    pair(&game, "checkpoint before first counter answer");

    // Declining each donor is legal and leaves every counter in place.
    let mut declined = root(&game, A).expect("chooser's zero-choice root");
    for _ in 0..3 {
        declined = root(&declined, A).expect("zero-choice continuation");
        declined = checkpoint(&declined);
        answer(&mut declined, 0);
        declined = checkpoint(&declined);
    }
    assert!(declined.pending_value_decision().is_none());
    assert_eq!(plus(&declined, MARAUDER), 0);
    assert_eq!(plus(&declined, GIANT), 2);
    assert_eq!(plus(&declined, BAUBLE), 1);
    assert_eq!(plus(&declined, SHIP), 2);
    assert_eq!(plus(&declined, OPPONENT), 4);
    pair(&declined, "zero counters moved");

    for index in 0..3 {
        pair(&game, "counter choice");
        match root(&game, B) {
            Ok(observer) => {
                if let Some(choice) = observer.pending_value_decision() {
                    let command = MagicCommand::ChooseValue {
                        decision_id: choice.id,
                        decision_revision: choice.expected_revision,
                        value: DecisionValue::VoteOption(1),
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
            Err(error) => panic!("observer root: {error:?}"),
        }
        game = root(&game, A).expect("chooser's independent continuation");
        game = checkpoint(&game);
        pair(&game, "checkpoint with holder choice");
        assert_eq!(plus(&game, MARAUDER), 0, "moves wait for all choices");
        let choice = game.pending_value_decision().unwrap();
        let out_of_range = MagicCommand::ChooseValue {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            value: DecisionValue::VoteOption(63),
        };
        assert!(
            game.player_view_action_for_command(
                &mut ViewerProjection::for_player_view(A, 7),
                A,
                &out_of_range,
            )
            .is_err()
        );
        let old = answer(&mut game, 1);
        game = checkpoint(&game);
        pair(&game, "checkpoint after counter answer");
        if index < 2 {
            assert!(game.pending_value_decision().is_some(), "next donor");
            let mut replay = game.clone();
            let before = replay.state().clone();
            let mut replay_id = replay.pending_command_id().unwrap().0;
            // Retransmitting the same answer on the same command returns the
            // stored result. A different answer with the old decision is stale.
            let next = replay.pending_value_decision().unwrap();
            assert_eq!(
                submit(&mut replay, &mut replay_id, A, old),
                MagicOutcome::SuspendedValueChoice(next.clone()),
            );
            assert_eq!(replay.state(), &before);
            assert_eq!(replay.pending_value_decision().as_ref(), Some(&next));
            let stale = MagicCommand::ChooseValue {
                decision_id: choice.id,
                decision_revision: choice.expected_revision,
                value: DecisionValue::VoteOption(0),
            };
            assert!(matches!(
                submit(&mut replay, &mut replay_id, A, stale),
                MagicOutcome::Rejected(_)
            ));
            assert_eq!(replay.state(), &before);
            assert_eq!(replay.pending_value_decision().as_ref(), Some(&next));
        }
    }
    assert!(
        game.pending_value_decision().is_none(),
        "no opponent or charge choice"
    );
    for viewer in [A, B] {
        let branch = root(&game, viewer).expect("independent application root");
        assert_eq!(plus(&branch, MARAUDER), 3);
        assert_eq!(plus(&branch, GIANT), 1);
        assert_eq!(
            plus(&branch, BAUBLE),
            0,
            "noncreature permanent is eligible"
        );
        assert_eq!(plus(&branch, SHIP), 1);
        assert_eq!(
            plus(&branch, OPPONENT),
            4,
            "opponent's permanent is excluded"
        );
        let ship = object_in(&branch, None, ZoneKind::Battlefield, SHIP);
        assert_eq!(
            counters(&branch, ship)
                .into_iter()
                .filter(|(kind, _)| *kind != CounterKindId(1))
                .map(|(_, n)| n)
                .collect::<Vec<_>>(),
            vec![5],
            "other kind stays on donor"
        );
        pair(&branch, "counter application");
    }
}
