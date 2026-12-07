//! Rules-foundation and canonical-card evidence for rule 704.5j.
//!
//! The generic fixtures below are ordinary legendary permanents, so the
//! foundation behaviour is proven without naming a card. The canonical case
//! adds the published Legends identities and Clone. Test-only mana costs are
//! empty so the tests spend their setup on the rule, not on lands; the
//! compliance set cases prove the published costs.

use vizier_content_magic::CardDefId;
use vizier_core::{ActorId, ClientCommandId, MatchId, ObjectId, PlayerId};

use super::in_flight::{InFlightStage, InFlightSubject};
use super::{MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::CardPack;
use crate::state::{MagicEventKind, ZoneKind};

const HERO: &str = "00000000-0000-4000-8000-000000000901";
const RIVAL: &str = "00000000-0000-4000-8000-000000000902";
const SOLDIER: &str = "00000000-0000-4000-8000-000000000903";
const SHIELDED: &str = "00000000-0000-4000-8000-000000000904";
const CLONE: &str = "42226b87-0746-4ebf-9fd0-108d508462af";
const BARKTOOTH: &str = "4a221518-c850-4e8a-a697-765c0a0e76e7";
const KASIMIR: &str = "64b1a2a2-d3ff-41c6-8d92-987ef29bb776";
const RESERVE: &str = "00000000-0000-4000-8000-000000000905";

const GENERIC_CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000901","name":"Generic Legendary Hero","layout":"normal","mana_cost":"{0}","type_line":"Legendary Creature — Human Soldier","oracle_text":"","power":"2","toughness":"2"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000902","name":"Generic Legendary Rival","layout":"normal","mana_cost":"{0}","type_line":"Legendary Creature — Human Soldier","oracle_text":"","power":"3","toughness":"3"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000903","name":"Generic Ordinary Soldier","layout":"normal","mana_cost":"{0}","type_line":"Creature — Human Soldier","oracle_text":"","power":"1","toughness":"1"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000904","name":"Generic Legendary Shield","layout":"normal","mana_cost":"{0}","type_line":"Legendary Creature — Human Soldier","oracle_text":"Indestructible","power":"4","toughness":"4","keywords":["Indestructible"]}"#,
);

const CANONICAL_CARDS: &str = concat!(
    r#"{"oracle_id":"4a221518-c850-4e8a-a697-765c0a0e76e7","name":"Barktooth Warbeard","layout":"normal","mana_cost":"{0}","type_line":"Legendary Creature — Human Warrior","oracle_text":"","power":"6","toughness":"5"}"#,
    "\n",
    r#"{"oracle_id":"64b1a2a2-d3ff-41c6-8d92-987ef29bb776","name":"Kasimir the Lone Wolf","layout":"normal","mana_cost":"{0}","type_line":"Legendary Creature — Human Warrior","oracle_text":"","power":"5","toughness":"3"}"#,
    "\n",
    r#"{"oracle_id":"42226b87-0746-4ebf-9fd0-108d508462af","name":"Clone","layout":"normal","mana_cost":"{0}","type_line":"Creature — Shapeshifter","oracle_text":"You may have this creature enter as a copy of any creature on the battlefield.","power":"0","toughness":"0"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000905","name":"Generic Reserve Creature","layout":"normal","mana_cost":"{0}","type_line":"Creature — Human","oracle_text":"","power":"1","toughness":"1"}"#,
);

/// Builds a two-player game. Decks are bottom-to-top; the last `hand` cards of
/// each deck become that player's opening hand.
fn engine(cards: &str, first: &[&str], second: &[&str], hand: usize, seed: u8) -> MagicEngine {
    let pack = CardPack::from_json_lines(cards).expect("legend rule pack");
    let deck = |oracles: &[&str]| -> Vec<CardDefId> {
        oracles
            .iter()
            .map(|oracle| pack.id_for_oracle(oracle).expect("card definition"))
            .collect()
    };
    let decks = [(PlayerId(1), deck(first)), (PlayerId(2), deck(second))];
    MagicEngine::new_with_opening_hands(
        MatchId(*b"legend-rule-0001"),
        [seed; 32],
        pack,
        decks,
        hand,
    )
    .expect("engine")
}

fn meta(engine: &MagicEngine, player: PlayerId, command: u64) -> MagicCommandMeta {
    MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(command),
        actor: ActorId(100 + u64::from(player.0)),
        player,
        base_revision: engine.state.revision,
        origin: crate::CommandOrigin::Player,
    }
}

