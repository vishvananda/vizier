//! Node-lowered triggered, static and replacement mechanics play as the
//! rules define them: exalted (rule 702.83), persist (702.79), undying
//! (702.93), toxic (702.164), renown (702.112), evolve (702.100), modular
//! (702.43), fading (702.32), bloodthirst (702.54) and bushido (702.45).

use super::test_support::{
    BEARS, CARDS, declare_attack, move_to_zone, object_in, oracle_fixture_pack,
    resolve_unblocked_combat, setup_battlefield_with_pack,
};
use super::{MINUS_ONE_MINUS_ONE_COUNTER, PLUS_ONE_PLUS_ONE_COUNTER, POISON_COUNTER};
use crate::MagicEngine;
use crate::state::{CounterKindId, ObjectRole, ZoneKind};
use vizier_core::{MatchId, ObjectId, PlayerId};

const SUBJECT: &str = "00000000-0000-4000-8000-00000000f301";
const PLAYER: PlayerId = PlayerId(1);

/// The fixture cards and a creature printing `text` with `power` and
/// `toughness`. `extra` names more cards, one JSON object for each line.
fn pack(text: &str, power: u32, toughness: u32, extra: &[&str]) -> crate::CardPack {
    let subject = serde_json::json!({
        "oracle_id": SUBJECT, "name": "Generic Mechanic Subject", "layout": "normal",
        "mana_cost": "{0}", "type_line": "Creature — Scout", "oracle_text": text,
        "power": power.to_string(), "toughness": toughness.to_string(),
    });
    let mut cards = format!("{CARDS}\n{subject}");
    for card in extra {
        cards.push('\n');
        cards.push_str(card);
    }
    oracle_fixture_pack(&cards)
}

type Setup = (
    MagicEngine,
    super::test_support::Driver,
    Vec<ObjectId>,
    Vec<ObjectId>,
);

fn game(seed: u8, pack: crate::CardPack, first: &[&'static str], second: &[&'static str]) -> Setup {
    let (engine, _, driver, first, second) =
        setup_battlefield_with_pack(MatchId([seed; 16]), pack, first, second);
    (engine, driver, first, second)
}

fn power_toughness(engine: &MagicEngine, object: ObjectId) -> (i64, i64) {
    let characteristics = engine
        .current_characteristics(object)
        .expect("characteristics");
    (
        characteristics.power.expect("power").get(),
        characteristics.toughness.expect("toughness").get(),
    )
}

fn counters(engine: &MagicEngine, object: ObjectId, kind: CounterKindId) -> i64 {
    engine
        .state
        .objects()
        .get(object)
        .expect("object")
        .counters
        .get(&kind)
        .map_or(0, |count| count.get())
}

/// The subject dies: it goes from the battlefield to its owner's graveyard.
fn kill(engine: &mut MagicEngine, driver: &mut super::test_support::Driver, object: ObjectId) {
    move_to_zone(
        engine,
        object,
        ZoneKind::Graveyard,
        Some(PLAYER),
        ObjectRole::ZoneCard,
        900,
    );
    driver.pass_window(engine);
}

/// Exalted gives a creature that attacks alone +1/+1 until end of turn.
#[test]
fn exalted_pumps_a_lone_attacker() {
    let (mut engine, mut driver, allies, _) =
        game(1, pack("Exalted", 1, 1, &[]), &[SUBJECT, BEARS], &[]);
    declare_attack(&mut engine, &mut driver, allies[1]);
    assert_eq!(power_toughness(&engine, allies[1]), (3, 3));
    assert_eq!(power_toughness(&engine, allies[0]), (1, 1));
}

/// Persist returns the creature with a -1/-1 counter when it had none.
#[test]
fn persist_returns_the_creature_with_a_minus_counter() {
    let (mut engine, mut driver, allies, _) = game(2, pack("Persist", 2, 2, &[]), &[SUBJECT], &[]);
    kill(&mut engine, &mut driver, allies[0]);
    let returned = object_in(&engine, None, ZoneKind::Battlefield, SUBJECT);
    assert_ne!(returned, allies[0]);
    assert_eq!(counters(&engine, returned, MINUS_ONE_MINUS_ONE_COUNTER), 1);
    assert_eq!(power_toughness(&engine, returned), (1, 1));
    // It had a counter now, so it does not return a second time.
    kill(&mut engine, &mut driver, returned);
    assert!(
        !engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .iter()
            .any(|object| engine.card_definition(*object) == engine.pack.id_for_oracle(SUBJECT))
    );
}

/// Undying returns the creature with a +1/+1 counter when it had none.
#[test]
fn undying_returns_the_creature_with_a_plus_counter() {
    let (mut engine, mut driver, allies, _) = game(3, pack("Undying", 2, 2, &[]), &[SUBJECT], &[]);
    kill(&mut engine, &mut driver, allies[0]);
    let returned = object_in(&engine, None, ZoneKind::Battlefield, SUBJECT);
    assert_eq!(counters(&engine, returned, PLUS_ONE_PLUS_ONE_COUNTER), 1);
    assert_eq!(power_toughness(&engine, returned), (3, 3));
}

