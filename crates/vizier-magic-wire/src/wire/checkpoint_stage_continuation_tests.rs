use super::*;
use crate::state::{BoundaryStage, Color, PhaseKind, TextWordSubstitution};
use vizier_magic::state::{PlayerTopology, SeatId, TopologyDescriptor};

const COLOR_SHIFT: &str = "00000000-0000-4000-8000-000000000172";
const WORDLING: &str = "00000000-0000-4000-8000-000000000173";
const KNIGHT: &str = "00000000-0000-4000-8000-000000000174";
const COLOR_SETTER: &str = "00000000-0000-4000-8000-000000000175";
const TEXT_WORD_CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000172","name":"Color Shift","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Change the text of target spell or permanent by replacing all instances of one color word with another."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000173","name":"Wordling","layout":"normal","mana_cost":"{0}","type_line":"Creature — Island","oracle_text":"Islandwalk","power":"2","toughness":"2","keywords":["Islandwalk"]}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000174","name":"Test Knight","layout":"normal","mana_cost":"{0}","type_line":"Creature — Human Knight","oracle_text":"Protection from red","power":"2","toughness":"2","colors":["W"],"keywords":["Protection"]}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000175","name":"Blue Setter","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Target spell or permanent becomes blue."}"#,
);

const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const VOLCANIC_ISLAND: &str = "c718911c-c955-4eb9-9e16-be4bd49a4e4e";
const DRAIN_POWER: &str = "0669172d-396b-4f5a-9703-129c5c849b55";