fn submit(engine: &mut MagicEngine, player: PlayerId, command: &mut u64, action: MagicCommand) {
    let debug = format!("{action:?}");
    let outcome = engine.submit(meta(engine, player, *command), action);
    assert!(
        matches!(outcome, MagicOutcome::Committed(_)),
        "command {command} {debug}: {outcome:?}"
    );
    *command += 1;
}

/// Answers the live decision under the command that opened it.
fn answer(engine: &mut MagicEngine, player: PlayerId, action: MagicCommand) -> MagicOutcome {
    let command_id = engine
        .pending_command_id()
        .expect("a suspended command owns the pending decision");
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id,
        actor: ActorId(100 + u64::from(player.0)),
        player,
        base_revision: engine.state.revision,
        origin: crate::CommandOrigin::Player,
    };
    engine.submit(meta, action)
}

fn answer_committed(engine: &mut MagicEngine, player: PlayerId, action: MagicCommand) {
    let debug = format!("{action:?}");
    let outcome = answer(engine, player, action);
    assert!(
        matches!(outcome, MagicOutcome::Committed(_)),
        "answer {debug}: {outcome:?}"
    );
}

/// Passes priority until the next player's precombat main phase.
fn advance_to_next_turn(engine: &mut MagicEngine, command: &mut u64) {
    let target = engine.active_flow().turn.ordinal + 1;
    let at_main = |engine: &MagicEngine| {
        let turn = &engine.active_flow().turn;
        turn.phase == crate::state::PhaseKind::PrecombatMain && turn.step.is_none()
    };
    while engine.active_flow().turn.ordinal < target || !at_main(engine) {
        let active = engine.active_player().expect("active player");
        match engine.active_flow().priority {
            crate::state::PriorityState::Window { holder, .. } => {
                submit(engine, holder, command, MagicCommand::PassPriority);
            }
            crate::state::PriorityState::TriggerPlacement { .. } => {
                panic!("unexpected trigger placement")
            }
            crate::state::PriorityState::Unavailable => match engine.active_flow().turn.step {
                Some(crate::state::StepKind::DeclareAttackers) => submit(
                    engine,
                    active,
                    command,
                    MagicCommand::DeclareAttackers {
                        attacker_defenders: Vec::new(),
                        attackers: Vec::new(),
                        defender: engine.next_player(active),
                        bands: Vec::new(),
                    },
                ),
                Some(crate::state::StepKind::DeclareBlockers) => submit(
                    engine,
                    engine.next_player(active),
                    command,
                    MagicCommand::DeclareBlockers { blocks: Vec::new() },
                ),
                step => panic!("unexpected unavailable priority at {step:?}"),
            },
        }
    }
}

fn battlefield(engine: &MagicEngine, oracle: &str) -> Vec<ObjectId> {
    objects_in(engine, ZoneKind::Battlefield, None, oracle)
}

fn graveyard(engine: &MagicEngine, player: PlayerId, oracle: &str) -> Vec<ObjectId> {
    objects_in(engine, ZoneKind::Graveyard, Some(player), oracle)
}

fn objects_in(
    engine: &MagicEngine,
    zone: ZoneKind,
    player: Option<PlayerId>,
    oracle: &str,
) -> Vec<ObjectId> {
    let definition = engine.pack.id_for_oracle(oracle).expect("definition");
    engine
        .objects_in(engine.location(zone, player))
        .iter()
        .copied()
        .filter(|object| engine.card_definition(*object) == Some(definition))
        .collect()
}

fn hand_object(engine: &MagicEngine, player: PlayerId, oracle: &str) -> ObjectId {
    let definition = engine.pack.id_for_oracle(oracle).expect("definition");
    engine
        .objects_in(engine.location(ZoneKind::Hand, Some(player)))
        .iter()
        .copied()
        .find(|object| engine.card_definition(*object) == Some(definition))
        .expect("card in hand")
}

/// Casts one free permanent spell and resolves it without answering choices.
fn resolve(engine: &mut MagicEngine, player: PlayerId, command: &mut u64, oracle: &str) {
    let object = hand_object(engine, player, oracle);
    submit(engine, player, command, MagicCommand::CastSpell { object });
    let other = engine.next_player(player);
    submit(engine, player, command, MagicCommand::PassPriority);
    submit(engine, other, command, MagicCommand::PassPriority);
}