/// Toxic N gives the player N poison counters when the creature deals
/// combat damage to them.
#[test]
fn toxic_poisons_the_player_it_damages() {
    let (mut engine, mut driver, allies, _) = game(4, pack("Toxic 2", 2, 2, &[]), &[SUBJECT], &[]);
    declare_attack(&mut engine, &mut driver, allies[0]);
    resolve_unblocked_combat(&mut engine, &mut driver);
    let defender = &engine.state.active_instance().players[&PlayerId(2)];
    assert_eq!(defender.counters[&POISON_COUNTER].get(), 2);
}

/// Renown N puts N +1/+1 counters on the creature when it first deals
/// combat damage to a player.
#[test]
fn renown_adds_counters_on_the_first_combat_damage_to_a_player() {
    let (mut engine, mut driver, allies, _) = game(5, pack("Renown 2", 2, 2, &[]), &[SUBJECT], &[]);
    declare_attack(&mut engine, &mut driver, allies[0]);
    resolve_unblocked_combat(&mut engine, &mut driver);
    driver.resolve(&mut engine);
    assert_eq!(counters(&engine, allies[0], PLUS_ONE_PLUS_ONE_COUNTER), 2);
    assert_eq!(power_toughness(&engine, allies[0]), (4, 4));
}

const OPPONENT: PlayerId = PlayerId(2);

/// A card of a puzzle: its text and where it starts.
struct Card {
    name: &'static str,
    type_line: &'static str,
    text: &'static str,
    owner: PlayerId,
    zone: ZoneKind,
    stats: (u32, u32),
}

fn card(
    name: &'static str,
    type_line: &'static str,
    text: &'static str,
    owner: PlayerId,
    zone: ZoneKind,
) -> Card {
    Card {
        name,
        type_line,
        text,
        owner,
        zone,
        stats: (2, 2),
    }
}

/// A puzzle in the first player's main phase holding `cards`, and a few
/// cards in each library to draw. Every card costs {0}.
fn puzzle(seed: u8, cards: &[Card]) -> (MagicEngine, super::test_support::Driver) {
    puzzle_with_route(seed, cards, false)
}

fn puzzle_with_route(
    seed: u8,
    cards: &[Card],
    node_only: bool,
) -> (MagicEngine, super::test_support::Driver) {
    let mut lines = Vec::new();
    for (index, card) in cards.iter().enumerate() {
        let mut json = serde_json::json!({
            "oracle_id": format!("00000000-0000-4000-8000-00000000f4{index:02x}"),
            "name": card.name, "layout": "normal", "mana_cost": "{0}",
            "type_line": card.type_line, "oracle_text": card.text,
        });
        if card.type_line.starts_with("Creature") || card.type_line.starts_with("Artifact Creature")
        {
            json["power"] = card.stats.0.to_string().into();
            json["toughness"] = card.stats.1.to_string().into();
        }
        lines.push(json.to_string());
    }
    lines.push(
        serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000f4ff", "name": "Generic Filler",
            "layout": "normal", "mana_cost": "{0}", "type_line": "Creature — Bird",
            "oracle_text": "", "power": "1", "toughness": "1",
        })
        .to_string(),
    );
    let source = lines.join("\n");
    let pack = if node_only {
        super::test_support::node_fixture_pack(&source)
    } else {
        crate::CardPack::from_json_lines(&source).expect("pack")
    };
    let id = |name| pack.id_for_name(name).expect("definition");
    let place = |definition, owner, zone| crate::PuzzleCard {
        definition,
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut placed: Vec<_> = cards
        .iter()
        .map(|card| place(id(card.name), card.owner, card.zone))
        .collect();
    for owner in [PLAYER, OPPONENT] {
        for _ in 0..4 {
            placed.push(place(id("Generic Filler"), owner, ZoneKind::Library));
        }
    }
    let mut engine = MagicEngine::new_puzzle(
        MatchId([seed; 16]),
        [seed; 32],
        pack,
        &crate::PuzzleSetup {
            life: [20, 20],
            cards: placed,
        },
    )
    .expect("puzzle");
    let mut driver = super::test_support::Driver::new();
    driver.enter_main(&mut engine);
    (engine, driver)
}

fn named(engine: &MagicEngine, zone: ZoneKind, player: Option<PlayerId>, name: &str) -> ObjectId {
    let definition = engine.pack.id_for_name(name).expect("definition");
    engine
        .objects_in(engine.location(zone, player))
        .iter()
        .copied()
        .find(|object| engine.card_definition(*object) == Some(definition))
        .unwrap_or_else(|| panic!("{name} not in {zone:?}"))
}

fn life(engine: &MagicEngine, player: PlayerId) -> i64 {
    engine.player(player).expect("player").life.get()
}

/// Cast a free spell and let the stack empty: each pass resolves the top
/// object, and a trigger the cast or its entry causes goes on the stack.
fn cast(engine: &mut MagicEngine, driver: &mut super::test_support::Driver, object: ObjectId) {
    driver.commit(engine, PLAYER, crate::MagicCommand::CastSpell { object });
    settle(engine, driver);
}

/// How a test answers the decisions its game asks for.
#[derive(Clone, Copy, Default)]
struct Answers {
    /// The object a target decision picks.
    target: Option<ObjectId>,
    /// Whether an optional choice or payment is accepted.
    pay: bool,
    /// The option a replacement decision picks.
    replacement: u32,
    roots: bool,
}

fn settle(engine: &mut MagicEngine, driver: &mut super::test_support::Driver) {
    settle_with(engine, driver, Answers::default());
}

