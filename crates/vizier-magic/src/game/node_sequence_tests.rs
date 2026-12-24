//! A node-lowered ability whose action waits for a player's decision
//! resumes after the decision (rules 608.2c and 608.2d): the draw happens,
//! the discard waits for the choice and then completes.

use super::test_support::{Driver, assert_recipient_roots, object_in, oracle_fixture_pack};
use crate::state::ZoneKind;
use crate::{
    AbilityActivation, CardPack, MagicCommand, MagicEngine, MagicOutcome,
    PendingObjectChoiceDecision, PendingObjectGroupDecision, PuzzleCard, PuzzleSetup, Target,
};
use vizier_core::{MatchId, ObjectId, PlayerId};

const PLAYER: PlayerId = PlayerId(1);
const SPELL: &str = "00000000-0000-4000-8000-00000000c001";
const CARD: &str = "00000000-0000-4000-8000-00000000c002";
const FOREST: &str = "00000000-0000-4000-8000-00000000c003";

/// A pack of the card under test and a plain creature card. The card under
/// test must compile through node lowering.
fn cards(type_line: &str, text: &str, mechanic: &str) -> CardPack {
    let lines = [
        serde_json::json!({
            "oracle_id": SPELL, "name": "Generic Sequence Card", "layout": "normal",
            "mana_cost": "{0}", "type_line": type_line, "oracle_text": text,
            "keywords": [], "power": "1", "toughness": "1",
        }),
        serde_json::json!({
            "oracle_id": CARD, "name": "Generic Library Elf", "layout": "normal",
            "mana_cost": "{0}", "type_line": "Creature — Elf", "oracle_text": "",
            "power": "1", "toughness": "1", "keywords": [],
        }),
        serde_json::json!({
            "oracle_id": FOREST, "name": "Generic Forest", "layout": "normal",
            "type_line": "Basic Land — Forest", "oracle_text": "", "keywords": [],
        }),
    ];
    let source = lines
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("\n");
    let ruleset = vizier_content_magic_compiler::default_ruleset().expect("ruleset");
    let grammar = vizier_content_magic_compiler::OracleGrammarCompiler::shared().expect("grammar");
    let compiled = grammar
        .compile_json_line(&lines[0].to_string(), &ruleset)
        .expect("fixture card");
    assert!(
        compiled
            .abilities
            .iter()
            .any(|ability| ability.mechanic_id == mechanic),
        "{text} lowers through nodes"
    );
    oracle_fixture_pack(&source)
}

/// A game with the first player's `hand` and `battlefield` cards and
/// `library` plain cards.
fn game(pack: &CardPack, hand: usize, battlefield: usize, library: usize) -> (MagicEngine, Driver) {
    game_with_creatures(pack, [hand, battlefield, library], 0)
}