fn pending(engine: &MagicEngine) -> super::PendingObjectChoiceDecision {
    engine
        .pending_object_choice_decision()
        .expect("a legend-rule survivor choice is pending")
}

#[test]
fn legend_generic_groups_choose_each_survivor() {
    let mut engine = engine(
        GENERIC_CARDS,
        &[HERO, HERO, RIVAL, RIVAL, SOLDIER],
        &[SOLDIER, SOLDIER, SOLDIER, SOLDIER, SOLDIER],
        5,
        11,
    );
    let mut command = 1;
    resolve(&mut engine, PlayerId(1), &mut command, HERO);
    resolve(&mut engine, PlayerId(1), &mut command, RIVAL);
    resolve(&mut engine, PlayerId(1), &mut command, SOLDIER);
    assert!(
        engine.pending_object_choice_decision().is_none(),
        "distinct names and a nonlegendary permanent raise no choice"
    );

    // Two independent groups become illegal at the same boundary. Each one
    // asks its controller separately; neither answer resolves the other.
    resolve(&mut engine, PlayerId(1), &mut command, HERO);
    let first = pending(&engine);
    assert_eq!(first.player, PlayerId(1));
    assert_eq!(first.candidates, battlefield(&engine, HERO));
    assert_eq!(first.source, first.candidates[0]);
    let survivor = first.candidates[1];
    answer_committed(
        &mut engine,
        PlayerId(1),
        first.choose(survivor).expect("legal survivor"),
    );
    assert_eq!(battlefield(&engine, HERO), vec![survivor]);
    assert!(engine.pending_object_choice_decision().is_none());
    resolve(&mut engine, PlayerId(1), &mut command, RIVAL);
    let second = pending(&engine);
    assert_eq!(second.candidates, battlefield(&engine, RIVAL));
    let kept = second.candidates[0];
    answer_committed(
        &mut engine,
        PlayerId(1),
        second.choose(kept).expect("legal survivor"),
    );
    assert_eq!(battlefield(&engine, RIVAL), vec![kept]);
    assert_eq!(battlefield(&engine, HERO), vec![survivor]);
    assert_eq!(graveyard(&engine, PlayerId(1), HERO).len(), 1);
    assert_eq!(graveyard(&engine, PlayerId(1), RIVAL).len(), 1);
}