/// Pass priority until the stack is empty, answering the decisions the
/// game asks for.
fn settle_with(
    engine: &mut MagicEngine,
    driver: &mut super::test_support::Driver,
    answers: Answers,
) {
    for _ in 0..40 {
        if let Some(pending) = engine.pending_command_id() {
            driver.next_command = pending.0;
        }
        if let Some(decision) = engine.pending_target_decision() {
            let target = answers.target.expect("a target decision");
            let command = decision
                .choose_single(crate::Target::Object(target))
                .expect("legal target");
            driver.commit(engine, decision.player, command);
        } else if let Some(decision) = engine.pending_value_decision() {
            if answers.roots {
                for viewer in [PlayerId(1), PlayerId(2)] {
                    let graph = engine.semantic_reference_graph(viewer).unwrap();
                    assert_eq!(
                        graph.pending_value_choice.is_some(),
                        viewer == decision.player
                    );
                }
                super::test_support::assert_recipient_roots(engine);
            }
            // A yes-or-no choice: `pay` answers yes.
            let command = crate::MagicCommand::ChooseValue {
                decision_id: decision.id,
                decision_revision: decision.expected_revision,
                value: crate::state::DecisionValue::Bool(answers.pay),
            };
            driver.commit(engine, decision.player, command);
        } else if let Some(decision) = engine.pending_payment() {
            let choice = if answers.pay {
                super::test_support::commit_staged()
            } else {
                super::ManaPaymentChoice::Cancel
            };
            let command = crate::MagicCommand::ChoosePayment {
                decision_id: decision.id,
                decision_revision: decision.expected_revision,
                choice,
            };
            driver.commit(engine, decision.player, command);
        } else if let Some(decision) = engine.pending_object_choice_decision() {
            let command = if answers.pay {
                decision.choose(decision.candidates[0]).expect("payment")
            } else {
                decision.cancel()
            };
            driver.commit(engine, decision.player, command);
        } else if let Some(decision) = engine.pending_replacement_decision() {
            let command = decision.choose(answers.replacement).expect("option");
            driver.commit(engine, decision.player, command);
        } else if engine.stack_objects().is_empty() {
            return;
        } else {
            driver.pass_holder(engine);
        }
    }
    panic!("the game did not settle");
}

/// Rampage counts blockers beyond the first when its trigger resolves.
#[test]
fn rampage_counts_only_blockers_beyond_the_first_through_nodes() {
    for count in [1, 2] {
        let mut cards = vec![
            card(
                "Rampaging Witness",
                "Creature — Giant",
                "Rampage 2",
                PLAYER,
                ZoneKind::Battlefield,
            ),
            card(
                "First Blocker",
                "Creature — Bear",
                "",
                OPPONENT,
                ZoneKind::Battlefield,
            ),
        ];
        if count == 2 {
            cards.push(card(
                "Second Blocker",
                "Creature — Bear",
                "",
                OPPONENT,
                ZoneKind::Battlefield,
            ));
        }
        let (mut engine, mut driver) = puzzle_with_route(97, &cards, true);
        let attacker = named(&engine, ZoneKind::Battlefield, None, "Rampaging Witness");
        let first = named(&engine, ZoneKind::Battlefield, None, "First Blocker");
        let mut blocks = vec![crate::BlockAssignment {
            blocker: first,
            attacker,
        }];
        if count == 2 {
            blocks.push(crate::BlockAssignment {
                blocker: named(&engine, ZoneKind::Battlefield, None, "Second Blocker"),
                attacker,
            });
        }
        declare_attack(&mut engine, &mut driver, attacker);
        driver.commit(
            &mut engine,
            OPPONENT,
            crate::MagicCommand::DeclareBlockers { blocks },
        );
        driver.checkpoint(&engine);
        super::test_support::assert_recipient_roots(&engine);
        settle(&mut engine, &mut driver);
        assert_eq!(
            power_toughness(&engine, attacker),
            if count == 2 { (4, 4) } else { (2, 2) }
        );
        driver.checkpoint(&engine);
        super::test_support::assert_recipient_roots(&engine);
    }
}

/// Bushido N gives the creature +N/+N until end of turn when it blocks or
/// becomes blocked (rule 702.45a).
#[test]
fn bushido_pumps_a_blocked_attacker() {
    let (mut engine, mut driver) = puzzle(
        10,
        &[
            card(
                "Generic Samurai",
                "Creature — Samurai",
                "Bushido 2",
                PLAYER,
                ZoneKind::Battlefield,
            ),
            card(
                "Generic Blocker",
                "Creature — Wall",
                "",
                OPPONENT,
                ZoneKind::Battlefield,
            ),
        ],
    );
    let samurai = named(&engine, ZoneKind::Battlefield, None, "Generic Samurai");
    let blocker = named(&engine, ZoneKind::Battlefield, None, "Generic Blocker");
    declare_attack(&mut engine, &mut driver, samurai);
    driver.commit(
        &mut engine,
        OPPONENT,
        crate::MagicCommand::DeclareBlockers {
            blocks: vec![crate::BlockAssignment {
                blocker,
                attacker: samurai,
            }],
        },
    );
    settle(&mut engine, &mut driver);
    assert_eq!(power_toughness(&engine, samurai), (4, 4));
}