/// Like `game`, with `creatures` plain creatures on the battlefield.
fn game_with_creatures(
    pack: &CardPack,
    [hand, battlefield, library]: [usize; 3],
    creatures: usize,
) -> (MagicEngine, Driver) {
    let card = |oracle: &str, zone| PuzzleCard {
        definition: pack.id_for_oracle(oracle).expect("definition"),
        owner: PLAYER,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let cards = std::iter::repeat_n(SPELL, hand)
        .map(|oracle| card(oracle, ZoneKind::Hand))
        .chain(
            std::iter::repeat_n(SPELL, battlefield)
                .map(|oracle| card(oracle, ZoneKind::Battlefield)),
        )
        .chain(std::iter::repeat_n(CARD, library).map(|oracle| card(oracle, ZoneKind::Library)))
        .chain(
            std::iter::repeat_n(CARD, creatures).map(|oracle| card(oracle, ZoneKind::Battlefield)),
        )
        .collect();
    let engine = MagicEngine::new_puzzle(
        MatchId([0xc1; 16]),
        [0xc1; 32],
        pack.clone(),
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .expect("puzzle");
    (engine, Driver::new())
}

fn count(engine: &MagicEngine, zone: ZoneKind) -> usize {
    engine.objects_in(engine.location(zone, Some(PLAYER))).len()
}

/// Pass priority until the player must choose an object.
fn pass_until_choice(engine: &mut MagicEngine, driver: &mut Driver) -> PendingObjectChoiceDecision {
    for _ in 0..6 {
        match driver.pass_holder(engine) {
            MagicOutcome::SuspendedObjectChoice(decision) => return decision,
            _ => {
                if let Some(decision) = engine.pending_object_choice_decision() {
                    // The pass that began the resolution owns the decision.
                    driver.next_command = engine.pending_command_id().expect("pending").0;
                    return decision;
                }
            }
        }
    }
    panic!("the ability must wait for a player's choice");
}

fn cast_until_choice(engine: &mut MagicEngine, driver: &mut Driver) -> PendingObjectChoiceDecision {
    let spell = object_in(engine, Some(PLAYER), ZoneKind::Hand, SPELL);
    driver.commit(engine, PLAYER, MagicCommand::CastSpell { object: spell });
    pass_until_choice(engine, driver)
}

fn choose(
    engine: &mut MagicEngine,
    driver: &mut Driver,
    decision: &PendingObjectChoiceDecision,
    object: ObjectId,
) {
    driver.commit(
        engine,
        PLAYER,
        decision.choose(object).expect("a candidate"),
    );
}

/// Rule 608.2c, 608.2d: the draw is performed first, so the cards just
/// drawn are among the cards the player may discard, and the discard waits
/// for the player's choice.
#[test]
fn a_spell_draws_and_then_waits_for_the_discard() {
    let pack = cards(
        "Sorcery",
        "Draw two cards, then discard a card.",
        "oracle.spell",
    );
    let (mut engine, mut driver) = game(&pack, 1, 0, 5);
    let decision = cast_until_choice(&mut engine, &mut driver);
    assert_eq!(count(&engine, ZoneKind::Hand), 2, "both cards were drawn");
    assert_eq!(count(&engine, ZoneKind::Library), 3);
    assert_eq!(decision.candidates.len(), 2);
    let graveyard = count(&engine, ZoneKind::Graveyard);
    let chosen = decision.candidates[1];
    choose(&mut engine, &mut driver, &decision, chosen);
    assert_eq!(count(&engine, ZoneKind::Hand), 1);
    // The discarded card, and the spell once it has finished resolving.
    assert_eq!(count(&engine, ZoneKind::Graveyard), graveyard + 2);
    assert_eq!(count(&engine, ZoneKind::Library), 3);
}

/// An activated ability resumes the discard after the draw as well.
#[test]
fn an_activated_ability_draws_and_then_discards() {
    let pack = cards(
        "Artifact",
        "{T}: Draw a card, then discard a card.",
        "oracle.activated",
    );
    let (mut engine, mut driver) = game(&pack, 0, 1, 3);
    let source = object_in(&engine, None, ZoneKind::Battlefield, SPELL);
    driver.commit(
        &mut engine,
        PLAYER,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
    );
    let decision = pass_until_choice(&mut engine, &mut driver);
    assert_eq!(count(&engine, ZoneKind::Hand), 1);
    choose(&mut engine, &mut driver, &decision, decision.candidates[0]);
    assert_eq!(count(&engine, ZoneKind::Hand), 0);
    assert_eq!(count(&engine, ZoneKind::Graveyard), 1);
    assert_eq!(count(&engine, ZoneKind::Library), 2);
}

/// A triggered ability waits for the discard too.
#[test]
fn a_triggered_ability_draws_and_then_discards() {
    let pack = cards(
        "Creature — Elf",
        "When this creature enters, draw a card, then discard a card.",
        "oracle.triggered",
    );
    let (mut engine, mut driver) = game(&pack, 1, 0, 3);
    let decision = cast_until_choice(&mut engine, &mut driver);
    assert_eq!(count(&engine, ZoneKind::Hand), 1);
    choose(&mut engine, &mut driver, &decision, decision.candidates[0]);
    assert_eq!(count(&engine, ZoneKind::Hand), 0);
    assert_eq!(count(&engine, ZoneKind::Graveyard), 1);
}

/// Pass priority until the player must order or choose a group of cards.
fn pass_until_group(engine: &mut MagicEngine, driver: &mut Driver) -> PendingObjectGroupDecision {
    for _ in 0..6 {
        match driver.pass_holder(engine) {
            MagicOutcome::SuspendedObjectGroup(decision) => return decision,
            _ => {
                if let Some(decision) = engine.pending_object_group_decision() {
                    driver.next_command = engine.pending_command_id().expect("pending").0;
                    return decision;
                }
            }
        }
    }
    panic!("the ability must wait for a group decision");
}

fn cast_until_group(engine: &mut MagicEngine, driver: &mut Driver) -> PendingObjectGroupDecision {
    let spell = object_in(engine, Some(PLAYER), ZoneKind::Hand, SPELL);
    driver.commit(engine, PLAYER, MagicCommand::CastSpell { object: spell });
    pass_until_group(engine, driver)
}

/// Rule 608.2c: a scry after a draw looks at the library the draw left, and
/// the card drawn is no longer among the cards looked at.
#[test]
fn a_scry_after_a_draw_looks_below_the_drawn_card() {
    let pack = cards("Sorcery", "Draw a card. Scry 2.", "oracle.spell");
    let (mut engine, mut driver) = game(&pack, 1, 0, 5);
    let library = engine
        .objects_in(engine.location(ZoneKind::Library, Some(PLAYER)))
        .to_vec();
    let decision = cast_until_group(&mut engine, &mut driver);
    assert_eq!(count(&engine, ZoneKind::Hand), 1, "the draw came first");
    assert_eq!(decision.candidates.len(), 2);
    let looked_at = [library[library.len() - 2], library[library.len() - 3]];
    assert!(
        looked_at
            .iter()
            .all(|card| decision.candidates.contains(card))
    );
    // Bottom one card; the other stays on top.
    let bottomed = decision.candidates[0];
    driver.commit(
        &mut engine,
        PLAYER,
        decision.choose(vec![bottomed]).expect("an answer"),
    );
    let after = engine
        .objects_in(engine.location(ZoneKind::Library, Some(PLAYER)))
        .to_vec();
    assert_eq!(after.len(), 4);
    assert_eq!(after[0], bottomed);
}

/// A draw after a scry draws the card the scry left on top.
#[test]
fn a_draw_after_a_scry_waits_for_the_scry() {
    let pack = cards("Sorcery", "Scry 2, then draw a card.", "oracle.spell");
    let (mut engine, mut driver) = game(&pack, 1, 0, 5);
    let library = engine
        .objects_in(engine.location(ZoneKind::Library, Some(PLAYER)))
        .to_vec();
    let decision = cast_until_group(&mut engine, &mut driver);
    assert_eq!(count(&engine, ZoneKind::Hand), 0, "the draw waits");
    let bottomed = library[library.len() - 1];
    assert!(decision.candidates.contains(&bottomed));
    driver.commit(
        &mut engine,
        PLAYER,
        decision.choose(vec![bottomed]).expect("an answer"),
    );
    assert_eq!(count(&engine, ZoneKind::Hand), 1);
    let drawn = engine
        .objects_in(engine.location(ZoneKind::Hand, Some(PLAYER)))
        .to_vec();
    assert_ne!(drawn[0], bottomed);
    assert_eq!(count(&engine, ZoneKind::Library), 4);
}

/// A surveil after a destruction: the creature is destroyed first and the
/// surveil then moves the chosen card to the graveyard.
#[test]
fn a_surveil_after_a_destruction_follows_it() {
    let pack = cards(
        "Instant",
        "Destroy target creature. Surveil 1.",
        "oracle.spell",
    );
    let (mut engine, mut driver) = game_with_creatures(&pack, [1, 0, 3], 1);
    let creature = object_in(&engine, None, ZoneKind::Battlefield, CARD);
    let spell = object_in(&engine, Some(PLAYER), ZoneKind::Hand, SPELL);
    driver.cast_target(&mut engine, PLAYER, spell, Target::Object(creature));
    let decision = pass_until_group(&mut engine, &mut driver);
    assert_eq!(count(&engine, ZoneKind::Graveyard), 1, "the creature died");
    assert_eq!(decision.candidates.len(), 1);
    let top = decision.candidates[0];
    driver.commit(
        &mut engine,
        PLAYER,
        decision.choose(vec![top]).expect("an answer"),
    );
    assert_eq!(count(&engine, ZoneKind::Library), 2);
    // The creature, the surveilled card and the spell.
    assert_eq!(count(&engine, ZoneKind::Graveyard), 3);
}

/// A game with the card under test on the battlefield, a free creature in
/// hand to cast, and `lands` untapped Forests.
fn payment_game(pack: &CardPack, lands: usize) -> (MagicEngine, Driver) {
    let card = |oracle: &str, zone| PuzzleCard {
        definition: pack.id_for_oracle(oracle).expect("definition"),
        owner: PLAYER,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut cards = vec![
        card(SPELL, ZoneKind::Battlefield),
        card(CARD, ZoneKind::Hand),
        card(CARD, ZoneKind::Library),
        card(CARD, ZoneKind::Library),
    ];
    cards.extend((0..lands).map(|_| card(FOREST, ZoneKind::Battlefield)));
    let engine = MagicEngine::new_puzzle(
        MatchId([0xc2; 16]),
        [0xc2; 32],
        pack.clone(),
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .expect("puzzle");
    (engine, Driver::new())
}

/// Cast the creature and pass priority until the trigger asks its
/// controller for the optional payment (rule 118.12).
fn cast_until_payment(
    engine: &mut MagicEngine,
    driver: &mut Driver,
) -> crate::PendingManaPaymentDecision {
    let creature = object_in(engine, Some(PLAYER), ZoneKind::Hand, CARD);
    driver.commit(engine, PLAYER, MagicCommand::CastSpell { object: creature });
    for _ in 0..6 {
        match driver.pass_holder(engine) {
            MagicOutcome::SuspendedPayment(payment) => return payment,
            _ => {
                if let Some(payment) = engine.pending_payment() {
                    driver.next_command = engine.pending_command_id().expect("pending").0;
                    return payment;
                }
            }
        }
    }
    panic!("the trigger must ask for its payment");
}

fn answer_payment(
    engine: &mut MagicEngine,
    driver: &mut Driver,
    payment: &crate::PendingManaPaymentDecision,
    choice: crate::ManaPaymentChoice,
) {
    let outcome = driver.submit(
        engine,
        PLAYER,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice,
        },
        String::new(),
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    driver.next_command += 1;
}

fn life(engine: &MagicEngine) -> i64 {
    engine.player(PLAYER).expect("player").life.get()
}

fn tapped_permanents(engine: &MagicEngine) -> usize {
    engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .filter(|object| {
            matches!(
                &engine.state.objects().get(**object).expect("object").role,
                crate::state::ObjectRole::Permanent(permanent) if permanent.tapped
            ) && engine.owner(**object) == Some(PLAYER)
        })
        .count()
}

const PAID_LIFE: &str = "Whenever you cast a spell, you may pay {1}. If you do, you gain 1 life.";

/// Rule 118.12: the effect happens only when the payment was made.
#[test]
fn a_paid_optional_payment_gains_the_life() {
    let pack = cards("Enchantment", PAID_LIFE, "oracle.triggered");
    let (mut engine, mut driver) = payment_game(&pack, 1);
    let payment = cast_until_payment(&mut engine, &mut driver);
    assert_eq!(life(&engine), 20, "nothing happens before the answer");
    answer_payment(
        &mut engine,
        &mut driver,
        &payment,
        crate::ManaPaymentChoice::auto_pay(),
    );
    assert_eq!(life(&engine), 21);
    assert_eq!(tapped_permanents(&engine), 1, "the mana was spent");
}

#[test]
fn a_declined_optional_payment_does_nothing() {
    let pack = cards("Enchantment", PAID_LIFE, "oracle.triggered");
    let (mut engine, mut driver) = payment_game(&pack, 1);
    let payment = cast_until_payment(&mut engine, &mut driver);
    answer_payment(
        &mut engine,
        &mut driver,
        &payment,
        crate::ManaPaymentChoice::Cancel,
    );
    assert_eq!(life(&engine), 20);
    assert_eq!(tapped_permanents(&engine), 0);
}

/// Rule 118.12a. Declining an "unless" payment runs the trigger.
#[test]
fn only_a_declined_payment_sacrifices_the_source() {
    let pack = cards(
        "Enchantment",
        "Whenever you cast a spell, sacrifice this enchantment unless you pay {G}.",
        "oracle.triggered",
    );
    for pay in [false, true] {
        let (mut engine, mut driver) = payment_game(&pack, 1);
        let source = object_in(&engine, None, ZoneKind::Battlefield, SPELL);
        let payment = cast_until_payment(&mut engine, &mut driver);
        assert_eq!(payment.player, PLAYER);
        assert_eq!(payment.sources.len(), 1);
        assert_recipient_roots(&engine);
        driver.checkpoint(&engine);
        answer_payment(
            &mut engine,
            &mut driver,
            &payment,
            if pay {
                crate::ManaPaymentChoice::auto_pay()
            } else {
                crate::ManaPaymentChoice::Cancel
            },
        );
        assert_eq!(engine.state.objects().get(source).is_some(), pay);
        assert_eq!(tapped_permanents(&engine), usize::from(pay));
        if !pay {
            object_in(&engine, Some(PLAYER), ZoneKind::Graveyard, SPELL);
        }
        assert_recipient_roots(&engine);
    }
}

/// A draw that follows the payment draws only when it was made.
#[test]
fn a_paid_optional_payment_draws_a_card() {
    let pack = cards(
        "Enchantment",
        "Whenever you cast a spell, you may pay {1}. If you do, draw a card.",
        "oracle.triggered",
    );
    let (mut engine, mut driver) = payment_game(&pack, 1);
    let payment = cast_until_payment(&mut engine, &mut driver);
    answer_payment(
        &mut engine,
        &mut driver,
        &payment,
        crate::ManaPaymentChoice::auto_pay(),
    );
    assert_eq!(count(&engine, ZoneKind::Hand), 1);
}

/// A game with the card under test in hand and `library` cards, in order
/// from the bottom.
fn library_game(pack: &CardPack, library: &[&str]) -> (MagicEngine, Driver) {
    let card = |oracle: &str, zone| PuzzleCard {
        definition: pack.id_for_oracle(oracle).expect("definition"),
        owner: PLAYER,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut cards = vec![card(SPELL, ZoneKind::Hand)];
    cards.extend(library.iter().map(|oracle| card(oracle, ZoneKind::Library)));
    let engine = MagicEngine::new_puzzle(
        MatchId([0xc3; 16]),
        [0xc3; 32],
        pack.clone(),
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .expect("puzzle");
    (engine, Driver::new())
}

/// What a search asks of its player: one object, or a group that may be
/// empty.
enum Search {
    Object(PendingObjectChoiceDecision),
    Group(PendingObjectGroupDecision),
}

impl Search {
    fn candidates(&self) -> &[ObjectId] {
        match self {
            Self::Object(decision) => &decision.candidates,
            Self::Group(decision) => &decision.candidates,
        }
    }

    fn choose(&self, object: ObjectId) -> MagicCommand {
        match self {
            Self::Object(decision) => decision.choose(object),
            Self::Group(decision) => decision.choose(vec![object]),
        }
        .expect("a candidate")
    }

    fn decline(&self) -> MagicCommand {
        match self {
            Self::Object(decision) => decision.cancel(),
            Self::Group(decision) => decision.choose(Vec::new()).expect("an empty answer"),
        }
    }
}

fn cast_until_search(engine: &mut MagicEngine, driver: &mut Driver) -> Search {
    let spell = object_in(engine, Some(PLAYER), ZoneKind::Hand, SPELL);
    driver.commit(engine, PLAYER, MagicCommand::CastSpell { object: spell });
    for _ in 0..6 {
        match driver.pass_holder(engine) {
            MagicOutcome::SuspendedObjectChoice(decision) => return Search::Object(decision),
            MagicOutcome::SuspendedObjectGroup(decision) => return Search::Group(decision),
            _ => {
                let pending = engine
                    .pending_object_choice_decision()
                    .map(Search::Object)
                    .or_else(|| engine.pending_object_group_decision().map(Search::Group));
                if let Some(pending) = pending {
                    driver.next_command = engine.pending_command_id().expect("pending").0;
                    return pending;
                }
            }
        }
    }
    panic!("the trigger must ask what to find");
}

const SEARCH: &str = "When this creature enters, you may search your library for a basic land card, reveal it, put it into your hand, then shuffle.";

fn shuffles(engine: &MagicEngine) -> usize {
    engine
        .batches()
        .iter()
        .flat_map(|batch| &batch.events)
        .filter(|event| matches!(event.kind, crate::state::MagicEventKind::RegionShuffled(_)))
        .count()
}

/// Rule 701.23b: the player may find a card, and only a basic land card.
/// The player first says whether to search (the "may"), then chooses.
#[test]
fn an_optional_search_finds_a_basic_land() {
    let pack = cards("Creature — Elf", SEARCH, "oracle.triggered");
    let (mut engine, mut driver) = library_game(&pack, &[CARD, FOREST, CARD]);
    let prompt = cast_until_search(&mut engine, &mut driver);
    assert_eq!(prompt.candidates().len(), 1, "the prompt names the source");
    assert_eq!(count(&engine, ZoneKind::Library), 3);
    let outcome = driver.submit(
        &mut engine,
        PLAYER,
        prompt.choose(prompt.candidates()[0]),
        String::new(),
    );
    assert!(
        matches!(outcome, MagicOutcome::SuspendedObjectChoice(_)),
        "{outcome:?}"
    );
    let decision = engine
        .pending_object_choice_decision()
        .expect("the search choice");
    assert_eq!(decision.candidates.len(), 1, "only the basic land");
    let chosen = decision.candidates[0];
    driver.commit(
        &mut engine,
        PLAYER,
        decision.choose(chosen).expect("a card"),
    );
    assert_eq!(count(&engine, ZoneKind::Hand), 1);
    let land = object_in(&engine, Some(PLAYER), ZoneKind::Hand, FOREST);
    assert_ne!(land, chosen, "rule 400.7: a new object");
    assert_eq!(count(&engine, ZoneKind::Library), 2);
    assert_eq!(shuffles(&engine), 1);
}

/// A player who searches may still find nothing, and shuffles.
#[test]
fn an_optional_search_may_find_nothing() {
    let pack = cards("Creature — Elf", SEARCH, "oracle.triggered");
    let (mut engine, mut driver) = library_game(&pack, &[CARD, FOREST, CARD]);
    let prompt = cast_until_search(&mut engine, &mut driver);
    let outcome = driver.submit(
        &mut engine,
        PLAYER,
        prompt.choose(prompt.candidates()[0]),
        String::new(),
    );
    assert!(matches!(outcome, MagicOutcome::SuspendedObjectChoice(_)));
    let decision = engine.pending_object_choice_decision().expect("search");
    driver.commit(&mut engine, PLAYER, decision.cancel());
    assert_eq!(count(&engine, ZoneKind::Hand), 0);
    assert_eq!(count(&engine, ZoneKind::Library), 3);
    assert_eq!(shuffles(&engine), 1);
}

/// A player who declines the "may" does not search and does not shuffle.
#[test]
fn a_declined_optional_search_does_not_shuffle() {
    let pack = cards("Creature — Elf", SEARCH, "oracle.triggered");
    let (mut engine, mut driver) = library_game(&pack, &[CARD, FOREST, CARD]);
    let prompt = cast_until_search(&mut engine, &mut driver);
    driver.commit(&mut engine, PLAYER, prompt.decline());
    assert_eq!(count(&engine, ZoneKind::Hand), 0);
    assert_eq!(count(&engine, ZoneKind::Library), 3);
    assert_eq!(shuffles(&engine), 0);
}

#[test]
fn optional_life_payment_gates_its_following_draw() {
    let pack = cards(
        "Enchantment",
        "Whenever you cast a spell, you may pay 2 life. If you do, draw a card.",
        "oracle.triggered",
    );
    for pay in [false, true] {
        let (mut engine, mut driver) = payment_game(&pack, 0);
        let creature = object_in(&engine, Some(PLAYER), ZoneKind::Hand, CARD);
        driver.commit(
            &mut engine,
            PLAYER,
            MagicCommand::CastSpell { object: creature },
        );
        let choice = pass_until_choice(&mut engine, &mut driver);
        assert_eq!(choice.player, PLAYER);
        assert_eq!(choice.candidates.len(), 1);
        assert_eq!(life(&engine), 20);
        assert_recipient_roots(&engine);
        driver.checkpoint(&engine);
        let command = if pay {
            choice.choose(choice.candidates[0]).unwrap()
        } else {
            choice.cancel()
        };
        driver.commit(&mut engine, PLAYER, command);
        assert_eq!(life(&engine), if pay { 18 } else { 20 });
        assert_eq!(count(&engine, ZoneKind::Hand), usize::from(pay));
        assert_recipient_roots(&engine);
    }
    let pack = cards(
        "Enchantment",
        "Whenever you cast a spell, you may pay 21 life. If you do, draw a card.",
        "oracle.triggered",
    );
    let (mut engine, mut driver) = payment_game(&pack, 0);
    let creature = object_in(&engine, Some(PLAYER), ZoneKind::Hand, CARD);
    driver.commit(
        &mut engine,
        PLAYER,
        MagicCommand::CastSpell { object: creature },
    );
    driver.pass_window(&mut engine);
    assert!(engine.pending_object_choice_decision().is_none());
    assert_eq!(life(&engine), 20);
    assert_eq!(count(&engine, ZoneKind::Hand), 0);
    assert_recipient_roots(&engine);
}

#[test]
fn optional_energy_payment_gates_its_following_draw_and_survives_restore() {
    let pack = cards(
        "Enchantment",
        "Whenever you cast a spell, you may pay {E}{E}. If you do, draw a card.",
        "oracle.triggered",
    );
    for (amount, pay) in [(3, false), (3, true), (1, false)] {
        let (mut engine, mut driver) = payment_game(&pack, 0);
        let mut events = Vec::new();
        super::source_counter::change_target(
            &engine,
            &crate::state::TargetRef::Player(PLAYER),
            vizier_content_magic::CounterKind::Energy.runtime_tag(),
            amount,
            &mut events,
        )
        .unwrap();
        assert!(matches!(
            engine.commit(
                driver.meta(&engine, PLAYER),
                crate::state::RulesSource::Rule(crate::state::RuleTag(999)),
                events
            ),
            crate::MagicOutcome::Committed(_)
        ));
        driver.next_command += 1;
        let creature = object_in(&engine, Some(PLAYER), ZoneKind::Hand, CARD);
        driver.commit(
            &mut engine,
            PLAYER,
            MagicCommand::CastSpell { object: creature },
        );
        if amount >= 2 {
            let choice = pass_until_choice(&mut engine, &mut driver);
            assert_eq!(choice.player, PLAYER);
            assert_eq!(choice.candidates.len(), 1);
            assert_recipient_roots(&engine);
            driver.checkpoint(&engine);
            let command = if pay {
                choice.choose(choice.candidates[0]).unwrap()
            } else {
                choice.cancel()
            };
            driver.commit(&mut engine, PLAYER, command);
        } else {
            driver.pass_window(&mut engine);
            assert!(engine.pending_object_choice_decision().is_none());
        }
        let remaining = engine
            .player(PLAYER)
            .unwrap()
            .counters
            .get(&super::counter_kind::ENERGY_COUNTER)
            .map_or(0, |value| value.get());
        assert_eq!(remaining, amount - if pay { 2 } else { 0 });
        assert_eq!(count(&engine, ZoneKind::Hand), usize::from(pay));
        driver.checkpoint(&engine);
        assert_recipient_roots(&engine);
    }
}

/// A single resolution may need the top of the same library twice (608.2c).
/// The second instruction must see the card below the first, even when
/// the stack object is a triggered ability.
#[test]
fn entry_draw_and_mill_consume_the_library_in_printed_order() {
    for (text, milled, drawn) in [
        (
            "When this creature enters, mill a card, then draw a card.",
            CARD,
            FOREST,
        ),
        (
            "When this creature enters, draw a card, then mill a card.",
            FOREST,
            CARD,
        ),
    ] {
        let pack = cards("Creature — Elf", text, "oracle.triggered");
        let placement = |oracle: &str, zone| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner: PLAYER,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        };
        let mut engine = MagicEngine::new_puzzle(
            MatchId([0xc1; 16]),
            [0xc1; 32],
            pack.clone(),
            &PuzzleSetup {
                life: [20, 20],
                cards: vec![
                    placement(SPELL, ZoneKind::Hand),
                    placement(FOREST, ZoneKind::Library),
                    placement(CARD, ZoneKind::Library),
                ],
            },
        )
        .unwrap();
        let mut driver = Driver::new();
        let object = object_in(&engine, Some(PLAYER), ZoneKind::Hand, SPELL);
        driver.commit(&mut engine, PLAYER, MagicCommand::CastSpell { object });
        for _ in 0..4 {
            let outcome = driver.pass_holder(&mut engine);
            assert!(
                matches!(outcome, MagicOutcome::Committed(_)),
                "{text}: {outcome:?}"
            );
            assert_recipient_roots(&engine);
        }
        assert_eq!(count(&engine, ZoneKind::Library), 0);
        assert_eq!(count(&engine, ZoneKind::Graveyard), 1);
        assert_eq!(count(&engine, ZoneKind::Hand), 1);
        object_in(&engine, Some(PLAYER), ZoneKind::Graveyard, milled);
        object_in(&engine, Some(PLAYER), ZoneKind::Hand, drawn);
    }
}