const SPLIT_SOURCE: &str = "00000000-0000-4000-8000-000000009901";
const SURVIVOR: &str = "00000000-0000-4000-8000-000000009902";
const MANA_WELL: &str = "00000000-0000-4000-8000-000000009903";
const SPLIT_SOURCE_CARDS: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000009901","name":"Generic Sacrificed Split Source","layout":"normal","mana_cost":"{0}","type_line":"Creature","power":"2","toughness":"4","oracle_text":"{1}, {T}, Sacrifice this creature: It deals 1 damage to any target and 1 damage to any target of an opponent's choice."}
{"oracle_id":"00000000-0000-4000-8000-000000009902","name":"Generic Surviving Creature","layout":"normal","mana_cost":"{0}","type_line":"Creature","power":"2","toughness":"4","oracle_text":""}
{"oracle_id":"00000000-0000-4000-8000-000000009903","name":"Generic Mana Well","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"{T}: Add {C}{C}{C}."}"#;

const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const SHAHRAZAD: &str = "fc04f621-338b-4d4c-bf57-5e5a00d990f0";

/// Restores the pending stage from checkpoint bytes, then requires the restored
/// engine to answer exactly like the uninterrupted one.
pub(super) fn answer_after_restore(
    engine: &mut MagicEngine,
    pack: CardPack,
    player: PlayerId,
    answer: MagicCommand,
) -> (MagicOutcome, MagicEngine) {
    let bytes = encode_checkpoint_bytes(engine);
    let mut restored = decode_checkpoint_bytes(&bytes, pack).expect("pending-stage checkpoint");
    assert_eq!(encode_checkpoint_bytes(&restored), bytes);
    assert_eq!(
        restored.serialization_record(),
        engine.serialization_record()
    );
    let command = engine.pending_command_id().expect("pending command");
    let meta = player_meta(engine, player, command.0);
    let expected = engine.submit(meta, answer.clone());
    let actual = restored.submit(meta, answer);
    assert_eq!(actual, expected);
    assert_eq!(restored.state(), engine.state());
    assert_eq!(restored.batches(), engine.batches());
    assert_eq!(
        encode_checkpoint_bytes(&restored),
        encode_checkpoint_bytes(engine)
    );
    (actual, restored)
}

fn pending_stage(engine: &MagicEngine) -> InFlightStage {
    engine
        .serialization_record()
        .in_flight
        .expect("pending in-flight action")
        .stage
}

pub(super) fn pass_priority(engine: &mut MagicEngine, next: &mut u64, passes: usize) {
    for _ in 0..passes {
        let holder = engine
            .project(PlayerId(1))
            .priority
            .holder
            .expect("priority holder");
        commit_test_command(engine, next, holder, MagicCommand::PassPriority);
    }
}

/// Plays through turns with no attacks until `player` holds priority in a
/// later precombat main phase.
fn advance_to_main(engine: &mut MagicEngine, next: &mut u64, player: PlayerId, players: u32) {
    let start = engine.project(PlayerId(1)).turn.ordinal;
    advance_until(engine, next, players, |turn, holder| {
        turn.ordinal > start
            && turn.active_player == Some(player)
            && turn.phase == PhaseKind::PrecombatMain
            && turn.step.is_none()
            && holder == Some(player)
    });
}

/// Passes priority and declares no attacks or blocks until `stop` holds.
pub(super) fn advance_until(
    engine: &mut MagicEngine,
    next: &mut u64,
    players: u32,
    stop: impl Fn(&crate::VisibleTurn, Option<PlayerId>) -> bool,
) {
    loop {
        let view = engine.project(PlayerId(1));
        let turn = &view.turn;
        if stop(turn, view.priority.holder) {
            return;
        }
        let active = turn.active_player.expect("active player");
        let defender = PlayerId(active.0 % players + 1);
        if let Some(holder) = view.priority.holder {
            commit_test_command(engine, next, holder, MagicCommand::PassPriority);
        } else if turn.step == Some(StepKind::DeclareAttackers) {
            commit_test_command(
                engine,
                next,
                active,
                MagicCommand::DeclareAttackers {
                    attacker_defenders: Vec::new(),
                    attackers: Vec::new(),
                    defender,
                    bands: Vec::new(),
                },
            );
        } else if turn.step == Some(StepKind::DeclareBlockers) {
            commit_test_command(
                engine,
                next,
                defender,
                MagicCommand::DeclareBlockers { blocks: Vec::new() },
            );
        } else {
            panic!("unexpected unavailable priority at {:?}", turn.step);
        }
    }
}

fn cast_targeting(
    engine: &mut MagicEngine,
    next: &mut u64,
    player: PlayerId,
    object: ObjectId,
    target: Target,
) {
    let MagicOutcome::Suspended(targets) = engine.submit(
        player_meta(engine, player, *next),
        MagicCommand::CastSpell { object },
    ) else {
        panic!("target decision");
    };
    let answer = targets.choose_single(target).expect("legal target");
    let outcome = engine.submit(player_meta(engine, player, *next), answer);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    *next += 1;
}

#[test]
fn text_word_choice_resumes_from_checkpoint_bytes() {
    let pack = CardPack::from_json_lines(TEXT_WORD_CARDS).expect("text-word pack");
    let shift = pack.id_for_oracle(COLOR_SHIFT).expect("color shift");
    let knight = pack.id_for_oracle(KNIGHT).expect("knight");
    let setter = pack.id_for_oracle(COLOR_SETTER).expect("color setter");
    let wordling = pack.id_for_oracle(WORDLING).expect("wordling");
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([6; 16]),
        [37; 32],
        pack.clone(),
        [(p1, vec![shift, knight, setter]), (p2, vec![wordling; 3])],
        3,
    )
    .expect("engine");
    let mut next = 1;
    let creature = object(&engine, knight, ZoneKind::Hand);
    commit_test_command(
        &mut engine,
        &mut next,
        p1,
        MagicCommand::CastSpell { object: creature },
    );
    pass_priority(&mut engine, &mut next, 2);
    let creature = object(&engine, knight, ZoneKind::Battlefield);
    let spell = object(&engine, setter, ZoneKind::Hand);
    cast_targeting(&mut engine, &mut next, p1, spell, Target::Object(creature));
    let setter_spell = object(&engine, setter, ZoneKind::Stack);
    let spell = object(&engine, shift, ZoneKind::Hand);
    cast_targeting(
        &mut engine,
        &mut next,
        p1,
        spell,
        Target::Object(setter_spell),
    );
    pass_priority(&mut engine, &mut next, 1);
    let MagicOutcome::SuspendedTextWord(decision) =
        engine.submit(player_meta(&engine, p2, next), MagicCommand::PassPriority)
    else {
        panic!("text-word decision");
    };
    next += 1;
    assert!(matches!(
        pending_stage(&engine),
        InFlightStage::TextWordChoice { .. }
    ));

    let answer = decision
        .choose(TextWordSubstitution::Color {
            from: Color::Blue,
            to: Color::Red,
        })
        .expect("distinct colors");
    let (outcome, mut restored) = answer_after_restore(&mut engine, pack, decision.player, answer);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");

    // The rewritten spell must resolve identically in both engines.
    let mut restored_next = next;
    pass_priority(&mut engine, &mut next, 2);
    pass_priority(&mut restored, &mut restored_next, 2);
    assert_eq!(restored.state(), engine.state());
    assert_eq!(restored.batches(), engine.batches());
}