/// Evolve puts a +1/+1 counter on the creature when a creature with
/// greater power or toughness enters under its controller (702.100a).
#[test]
fn evolve_counts_only_a_bigger_entrant() {
    for (stats, expected) in [((3, 3), 1), ((1, 1), 0)] {
        let mut entrant = card(
            "Generic Entrant",
            "Creature — Bear",
            "",
            PLAYER,
            ZoneKind::Hand,
        );
        entrant.stats = stats;
        let mut subject = card(
            "Generic Evolver",
            "Creature — Lizard",
            "Evolve",
            PLAYER,
            ZoneKind::Battlefield,
        );
        subject.stats = (2, 2);
        let (mut engine, mut driver) = puzzle(11, &[subject, entrant]);
        let evolver = named(&engine, ZoneKind::Battlefield, None, "Generic Evolver");
        let hand = named(&engine, ZoneKind::Hand, Some(PLAYER), "Generic Entrant");
        cast(&mut engine, &mut driver, hand);
        assert_eq!(
            counters(&engine, evolver, PLUS_ONE_PLUS_ONE_COUNTER),
            expected
        );
    }
}

/// Bloodthirst N enters with N +1/+1 counters if an opponent was dealt
/// damage this turn (702.54a).
#[test]
fn bloodthirst_needs_damage_to_an_opponent() {
    for (zap, expected) in [(true, 2), (false, 0)] {
        let mut subject = card(
            "Generic Thirster",
            "Creature — Vampire",
            "Bloodthirst 2",
            PLAYER,
            ZoneKind::Hand,
        );
        subject.stats = (1, 1);
        let (mut engine, mut driver) = puzzle(
            12,
            &[
                subject,
                card(
                    "Generic Zap",
                    "Instant",
                    "Generic Zap deals 1 damage to target player.",
                    PLAYER,
                    ZoneKind::Hand,
                ),
            ],
        );
        if zap {
            let spell = named(&engine, ZoneKind::Hand, Some(PLAYER), "Generic Zap");
            driver.cast_target(&mut engine, PLAYER, spell, crate::Target::Player(OPPONENT));
            settle(&mut engine, &mut driver);
            assert_eq!(life(&engine, OPPONENT), 19);
        }
        let hand = named(&engine, ZoneKind::Hand, Some(PLAYER), "Generic Thirster");
        cast(&mut engine, &mut driver, hand);
        let thirster = named(&engine, ZoneKind::Battlefield, None, "Generic Thirster");
        assert_eq!(
            counters(&engine, thirster, PLUS_ONE_PLUS_ONE_COUNTER),
            expected
        );
    }
}

/// Modular N enters with N +1/+1 counters (702.43a). Cast, the creature
/// enters through the engine's own replacement.
#[test]
fn modular_enters_with_its_counters() {
    let mut subject = card(
        "Generic Module",
        "Artifact Creature — Construct",
        "Modular 2",
        PLAYER,
        ZoneKind::Hand,
    );
    subject.stats = (0, 0);
    let (mut engine, mut driver) = puzzle(13, &[subject]);
    let hand = named(&engine, ZoneKind::Hand, Some(PLAYER), "Generic Module");
    cast(&mut engine, &mut driver, hand);
    let module = named(&engine, ZoneKind::Battlefield, None, "Generic Module");
    assert_eq!(counters(&engine, module, PLUS_ONE_PLUS_ONE_COUNTER), 2);
    assert_eq!(power_toughness(&engine, module), (2, 2));
}

/// Fading N enters with N fade counters and removes one at each of its
/// controller's upkeeps; if it cannot, it is sacrificed (702.32a).
#[test]
fn fading_removes_counters_then_sacrifices() {
    let mut subject = card(
        "Generic Fader",
        "Creature — Illusion",
        "Fading 1",
        PLAYER,
        ZoneKind::Hand,
    );
    subject.stats = (2, 2);
    let (mut engine, mut driver) = puzzle(14, &[subject]);
    let hand = named(&engine, ZoneKind::Hand, Some(PLAYER), "Generic Fader");
    cast(&mut engine, &mut driver, hand);
    let fader = named(&engine, ZoneKind::Battlefield, None, "Generic Fader");
    assert_eq!(
        counters(&engine, fader, super::counter_kind::FADE_COUNTER),
        1
    );
    // Through the opponent's turn to this player's next upkeep.
    driver.finish_turn(&mut engine);
    driver.finish_turn(&mut engine);
    settle(&mut engine, &mut driver);
    let fader = named(&engine, ZoneKind::Battlefield, None, "Generic Fader");
    assert_eq!(
        counters(&engine, fader, super::counter_kind::FADE_COUNTER),
        0
    );
    driver.finish_turn(&mut engine);
    driver.finish_turn(&mut engine);
    settle(&mut engine, &mut driver);
    named(&engine, ZoneKind::Graveyard, Some(PLAYER), "Generic Fader");
}

/// Storm puts a copy on the stack for each spell cast before it this turn
/// (702.40a).
#[test]
fn storm_copies_for_each_earlier_spell() {
    let (mut engine, mut driver) = puzzle(
        15,
        &[
            card(
                "Generic Free",
                "Instant",
                "You gain 1 life.",
                PLAYER,
                ZoneKind::Hand,
            ),
            card(
                "Generic Free Two",
                "Instant",
                "You gain 1 life.",
                PLAYER,
                ZoneKind::Hand,
            ),
            card(
                "Generic Stormy",
                "Instant",
                "Storm\nYou gain 1 life.",
                PLAYER,
                ZoneKind::Hand,
            ),
        ],
    );
    for name in ["Generic Free", "Generic Free Two"] {
        let spell = named(&engine, ZoneKind::Hand, Some(PLAYER), name);
        cast(&mut engine, &mut driver, spell);
    }
    assert_eq!(life(&engine, PLAYER), 22);
    let storm = named(&engine, ZoneKind::Hand, Some(PLAYER), "Generic Stormy");
    cast(&mut engine, &mut driver, storm);
    // The original and two copies.
    assert_eq!(life(&engine, PLAYER), 25);
}