#[test]
fn legend_canonical_duplicates_and_clone() {
    let mut engine = engine(
        CANONICAL_CARDS,
        &[BARKTOOTH, BARKTOOTH, KASIMIR, CLONE],
        &[CLONE, CLONE, CLONE, CLONE],
        4,
        12,
    );
    let mut command = 1;
    resolve(&mut engine, PlayerId(1), &mut command, BARKTOOTH);
    resolve(&mut engine, PlayerId(1), &mut command, KASIMIR);
    assert!(engine.pending_object_choice_decision().is_none());

    // Two printings of one Legends identity.
    resolve(&mut engine, PlayerId(1), &mut command, BARKTOOTH);
    let duplicates = pending(&engine);
    let barktooths = battlefield(&engine, BARKTOOTH);
    assert_eq!(duplicates.candidates, barktooths);
    let kept_barktooth = barktooths[0];
    answer_committed(
        &mut engine,
        PlayerId(1),
        duplicates.choose(kept_barktooth).expect("legal survivor"),
    );
    assert_eq!(battlefield(&engine, BARKTOOTH), vec![kept_barktooth]);

    // A Clone copying Kasimir shares its current name, not its printed one.
    let kasimir = battlefield(&engine, KASIMIR)[0];
    let clone = hand_object(&engine, PlayerId(1), CLONE);
    let outcome = engine.submit(
        meta(&engine, PlayerId(1), command),
        MagicCommand::CastSpell { object: clone },
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    command += 1;
    submit(
        &mut engine,
        PlayerId(1),
        &mut command,
        MagicCommand::PassPriority,
    );
    let outcome = engine.submit(
        meta(&engine, PlayerId(2), command),
        MagicCommand::PassPriority,
    );
    let MagicOutcome::SuspendedObjectChoice(copy_choice) = outcome else {
        panic!("Clone copy choice: {outcome:?}")
    };
    answer_committed(
        &mut engine,
        PlayerId(1),
        copy_choice.choose(kasimir).expect("copy candidate"),
    );

    let legend = pending(&engine);
    assert_eq!(legend.player, PlayerId(1));
    assert_eq!(legend.candidates.len(), 2);
    assert!(legend.candidates.contains(&kasimir));
    answer_committed(
        &mut engine,
        PlayerId(1),
        legend.choose(kasimir).expect("legal survivor"),
    );
    assert_eq!(battlefield(&engine, KASIMIR), vec![kasimir]);
    assert_eq!(battlefield(&engine, CLONE), Vec::new());
    assert_eq!(graveyard(&engine, PlayerId(1), CLONE).len(), 1);
}

#[test]
fn legend_current_characteristics_and_game_controller_scope() {
    let mut engine = engine(
        CANONICAL_CARDS,
        &[RESERVE, RESERVE, RESERVE, KASIMIR],
        &[RESERVE, RESERVE, RESERVE, KASIMIR],
        1,
        13,
    );
    let mut command = 1;
    resolve(&mut engine, PlayerId(1), &mut command, KASIMIR);
    // The second player's turn, so their own copy enters under their control.
    advance_to_next_turn(&mut engine, &mut command);
    assert_eq!(engine.active_player(), Some(PlayerId(2)));
    resolve(&mut engine, PlayerId(2), &mut command, KASIMIR);

    // Same name, different controllers: rule 704.5j does not apply.
    assert!(
        engine.pending_object_choice_decision().is_none(),
        "the legend rule groups by controller"
    );
    assert_eq!(
        battlefield(&engine, KASIMIR).len(),
        2,
        "both permanents survive"
    );
    assert!(
        super::legend_rule::groups(
            &engine.state,
            &engine.pack,
            &engine.characteristic_rules,
            true
        )
        .expect("legend groups")
        .is_empty()
    );
}

#[test]
fn legend_departures_are_simultaneous_not_destruction() {
    let mut engine = engine(
        GENERIC_CARDS,
        &[SHIELDED, SHIELDED, SHIELDED, SOLDIER],
        &[SOLDIER, SOLDIER, SOLDIER, SOLDIER],
        4,
        14,
    );
    let mut command = 1;
    resolve(&mut engine, PlayerId(1), &mut command, SHIELDED);
    resolve(&mut engine, PlayerId(1), &mut command, SHIELDED);
    let first = pending(&engine);
    assert_eq!(first.candidates.len(), 2);
    answer_committed(
        &mut engine,
        PlayerId(1),
        first.choose(first.candidates[0]).expect("legal survivor"),
    );
    // Indestructible does not save a permanent from the legend rule, because
    // the rule moves it rather than destroying it.
    assert_eq!(battlefield(&engine, SHIELDED).len(), 1);

    resolve(&mut engine, PlayerId(1), &mut command, SHIELDED);
    let second = pending(&engine);
    let survivor = second.candidates[1];
    let departing = second.candidates[0];
    let outcome = answer(
        &mut engine,
        PlayerId(1),
        second.choose(survivor).expect("legal survivor"),
    );
    let MagicOutcome::Committed(batch) = outcome else {
        panic!("survivor answer: {outcome:?}")
    };
    let moves = batch
        .events
        .iter()
        .filter_map(|event| match &event.kind {
            MagicEventKind::ZoneChanged(zone) => Some(zone),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(moves.len(), 1, "one simultaneous zone-change batch");
    assert!(moves[0].simultaneous);
    assert_eq!(moves[0].transitions.len(), 1);
    assert_eq!(moves[0].transitions[0].old_object, departing);
    assert_eq!(
        moves[0].transitions[0].reason,
        crate::state::ZoneMoveReason::Ordinary,
        "a legend-rule departure is not a sacrifice or a destruction"
    );
    assert_eq!(battlefield(&engine, SHIELDED), vec![survivor]);
}

#[test]
fn legend_pending_choice_departure_and_stale_validation() {
    let mut engine = engine(
        GENERIC_CARDS,
        &[HERO, HERO, SOLDIER, SOLDIER],
        &[SOLDIER, SOLDIER, SOLDIER, SOLDIER],
        4,
        15,
    );
    let mut command = 1;
    resolve(&mut engine, PlayerId(1), &mut command, HERO);
    resolve(&mut engine, PlayerId(1), &mut command, SOLDIER);
    resolve(&mut engine, PlayerId(1), &mut command, HERO);
    let decision = pending(&engine);
    let cursor = engine.in_flight.clone().expect("legend cursor");
    assert_eq!(cursor.subject, InFlightSubject::TurnBoundary);
    assert_eq!(cursor.decision_player, PlayerId(1));
    assert!(matches!(cursor.stage, InFlightStage::ObjectChoice { .. }));
    engine.validate_in_flight().expect("live legend cursor");

    // An answer from the wrong player, or for a permanent outside the group,
    // is rejected without disturbing the pending decision.
    let outsider = battlefield(&engine, SOLDIER);
    assert!(decision.choose(outsider[0]).is_none());
    let outcome = answer(
        &mut engine,
        PlayerId(2),
        decision
            .choose(decision.candidates[0])
            .expect("legal survivor"),
    );
    assert!(
        matches!(
            outcome,
            MagicOutcome::Rejected(super::CommandRejection::IllegalObjectDecision)
        ),
        "{outcome:?}"
    );

    // Answering makes the losers depart, which retires the group. The same
    // decision no longer describes any live choice.
    let survivor = decision.candidates[1];
    let departing = decision.candidates[0];
    answer_committed(
        &mut engine,
        PlayerId(1),
        decision.choose(survivor).expect("legal survivor"),
    );
    assert_eq!(battlefield(&engine, HERO), vec![survivor]);
    assert_eq!(graveyard(&engine, PlayerId(1), HERO).len(), 1);
    assert!(!battlefield(&engine, HERO).contains(&departing));
    assert!(engine.in_flight.is_none());
    assert!(
        super::legend_rule::current_candidates(&engine, decision.source).is_none(),
        "a departed candidate retires the pending group"
    );
    let replayed = engine.submit(
        meta(&engine, PlayerId(1), command),
        decision.choose(survivor).expect("legal survivor"),
    );
    assert!(
        matches!(
            replayed,
            MagicOutcome::Rejected(super::CommandRejection::NoPendingCommand)
        ),
        "{replayed:?}"
    );
}

#[test]
fn legend_choice_hash_commits_all_progress() {
    let mut engine = engine(
        GENERIC_CARDS,
        &[HERO, HERO, SOLDIER, SOLDIER],
        &[SOLDIER, SOLDIER, SOLDIER, SOLDIER],
        4,
        16,
    );
    let mut command = 1;
    resolve(&mut engine, PlayerId(1), &mut command, HERO);
    resolve(&mut engine, PlayerId(1), &mut command, HERO);
    let cursor = engine.in_flight.clone().expect("legend cursor");
    let mut recomputed = cursor.clone();
    recomputed.refresh_hash();
    assert_eq!(recomputed.resume_hash, cursor.resume_hash);

    let InFlightStage::ObjectChoice { candidates, .. } = &cursor.stage else {
        panic!("legend rule uses an object choice")
    };
    for tampered in [
        {
            let mut value = cursor.clone();
            value.stage = InFlightStage::ObjectChoice {
                candidates: candidates.iter().copied().rev().collect(),
                chosen: Vec::new(),
            };
            value
        },
        {
            let mut value = cursor.clone();
            value.stage = InFlightStage::ObjectChoice {
                candidates: candidates.clone(),
                chosen: vec![candidates[0]],
            };
            value
        },
        {
            let mut value = cursor.clone();
            value.decision_player = PlayerId(2);
            value
        },
        {
            let mut value = cursor.clone();
            value.subject = InFlightSubject::OpeningHand;
            value
        },
    ] {
        let mut refreshed = tampered;
        refreshed.refresh_hash();
        assert_ne!(
            refreshed.resume_hash, cursor.resume_hash,
            "the resume hash must commit every legend-choice field"
        );
    }
}

#[test]
fn shared_boundary_places_death_triggers_once_after_a_work_yield() {
    let cards = GENERIC_CARDS.replace(
        "\"oracle_text\":\"\",\"power\":\"2\",\"toughness\":\"2\"",
        "\"oracle_text\":\"When this creature dies, you gain 2 life.\",\"power\":\"0\",\"toughness\":\"0\"",
    );
    let mut engine = engine(&cards, &[HERO, SOLDIER], &[SOLDIER, SOLDIER], 2, 31);
    let mut command = 1;
    let object = hand_object(&engine, PlayerId(1), HERO);
    submit(
        &mut engine,
        PlayerId(1),
        &mut command,
        MagicCommand::CastSpell { object },
    );
    submit(
        &mut engine,
        PlayerId(1),
        &mut command,
        MagicCommand::PassPriority,
    );
    let mut sliced = engine.clone();
    sliced.set_work_budget(1).unwrap();
    let meta = meta(&engine, PlayerId(2), command);
    let expected = engine.submit(meta, MagicCommand::PassPriority);
    let first = sliced.submit_tracked(meta, MagicCommand::PassPriority);
    assert!(
        matches!(first.outcome, MagicOutcome::WorkYield(_)),
        "{:?}",
        first.outcome
    );
    let duplicate = sliced.submit_tracked(meta, MagicCommand::PassPriority);
    assert!(duplicate.replayed);
    assert_eq!(duplicate.outcome, first.outcome);
    let mut outcome = first.outcome;
    let mut resumptions = 0;
    while matches!(outcome, MagicOutcome::WorkYield(_)) {
        assert!(resumptions < 4);
        sliced = MagicEngine::from_serialization_record(
            sliced.pack.clone(),
            sliced.serialization_record(),
        )
        .expect("restore every state-check and post-placement slice");
        outcome = sliced.resume_work_tracked().unwrap().outcome;
        resumptions += 1;
    }
    assert_eq!(
        resumptions, 2,
        "death batch, placement, then the mandatory recheck"
    );
    assert_eq!(outcome, expected);
    assert_eq!(sliced.state(), engine.state());
    assert_eq!(sliced.batches(), engine.batches());
    assert_eq!(
        sliced.state().canonical_hash(),
        engine.state().canonical_hash()
    );
    assert_eq!(sliced.stack_objects().len(), 1, "one death trigger");
    assert_eq!(graveyard(&sliced, PlayerId(1), HERO).len(), 1);
    command += 1;
    submit(
        &mut sliced,
        PlayerId(1),
        &mut command,
        MagicCommand::PassPriority,
    );
    submit(
        &mut sliced,
        PlayerId(2),
        &mut command,
        MagicCommand::PassPriority,
    );
    assert_eq!(sliced.player(PlayerId(1)).unwrap().life.get(), 22);
    let replay =
        MagicEngine::production_replay(sliced.initial_state().clone(), sliced.batches()).unwrap();
    assert_eq!(&replay, sliced.state());
}

#[test]
fn shared_boundary_retains_entry_triggers_until_the_legend_answer() {
    let cards = GENERIC_CARDS.replace(
        "\"oracle_text\":\"\",\"power\":\"2\",\"toughness\":\"2\"",
        "\"oracle_text\":\"When this creature enters, you gain 2 life.\",\"power\":\"2\",\"toughness\":\"2\"",
    );
    let mut engine = engine(
        &cards,
        &[HERO, HERO, SOLDIER],
        &[SOLDIER, SOLDIER, SOLDIER],
        3,
        32,
    );
    let mut command = 1;
    resolve(&mut engine, PlayerId(1), &mut command, HERO);
    submit(
        &mut engine,
        PlayerId(1),
        &mut command,
        MagicCommand::PassPriority,
    );
    submit(
        &mut engine,
        PlayerId(2),
        &mut command,
        MagicCommand::PassPriority,
    );
    engine.set_work_budget(1).unwrap();
    resolve(&mut engine, PlayerId(1), &mut command, HERO);
    let choice = pending(&engine);
    assert!(
        engine.stack_objects().is_empty(),
        "placement waits for the survivor choice"
    );
    assert_eq!(engine.player(PlayerId(1)).unwrap().life.get(), 22);
    let survivor = choice.candidates[0];
    answer_committed(&mut engine, PlayerId(1), choice.choose(survivor).unwrap());
    assert_eq!(battlefield(&engine, HERO), vec![survivor]);
    assert_eq!(
        engine.stack_objects().len(),
        1,
        "entry trigger retained across the choice"
    );
    submit(
        &mut engine,
        PlayerId(1),
        &mut command,
        MagicCommand::PassPriority,
    );
    submit(
        &mut engine,
        PlayerId(2),
        &mut command,
        MagicCommand::PassPriority,
    );
    assert_eq!(engine.player(PlayerId(1)).unwrap().life.get(), 24);
    let replay =
        MagicEngine::production_replay(engine.initial_state().clone(), engine.batches()).unwrap();
    assert_eq!(&replay, engine.state());
}

#[path = "legend_batch_tests.rs"]
pub(in crate::game) mod simultaneous;