#[test]
fn forced_mana_ability_choice_resumes_from_checkpoint_bytes() {
    let pack = CardPack::from_json_lines(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/analysis/mana-decisions.jsonl"
    )))
    .expect("mana-decision pack");
    let island = pack.id_for_oracle(ISLAND).expect("island");
    let dual = pack
        .id_for_oracle(VOLCANIC_ISLAND)
        .expect("volcanic island");
    let drain = pack.id_for_oracle(DRAIN_POWER).expect("drain power");
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    // Decks are bottom-to-top; the opening hand is the top three cards.
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([6; 16]),
        [41; 32],
        pack.clone(),
        [
            (
                p1,
                vec![island, island, island, island, drain, island, island],
            ),
            (p2, vec![dual; 7]),
        ],
        3,
    )
    .expect("engine");
    let mut next = 1;
    let land = object(&engine, island, ZoneKind::Hand);
    commit_test_command(
        &mut engine,
        &mut next,
        p1,
        MagicCommand::PlayLand { object: land },
    );
    advance_to_main(&mut engine, &mut next, p2, 2);
    let land = object(&engine, dual, ZoneKind::Hand);
    commit_test_command(
        &mut engine,
        &mut next,
        p2,
        MagicCommand::PlayLand { object: land },
    );
    advance_to_main(&mut engine, &mut next, p1, 2);
    let land = object(&engine, island, ZoneKind::Hand);
    commit_test_command(
        &mut engine,
        &mut next,
        p1,
        MagicCommand::PlayLand { object: land },
    );

    let spell = object(&engine, drain, ZoneKind::Hand);
    let MagicOutcome::Suspended(targets) = engine.submit(
        player_meta(&engine, p1, next),
        MagicCommand::CastSpell { object: spell },
    ) else {
        panic!("Drain Power target");
    };
    let mut outcome = engine.submit(
        player_meta(&engine, p1, next),
        targets
            .choose_single(Target::Player(p2))
            .expect("opponent target"),
    );
    // Tap each offered Island in one payment.
    if let MagicOutcome::SuspendedPayment(payment) = &outcome {
        let command = MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: crate::ManaPaymentChoice::Pay(crate::PaymentSelection {
                sources: every_offered_source(payment),
                ..crate::PaymentSelection::default()
            }),
        };
        outcome = engine.submit(player_meta(&engine, p1, next), command);
    }
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    next += 1;
    pass_priority(&mut engine, &mut next, 1);
    let MagicOutcome::SuspendedManaAbility(decision) =
        engine.submit(player_meta(&engine, p2, next), MagicCommand::PassPriority)
    else {
        panic!("forced mana-ability decision");
    };
    assert!(matches!(
        pending_stage(&engine),
        InFlightStage::ManaAbilityChoice { .. }
    ));
    assert!(
        decision.sources.len() > 1,
        "dual land offers both abilities"
    );

    let answer = MagicCommand::ChooseManaAbility {
        decision_id: decision.id,
        decision_revision: decision.expected_revision,
        activation: decision.sources[decision.sources.len() - 1],
    };
    let (outcome, _) = answer_after_restore(&mut engine, pack, decision.player, answer);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