/// Modular moves its counters to a target artifact creature as it dies
/// (702.43a).
#[test]
fn modular_moves_its_counters_when_it_dies() {
    let mut module = card(
        "Generic Module",
        "Artifact Creature — Construct",
        "Modular 2",
        PLAYER,
        ZoneKind::Hand,
    );
    module.stats = (0, 0);
    let mut golem = card(
        "Generic Golem",
        "Artifact Creature — Golem",
        "",
        PLAYER,
        ZoneKind::Battlefield,
    );
    golem.stats = (1, 1);
    let (mut engine, mut driver) = puzzle(
        16,
        &[
            module,
            golem,
            card(
                "Generic Smite",
                "Instant",
                "Destroy target creature.",
                PLAYER,
                ZoneKind::Hand,
            ),
        ],
    );
    let hand = named(&engine, ZoneKind::Hand, Some(PLAYER), "Generic Module");
    cast(&mut engine, &mut driver, hand);
    let module = named(&engine, ZoneKind::Battlefield, None, "Generic Module");
    let smite = named(&engine, ZoneKind::Hand, Some(PLAYER), "Generic Smite");
    let golem = named(&engine, ZoneKind::Battlefield, None, "Generic Golem");
    driver.cast_target(&mut engine, PLAYER, smite, crate::Target::Object(module));
    let answers = Answers {
        target: Some(golem),
        pay: true,
        ..Answers::default()
    };
    settle_with(&mut engine, &mut driver, answers);
    let golem = named(&engine, ZoneKind::Battlefield, None, "Generic Golem");
    assert_eq!(counters(&engine, golem, PLUS_ONE_PLUS_ONE_COUNTER), 2);
    assert_eq!(power_toughness(&engine, golem), (3, 3));
}

fn zone_count(engine: &MagicEngine, zone: ZoneKind, player: PlayerId) -> usize {
    engine.objects_in(engine.location(zone, Some(player))).len()
}

/// Echo: at the next upkeep its controller pays the echo cost or sacrifices
/// the permanent (702.30a).
#[test]
fn echo_is_paid_or_the_creature_is_sacrificed() {
    for pay in [true, false] {
        let (mut engine, mut driver) = puzzle(
            17,
            &[card(
                "Generic Echoer",
                "Creature — Beast",
                "Echo {0}",
                PLAYER,
                ZoneKind::Hand,
            )],
        );
        let hand = named(&engine, ZoneKind::Hand, Some(PLAYER), "Generic Echoer");
        cast(&mut engine, &mut driver, hand);
        driver.finish_turn(&mut engine);
        driver.finish_turn(&mut engine);
        settle_with(
            &mut engine,
            &mut driver,
            Answers {
                pay,
                ..Answers::default()
            },
        );
        if pay {
            named(&engine, ZoneKind::Battlefield, None, "Generic Echoer");
        } else {
            named(&engine, ZoneKind::Graveyard, Some(PLAYER), "Generic Echoer");
        }
    }
}

/// Soulshift N returns a Spirit card with mana value N or less from the
/// graveyard to hand when the creature dies (702.46a).
#[test]
fn soulshift_returns_a_spirit_card() {
    let (mut engine, mut driver) = puzzle(
        18,
        &[
            card(
                "Generic Shifter",
                "Creature — Spirit",
                "Soulshift 2",
                PLAYER,
                ZoneKind::Battlefield,
            ),
            card(
                "Generic Ghost",
                "Creature — Spirit",
                "",
                PLAYER,
                ZoneKind::Graveyard,
            ),
            card(
                "Generic Smite",
                "Instant",
                "Destroy target creature.",
                PLAYER,
                ZoneKind::Hand,
            ),
        ],
    );
    let shifter = named(&engine, ZoneKind::Battlefield, None, "Generic Shifter");
    let ghost = named(&engine, ZoneKind::Graveyard, Some(PLAYER), "Generic Ghost");
    let smite = named(&engine, ZoneKind::Hand, Some(PLAYER), "Generic Smite");
    driver.cast_target(&mut engine, PLAYER, smite, crate::Target::Object(shifter));
    settle_with(
        &mut engine,
        &mut driver,
        Answers {
            target: Some(ghost),
            pay: true,
            ..Answers::default()
        },
    );
    named(&engine, ZoneKind::Hand, Some(PLAYER), "Generic Ghost");
    named(
        &engine,
        ZoneKind::Graveyard,
        Some(PLAYER),
        "Generic Shifter",
    );
}