#[test]
fn opponent_chooser_player_choice_resumes_from_checkpoint_bytes() {
    let pack = CardPack::from_json_lines(SPLIT_SOURCE_CARDS).expect("split-source pack");
    let split = pack.id_for_oracle(SPLIT_SOURCE).expect("split source");
    let survivor = pack.id_for_oracle(SURVIVOR).expect("survivor");
    let well = pack.id_for_oracle(MANA_WELL).expect("mana well");
    let mut topology =
        TopologyDescriptor::standard_two_player([PlayerId(1), PlayerId(2)], 20_i64.into());
    topology.players = (1..=3)
        .map(|id| PlayerTopology {
            seat: SeatId(id - 1),
            player: PlayerId(id),
            starting_life: 20_i64.into(),
        })
        .collect();
    let mut first = vec![survivor; 6];
    first.extend([split, well]);
    let mut engine = MagicEngine::new_with_topology(
        MatchId([6; 16]),
        [93; 32],
        pack.clone(),
        &topology,
        vec![
            (PlayerId(1), first),
            (PlayerId(2), vec![survivor; 8]),
            (PlayerId(3), vec![survivor; 8]),
        ],
        2,
    )
    .expect("three-player engine");
    let mut next = 1;
    for definition in [split, well] {
        let card = object(&engine, definition, ZoneKind::Hand);
        commit_test_command(
            &mut engine,
            &mut next,
            PlayerId(1),
            MagicCommand::CastSpell { object: card },
        );
        pass_priority(&mut engine, &mut next, 3);
    }
    advance_to_main(&mut engine, &mut next, PlayerId(1), 3);
    let source = object(&engine, split, ZoneKind::Battlefield);
    let mana = object(&engine, well, ZoneKind::Battlefield);
    commit_test_command(
        &mut engine,
        &mut next,
        PlayerId(1),
        MagicCommand::ActivateManaAbility {
            activation: crate::ManaAbilityActivation {
                source: mana,
                ability_ordinal: 0,
                mana_kind: None,
                sacrifice: None,
                counters_removed: None,
            },
        },
    );
    let MagicOutcome::Suspended(targets) = engine.submit(
        player_meta(&engine, PlayerId(1), next),
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
    ) else {
        panic!("first target");
    };
    let MagicOutcome::Suspended(chooser) = engine.submit(
        player_meta(&engine, PlayerId(1), next),
        targets
            .choose_single(Target::Player(PlayerId(3)))
            .expect("first target"),
    ) else {
        panic!("opponent chooser");
    };
    assert_eq!(chooser.groups[0].id, 0, "choose which opponent chooses");
    assert!(matches!(
        pending_stage(&engine),
        InFlightStage::PlayerChoice {
            purpose: vizier_magic::PlayerChoicePurpose::TargetChooser(_),
            ..
        }
    ));

    let answer = chooser
        .choose_single(Target::Player(PlayerId(2)))
        .expect("second player chooses");
    let (outcome, mut restored) = answer_after_restore(&mut engine, pack, PlayerId(1), answer);
    let MagicOutcome::Suspended(opponent) = outcome else {
        panic!("opponent target: {outcome:?}");
    };
    assert_eq!(opponent.player, PlayerId(2));

    // The chosen opponent's answer completes both activations identically.
    let answer = opponent
        .choose_single(Target::Player(PlayerId(1)))
        .expect("opponent-chosen target");
    let command = engine.pending_command_id().expect("pending command").0;
    let expected = engine.submit(player_meta(&engine, PlayerId(2), command), answer.clone());
    let expected = auto_paid(&mut engine, PlayerId(1), command, expected);
    let actual = restored.submit(player_meta(&restored, PlayerId(2), command), answer);
    let actual = auto_paid(&mut restored, PlayerId(1), command, actual);
    assert!(matches!(actual, MagicOutcome::Committed(_)), "{actual:?}");
    assert_eq!(actual, expected);
    assert_eq!(restored.state(), engine.state());
    assert_eq!(restored.batches(), engine.batches());
}

/// Pays a pending mana cost by tapping each offered source, then committing.
pub(super) fn pay_with_offered_sources(
    engine: &mut MagicEngine,
    player: PlayerId,
    command: u64,
    mut outcome: MagicOutcome,
) -> MagicOutcome {
    if let MagicOutcome::SuspendedPayment(payment) = &outcome {
        let answer = MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: crate::ManaPaymentChoice::Pay(crate::PaymentSelection {
                sources: every_offered_source(payment),
                ..crate::PaymentSelection::default()
            }),
        };
        outcome = engine.submit(player_meta(engine, player, command), answer);
    }
    outcome
}

/// Every source the payment offers, one offer a permanent.
fn every_offered_source(
    payment: &crate::PendingManaPaymentDecision,
) -> Vec<crate::ManaAbilityActivation> {
    let mut sources = Vec::<crate::ManaAbilityActivation>::new();
    for offer in &payment.sources {
        if sources.iter().all(|source| source.source != offer.source) {
            sources.push(*offer);
        }
    }
    sources
}

#[test]
fn subgame_return_work_resumes_from_checkpoint_bytes() {
    let pack = CardPack::from_json_lines(&format!(
        "{}\n{}",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/cards/vertical-slice.jsonl"
        )),
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/cards/subgame.jsonl"
        )),
    ))
    .expect("subgame pack");
    let plains = pack.id_for_oracle(PLAINS).expect("plains");
    let forest = pack.id_for_oracle(FOREST).expect("forest");
    let shahrazad = pack.id_for_oracle(SHAHRAZAD).expect("shahrazad");
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    // The first player's three-card library cannot supply a subgame opening hand.
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([6; 16]),
        [97; 32],
        pack.clone(),
        [
            (p1, vec![forest, forest, forest, plains, plains, shahrazad]),
            (p2, vec![forest; 10]),
        ],
        3,
    )
    .expect("engine");
    let mut next = 1;
    let land = object(&engine, plains, ZoneKind::Hand);
    commit_test_command(
        &mut engine,
        &mut next,
        p1,
        MagicCommand::PlayLand { object: land },
    );
    advance_to_main(&mut engine, &mut next, p1, 2);
    let land = object(&engine, plains, ZoneKind::Hand);
    commit_test_command(
        &mut engine,
        &mut next,
        p1,
        MagicCommand::PlayLand { object: land },
    );
    let spell = object(&engine, shahrazad, ZoneKind::Hand);
    let outcome = engine.submit(
        player_meta(&engine, p1, next),
        MagicCommand::CastSpell { object: spell },
    );
    let outcome = pay_with_offered_sources(&mut engine, p1, next, outcome);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    next += 1;
    pass_priority(&mut engine, &mut next, 2);

    // Whoever decides first in the subgame keeps; the other keeps last.
    let first = engine.submit(
        player_meta(&engine, p1, next),
        MagicCommand::KeepOpeningHand,
    );
    let last = if matches!(first, MagicOutcome::Committed(_)) {
        p2
    } else {
        commit_test_command(&mut engine, &mut next, p2, MagicCommand::KeepOpeningHand);
        p1
    };
    if last == p2 {
        next += 1;
    }
    engine.set_work_budget(1).expect("one iteration per slice");
    let mut outcome = engine
        .submit_tracked(
            player_meta(&engine, last, next),
            MagicCommand::KeepOpeningHand,
        )
        .outcome;
    let mut returned = 0;
    for _ in 0..16 {
        if !matches!(outcome, MagicOutcome::WorkYield(_)) {
            break;
        }
        let at_return = engine
            .serialization_record()
            .boundary_work
            .is_some_and(|work| work.stage == BoundaryStage::SubgameReturn);
        let next_slice = if at_return {
            returned += 1;
            let bytes = encode_checkpoint_bytes(&engine);
            let mut restored =
                decode_checkpoint_bytes(&bytes, pack.clone()).expect("subgame-return checkpoint");
            assert_eq!(encode_checkpoint_bytes(&restored), bytes);
            let next_slice = engine.resume_work_tracked().expect("uninterrupted slice");
            assert_eq!(restored.resume_work_tracked(), Some(next_slice.clone()));
            assert_eq!(
                restored.serialization_record(),
                engine.serialization_record()
            );
            next_slice
        } else {
            engine.resume_work_tracked().expect("next work slice")
        };
        outcome = next_slice.outcome;
    }
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert!(returned > 0, "yield during the parent return");
}