/// Dredge N lets the player mill N cards instead of drawing, returning the
/// card from the graveyard to hand (702.52a).
#[test]
fn dredge_replaces_a_draw() {
    let (mut engine, mut driver) = puzzle(
        19,
        &[
            card(
                "Generic Dredger",
                "Creature — Zombie",
                "Dredge 2",
                PLAYER,
                ZoneKind::Graveyard,
            ),
            card(
                "Generic Draw",
                "Instant",
                "Draw a card.",
                PLAYER,
                ZoneKind::Hand,
            ),
        ],
    );
    let library = zone_count(&engine, ZoneKind::Library, PLAYER);
    let hand = zone_count(&engine, ZoneKind::Hand, PLAYER);
    let draw = named(&engine, ZoneKind::Hand, Some(PLAYER), "Generic Draw");
    driver.commit(
        &mut engine,
        PLAYER,
        crate::MagicCommand::CastSpell { object: draw },
    );
    // Option 1 skips the draw; the dredge replacement then mills.
    settle_with(
        &mut engine,
        &mut driver,
        Answers {
            pay: true,
            replacement: 1,
            ..Answers::default()
        },
    );
    named(&engine, ZoneKind::Hand, Some(PLAYER), "Generic Dredger");
    // The spell left the hand, the dredged card came in; two cards milled.
    assert_eq!(zone_count(&engine, ZoneKind::Hand, PLAYER), hand);
    assert_eq!(zone_count(&engine, ZoneKind::Library, PLAYER), library - 2);
}

/// Casualty N lets the caster sacrifice a creature of power N or more as
/// they cast the spell; the trigger then copies the spell (702.153a).
#[test]
fn casualty_copies_a_spell_when_a_creature_is_sacrificed() {
    for (mode, gained) in [(2, 2), (1, 1)] {
        let (mut engine, mut driver) = puzzle(
            20,
            &[
                card(
                    "Generic Fodder",
                    "Creature — Bird",
                    "",
                    PLAYER,
                    ZoneKind::Battlefield,
                ),
                card(
                    "Generic Casual",
                    "Instant",
                    "Casualty 1\nYou gain 1 life.",
                    PLAYER,
                    ZoneKind::Hand,
                ),
            ],
        );
        let spell = named(&engine, ZoneKind::Hand, Some(PLAYER), "Generic Casual");
        let outcome = driver.submit(
            &mut engine,
            PLAYER,
            crate::MagicCommand::CastSpell { object: spell },
            String::new(),
        );
        let crate::MagicOutcome::SuspendedModes(decision) = outcome else {
            panic!("casualty choice: {outcome:?}");
        };
        let fodder = named(&engine, ZoneKind::Battlefield, None, "Generic Fodder");
        let outcome = driver.submit(
            &mut engine,
            PLAYER,
            decision
                .choose_modes(vec![crate::state::ModeId(mode)])
                .expect("mode"),
            String::new(),
        );
        let crate::MagicOutcome::SuspendedPayment(payment) = outcome else {
            panic!("casualty payment: {outcome:?}");
        };
        driver.commit(
            &mut engine,
            PLAYER,
            crate::MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: super::ManaPaymentChoice::AutoPay {
                    sacrifices: if mode == 2 { vec![fodder] } else { Vec::new() },
                },
            },
        );
        settle_with(
            &mut engine,
            &mut driver,
            Answers {
                pay: true,
                ..Answers::default()
            },
        );
        assert_eq!(life(&engine, PLAYER), 20 + gained);
        let sacrificed = engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .iter()
            .all(|object| {
                engine.card_definition(*object) != engine.pack.id_for_name("Generic Fodder")
            });
        assert_eq!(sacrificed, mode == 2);
    }
}

/// Cumulative upkeep puts an age counter on the permanent at each of its
/// controller's upkeeps, then sacrifices it unless they pay for each
/// counter (702.24a).
#[test]
fn cumulative_upkeep_adds_a_counter_and_asks_for_payment() {
    for pay in [true, false] {
        let mut subject = card(
            "Generic Ager",
            "Creature — Elemental",
            "Cumulative upkeep {0}",
            PLAYER,
            ZoneKind::Hand,
        );
        subject.stats = (2, 2);
        let (mut engine, mut driver) = puzzle(21, &[subject]);
        let hand = named(&engine, ZoneKind::Hand, Some(PLAYER), "Generic Ager");
        cast(&mut engine, &mut driver, hand);
        driver.finish_turn(&mut engine);
        driver.finish_turn(&mut engine);
        settle_with(
            &mut engine,
            &mut driver,
            Answers {
                pay,
                ..Answers::default()
            },
        );
        if pay {
            let ager = named(&engine, ZoneKind::Battlefield, None, "Generic Ager");
            assert_eq!(counters(&engine, ager, super::counter_kind::AGE_COUNTER), 1);
        } else {
            named(&engine, ZoneKind::Graveyard, Some(PLAYER), "Generic Ager");
        }
    }
}

/// Fabricate N puts N +1/+1 counters on the creature or creates N Servo
/// tokens as it enters (702.123a).
#[test]
fn fabricate_makes_counters_or_servos() {
    for counters_chosen in [true, false] {
        let mut subject = card(
            "Generic Fabricator",
            "Creature — Artificer",
            "Fabricate 2",
            PLAYER,
            ZoneKind::Hand,
        );
        subject.stats = (1, 1);
        let (mut engine, mut driver) = puzzle_with_route(22, &[subject], true);
        super::test_support::assert_recipient_roots(&engine);
        let hand = named(&engine, ZoneKind::Hand, Some(PLAYER), "Generic Fabricator");
        driver.commit(
            &mut engine,
            PLAYER,
            crate::MagicCommand::CastSpell { object: hand },
        );
        settle_with(
            &mut engine,
            &mut driver,
            Answers {
                pay: counters_chosen,
                roots: true,
                ..Answers::default()
            },
        );
        super::test_support::assert_recipient_roots(&engine);
        let fabricator = named(&engine, ZoneKind::Battlefield, None, "Generic Fabricator");
        let creatures = engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .len();
        if counters_chosen {
            assert_eq!(counters(&engine, fabricator, PLUS_ONE_PLUS_ONE_COUNTER), 2);
            assert_eq!(creatures, 1);
        } else {
            assert_eq!(counters(&engine, fabricator, PLUS_ONE_PLUS_ONE_COUNTER), 0);
            assert_eq!(creatures, 3);
        }
    }
}

// Printed sources retain their real Oracle identities and complete rules text.
const TAKENO_BUSHIDO_CARDS: &str = r#"{"oracle_id":"f995e0cc-b2bd-41c3-8c08-c8873312cebe","name":"Takeno, Samurai General","layout":"normal","mana_cost":"{5}{W}","type_line":"Legendary Creature — Human Samurai","oracle_text":"Bushido 2 (Whenever this creature blocks or becomes blocked, it gets +2/+2 until end of turn.)\nEach other Samurai creature you control gets +1/+1 for each point of bushido it has.","power":"3","toughness":"3"}
{"oracle_id":"54970935-b3d3-4f65-a262-c4975f2787e5","name":"Devoted Retainer","layout":"normal","mana_cost":"{W}","type_line":"Creature — Human Samurai","oracle_text":"Bushido 1 (Whenever this creature blocks or becomes blocked, it gets +1/+1 until end of turn.)","power":"1","toughness":"1"}
{"oracle_id":"177248b7-f3fd-42f8-b325-2625a2bb28ff","name":"Jade Avenger","layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Frog Samurai","oracle_text":"Bushido 2 (Whenever this creature blocks or becomes blocked, it gets +2/+2 until end of turn.)","power":"2","toughness":"2"}
{"oracle_id":"cb9fa34d-1d5f-461c-acad-bc573d41ceb2","name":"Jukai Trainee","layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Human Samurai","oracle_text":"Whenever this creature blocks or becomes blocked, it gets +1/+1 until end of turn.","power":"2","toughness":"2"}
{"oracle_id":"14c8f55d-d177-4c25-a931-ebeb9e6062a0","name":"Grizzly Bears","layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Bear","oracle_text":"","power":"2","toughness":"2"}
{"oracle_id":"bc71ebf6-2056-41f7-be35-b2e5c34afa99","name":"Plains","layout":"normal","mana_cost":"","type_line":"Basic Land — Plains","oracle_text":"({T}: Add {W}.)","keywords":[],"produced_mana":["W"]}
{"oracle_id":"b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6","name":"Forest","layout":"normal","mana_cost":"","type_line":"Basic Land — Forest","oracle_text":"({T}: Add {G}.)","keywords":[],"produced_mana":["G"]}"#;

const TAKENO_PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const TAKENO_FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const TAKENO_RETAINER: &str = "54970935-b3d3-4f65-a262-c4975f2787e5";
const TAKENO_AVENGER: &str = "177248b7-f3fd-42f8-b325-2625a2bb28ff";
const TAKENO_TRAINEE: &str = "cb9fa34d-1d5f-461c-acad-bc573d41ceb2";
const TAKENO_GENERAL: &str = "f995e0cc-b2bd-41c3-8c08-c8873312cebe";
const TAKENO_BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";

// Make mana through the printed basic lands and cast the printed spell.
fn takeno_cast(
    engine: &mut MagicEngine,
    driver: &mut super::test_support::Driver,
    player: PlayerId,
    oracle: &str,
    colored_land: &str,
    total: usize,
) {
    let battlefield = engine.location(ZoneKind::Battlefield, None);
    let colored = engine.pack.id_for_oracle(colored_land).expect("basic land");
    let plains = engine.pack.id_for_oracle(TAKENO_PLAINS).expect("Plains");
    let forest = engine.pack.id_for_oracle(TAKENO_FOREST).expect("Forest");
    let available = engine
        .objects_in(battlefield)
        .iter()
        .copied()
        .filter(|object| {
            engine.owner(*object) == Some(player)
                && [Some(plains), Some(forest)].contains(&engine.card_definition(*object))
                && matches!(
                    engine.state.objects().get(*object).map(|state| &state.role),
                    Some(ObjectRole::Permanent(permanent)) if !permanent.tapped
                )
        })
        .collect::<Vec<_>>();
    let required = *available
        .iter()
        .find(|object| engine.card_definition(**object) == Some(colored))
        .expect("colored source");
    let sources = std::iter::once(required)
        .chain(available.into_iter().filter(|object| *object != required))
        .take(total)
        .collect::<Vec<_>>();
    assert_eq!(sources.len(), total);
    for source in sources {
        driver.commit(
            engine,
            player,
            crate::MagicCommand::ActivateManaAbility {
                activation: super::ManaAbilityActivation {
                    source,
                    ability_ordinal: 0,
                    mana_kind: None,
                    sacrifice: None,
                    counters_removed: None,
                },
            },
        );
    }
    let spell = super::test_support::object_in(engine, Some(player), ZoneKind::Hand, oracle);
    driver.commit(
        engine,
        player,
        crate::MagicCommand::CastSpell { object: spell },
    );
    settle(engine, driver);
}

fn takeno_bushido_game(with_takeno: bool) -> (MagicEngine, super::test_support::Driver) {
    let pack = super::test_support::node_fixture_pack(TAKENO_BUSHIDO_CARDS);
    let lands = [
        TAKENO_PLAINS,
        TAKENO_FOREST,
        TAKENO_FOREST,
        TAKENO_PLAINS,
        TAKENO_PLAINS,
        TAKENO_PLAINS,
    ];
    // The extra library cards let each player draw through the setup turns.
    let mut first = vec![TAKENO_PLAINS; 20];
    first.extend([
        TAKENO_PLAINS,
        TAKENO_FOREST,
        TAKENO_FOREST,
        TAKENO_RETAINER,
        TAKENO_AVENGER,
        TAKENO_TRAINEE,
        TAKENO_GENERAL,
    ]);
    let mut second = vec![TAKENO_PLAINS; 20];
    second.extend([
        TAKENO_PLAINS,
        TAKENO_FOREST,
        TAKENO_FOREST,
        TAKENO_RETAINER,
        TAKENO_BEAR,
        TAKENO_PLAINS,
        TAKENO_PLAINS,
    ]);
    let mut engine = super::test_support::engine_with_cardpack_and_opening(
        MatchId([104; 16]),
        pack,
        &first,
        &second,
        7,
    );
    let mut driver = super::test_support::Driver::new();
    for (turn, land) in lands.into_iter().enumerate() {
        for player in [PLAYER, OPPONENT] {
            driver.enter_main(&mut engine);
            assert_eq!(engine.active_player(), Some(player));
            super::test_support::play_land(&mut engine, &mut driver, player, land);
            match (turn, player) {
                (0, _) => takeno_cast(
                    &mut engine,
                    &mut driver,
                    player,
                    TAKENO_RETAINER,
                    TAKENO_PLAINS,
                    1,
                ),
                (1, PLAYER) => takeno_cast(
                    &mut engine,
                    &mut driver,
                    player,
                    TAKENO_AVENGER,
                    TAKENO_FOREST,
                    2,
                ),
                (1, OPPONENT) => takeno_cast(
                    &mut engine,
                    &mut driver,
                    player,
                    TAKENO_BEAR,
                    TAKENO_FOREST,
                    2,
                ),
                (2, PLAYER) => takeno_cast(
                    &mut engine,
                    &mut driver,
                    player,
                    TAKENO_TRAINEE,
                    TAKENO_FOREST,
                    2,
                ),
                (5, PLAYER) if with_takeno => takeno_cast(
                    &mut engine,
                    &mut driver,
                    player,
                    TAKENO_GENERAL,
                    TAKENO_PLAINS,
                    6,
                ),
                _ => {}
            }
            driver.finish_turn(&mut engine);
        }
    }
    driver.enter_main(&mut engine);
    assert_eq!(engine.active_player(), Some(PLAYER));
    (engine, driver)
}

fn takeno_owned(engine: &MagicEngine, owner: PlayerId, name: &str) -> ObjectId {
    let definition = engine.pack.id_for_name(name).expect("printed definition");
    engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .find(|object| {
            engine.owner(*object) == Some(owner)
                && engine.card_definition(*object) == Some(definition)
        })
        .expect("printed permanent")
}

#[test]
fn takeno_values_each_other_controlled_samurais_own_bushido() {
    for with_takeno in [false, true] {
        let (engine, _) = takeno_bushido_game(with_takeno);
        let stats = |owner, name| power_toughness(&engine, takeno_owned(&engine, owner, name));
        assert_eq!(
            stats(PLAYER, "Devoted Retainer"),
            if with_takeno { (2, 2) } else { (1, 1) }
        );
        assert_eq!(
            stats(PLAYER, "Jade Avenger"),
            if with_takeno { (4, 4) } else { (2, 2) }
        );
        // Jukai's similar printed combat trigger is not a bushido ability.
        assert_eq!(stats(PLAYER, "Jukai Trainee"), (2, 2));
        assert_eq!(stats(OPPONENT, "Devoted Retainer"), (1, 1));
        if with_takeno {
            assert_eq!(stats(PLAYER, "Takeno, Samurai General"), (3, 3));
        }
    }
}

#[test]
fn takeno_static_bonus_and_printed_bushido_trigger_both_apply_in_combat() {
    for with_takeno in [false, true] {
        let (mut engine, mut driver) = takeno_bushido_game(with_takeno);
        let attacker = takeno_owned(&engine, PLAYER, "Jade Avenger");
        let blocker = takeno_owned(&engine, OPPONENT, "Grizzly Bears");
        let before = if with_takeno { (4, 4) } else { (2, 2) };
        assert_eq!(power_toughness(&engine, attacker), before);
        declare_attack(&mut engine, &mut driver, attacker);
        driver.commit(
            &mut engine,
            OPPONENT,
            crate::MagicCommand::DeclareBlockers {
                blocks: vec![crate::BlockAssignment { blocker, attacker }],
            },
        );
        assert_eq!(power_toughness(&engine, attacker), before);
        settle(&mut engine, &mut driver);
        assert_eq!(
            power_toughness(&engine, attacker),
            (before.0 + 2, before.1 + 2)
        );
    }
}
