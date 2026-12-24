//! A node-lowered library search waits for the searcher (rule 701.23a),
//! may find nothing even when cards match (rule 701.23b), moves the card it
//! finds as a new object (rule 400.7) and shuffles the library afterwards
//! (rule 701.24a). A node-lowered choice among a player's permanents moves
//! only the permanent the player chose (rule 608.2d).

use super::test_support::{Driver, object_in, oracle_fixture_pack};
use crate::state::{MagicEventKind, ObjectRole, ZoneKind};
use crate::{
    CardPack, MagicCommand, MagicEngine, MagicOutcome, PendingObjectChoiceDecision,
    PendingObjectGroupDecision, PuzzleCard, PuzzleSetup,
};
use vizier_core::{MatchId, ObjectId, PlayerId};

const PLAYER: PlayerId = PlayerId(1);
const SPELL: &str = "00000000-0000-4000-8000-00000000b001";
const BASIC: &str = "00000000-0000-4000-8000-00000000b002";
const NONBASIC: &str = "00000000-0000-4000-8000-00000000b003";
const CREATURE: &str = "00000000-0000-4000-8000-00000000b004";
const ELF: &str = "00000000-0000-4000-8000-00000000b005";

fn cards(spell_type: &str, spell_text: &str) -> CardPack {
    let creature = |id: &str, name: &str, text: &str| {
        serde_json::json!({
            "oracle_id": id, "name": name, "layout": "normal", "mana_cost": "{0}",
            "type_line": "Creature — Elf", "oracle_text": text, "power": "1",
            "toughness": "1", "keywords": [],
        })
    };
    let lines = [
        serde_json::json!({
            "oracle_id": SPELL, "name": "Generic Library Spell", "layout": "normal",
            "mana_cost": "{0}", "type_line": spell_type, "oracle_text": spell_text,
            "keywords": [],
        }),
        serde_json::json!({
            "oracle_id": BASIC, "name": "Generic Basic Forest", "layout": "normal",
            "type_line": "Basic Land — Forest", "oracle_text": "", "keywords": [],
        }),
        serde_json::json!({
            "oracle_id": NONBASIC, "name": "Generic Dual Land", "layout": "normal",
            "type_line": "Land — Forest", "oracle_text": "{T}: Add {G}.", "keywords": [],
        }),
        creature(CREATURE, "Generic Library Elf", ""),
        creature(
            ELF,
            "Generic Returning Elf",
            "When this creature enters, return a creature you control to its owner's hand.",
        ),
    ];
    let source = lines
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("\n");
    // The abilities under test compile through node lowering.
    let ruleset = vizier_content_magic_compiler::default_ruleset().expect("ruleset");
    let grammar = vizier_content_magic_compiler::OracleGrammarCompiler::shared().expect("grammar");
    for (line, mechanic) in [(&lines[0], "oracle.spell"), (&lines[4], "oracle.triggered")] {
        let compiled = grammar
            .compile_json_line(&line.to_string(), &ruleset)
            .expect("fixture card");
        assert!(
            compiled
                .abilities
                .iter()
                .all(|ability| ability.mechanic_id == mechanic),
            "{line}"
        );
    }
    oracle_fixture_pack(&source)
}

/// A game with the first player's `hand` and `battlefield` cards, and a
/// library of two basic lands, a land that is not basic and a creature.
fn game(
    pack: &CardPack,
    hand: &[&str],
    battlefield: &[&str],
    library: &[&str],
) -> (MagicEngine, Driver) {
    let card = |oracle: &str, zone| PuzzleCard {
        definition: pack.id_for_oracle(oracle).expect("definition"),
        owner: PLAYER,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let cards = hand
        .iter()
        .map(|oracle| card(oracle, ZoneKind::Hand))
        .chain(
            battlefield
                .iter()
                .map(|oracle| card(oracle, ZoneKind::Battlefield)),
        )
        .chain(library.iter().map(|oracle| card(oracle, ZoneKind::Library)))
        .collect();
    let engine = MagicEngine::new_puzzle(
        MatchId([0xb1; 16]),
        [0xb1; 32],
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
    match zone {
        ZoneKind::Battlefield => engine
            .objects_in(engine.location(zone, None))
            .iter()
            .filter(|object| engine.owner(**object) == Some(PLAYER))
            .count(),
        _ => engine.objects_in(engine.location(zone, Some(PLAYER))).len(),
    }
}

/// What the engine asks of the player who searches or chooses: one object
/// of a list, or a group of objects, which may be empty.
enum Pending {
    Object(PendingObjectChoiceDecision),
    Group(PendingObjectGroupDecision),
}

impl Pending {
    fn from(outcome: MagicOutcome) -> Option<Self> {
        match outcome {
            MagicOutcome::SuspendedObjectChoice(decision) => Some(Self::Object(decision)),
            MagicOutcome::SuspendedObjectGroup(decision) => Some(Self::Group(decision)),
            _ => None,
        }
    }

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

/// Pass priority until the player must choose.
fn pass_until_choice(engine: &mut MagicEngine, driver: &mut Driver) -> Pending {
    for _ in 0..6 {
        let outcome = driver.pass_holder(engine);
        if let Some(pending) = Pending::from(outcome) {
            return pending;
        }
    }
    panic!("the ability must wait for a player's choice");
}

/// Cast the spell and let it resolve until the searcher must choose.
fn cast_until_choice(engine: &mut MagicEngine, driver: &mut Driver) -> Pending {
    let spell = object_in(engine, Some(PLAYER), ZoneKind::Hand, SPELL);
    driver.commit(engine, PLAYER, MagicCommand::CastSpell { object: spell });
    pass_until_choice(engine, driver)
}

fn shuffles(engine: &MagicEngine) -> usize {
    engine
        .batches()
        .iter()
        .flat_map(|batch| &batch.events)
        .filter(|event| matches!(event.kind, MagicEventKind::RegionShuffled(_)))
        .count()
}

fn is_tapped(engine: &MagicEngine, object: ObjectId) -> bool {
    matches!(
        &engine.state.objects().get(object).expect("object").role,
        ObjectRole::Permanent(permanent) if permanent.tapped
    )
}

/// The searcher may choose only a basic land card, and the chosen card
/// enters the battlefield tapped as a new object before the library is
/// shuffled.
#[test]
fn a_basic_land_search_puts_the_chosen_land_onto_the_battlefield_tapped() {
    let pack = cards(
        "Sorcery",
        "Search your library for a basic land card, put it onto the battlefield tapped, then shuffle.",
    );
    let (mut engine, mut driver) = game(&pack, &[SPELL], &[], &[BASIC, BASIC, NONBASIC, CREATURE]);
    let library = count(&engine, ZoneKind::Library);
    let decision = cast_until_choice(&mut engine, &mut driver);
    assert_eq!(decision.candidates().len(), 2);
    assert!(decision.candidates().iter().all(|candidate| {
        engine.pack.id_for_oracle(BASIC)
            == engine
                .state
                .objects()
                .get(*candidate)
                .and_then(|row| row.representation.card_like())
                .and_then(crate::state::CardLikeRepresentation::card_definition)
    }));
    let chosen = decision.candidates()[0];
    assert_eq!(shuffles(&engine), 0);
    driver.commit(&mut engine, PLAYER, decision.choose(chosen));
    assert_eq!(count(&engine, ZoneKind::Library), library - 1);
    assert_eq!(count(&engine, ZoneKind::Battlefield), 1);
    let land = object_in(&engine, None, ZoneKind::Battlefield, BASIC);
    // Rule 400.7: the land that entered is not the object in the library.
    assert_ne!(land, chosen);
    assert!(is_tapped(&engine, land));
    assert_eq!(shuffles(&engine), 1);
}

/// The searcher may decline to find a card even when cards match (rule
/// 701.23b), and the library is shuffled all the same.
#[test]
fn a_search_may_find_nothing() {
    let pack = cards(
        "Sorcery",
        "Search your library for a basic land card, put it onto the battlefield tapped, then shuffle.",
    );
    let (mut engine, mut driver) = game(&pack, &[SPELL], &[], &[BASIC, CREATURE]);
    let library = count(&engine, ZoneKind::Library);
    let decision = cast_until_choice(&mut engine, &mut driver);
    assert_eq!(decision.candidates().len(), 1);
    driver.commit(&mut engine, PLAYER, decision.decline());
    assert_eq!(count(&engine, ZoneKind::Library), library);
    assert_eq!(count(&engine, ZoneKind::Battlefield), 0);
    assert_eq!(shuffles(&engine), 1);
}

/// A library with no matching card gives the searcher nothing to choose,
/// and the search still shuffles.
#[test]
fn a_search_with_no_matching_card_still_shuffles() {
    let pack = cards(
        "Sorcery",
        "Search your library for a basic land card, put it onto the battlefield tapped, then shuffle.",
    );
    let (mut engine, mut driver) = game(&pack, &[SPELL], &[], &[NONBASIC, CREATURE]);
    let spell = object_in(&engine, Some(PLAYER), ZoneKind::Hand, SPELL);
    driver.commit(
        &mut engine,
        PLAYER,
        MagicCommand::CastSpell { object: spell },
    );
    driver.resolve(&mut engine);
    assert_eq!(count(&engine, ZoneKind::Battlefield), 0);
    assert_eq!(shuffles(&engine), 1);
}

/// A search for a creature card reveals the card it finds and puts it into
/// the searcher's hand.
#[test]
fn a_search_to_the_hand_offers_only_matching_cards() {
    let pack = cards(
        "Sorcery",
        "Search your library for a creature card, reveal it, put it into your hand, then shuffle.",
    );
    let (mut engine, mut driver) = game(&pack, &[SPELL], &[], &[BASIC, CREATURE, NONBASIC]);
    let hand = count(&engine, ZoneKind::Hand);
    let decision = cast_until_choice(&mut engine, &mut driver);
    assert_eq!(decision.candidates().len(), 1);
    let chosen = decision.candidates()[0];
    driver.commit(&mut engine, PLAYER, decision.choose(chosen));
    // The spell left the hand and the creature entered it.
    assert_eq!(count(&engine, ZoneKind::Hand), hand);
    let found = object_in(&engine, Some(PLAYER), ZoneKind::Hand, CREATURE);
    assert_ne!(found, chosen);
    assert_eq!(shuffles(&engine), 1);
}

/// A search for any card offers the whole library.
#[test]
fn an_unqualified_search_offers_every_card() {
    let pack = cards(
        "Sorcery",
        "Search your library for a card, put that card into your hand, then shuffle.",
    );
    let (mut engine, mut driver) = game(&pack, &[SPELL], &[], &[BASIC, CREATURE, NONBASIC]);
    let decision = cast_until_choice(&mut engine, &mut driver);
    assert_eq!(decision.candidates().len(), 3);
    driver.commit(
        &mut engine,
        PLAYER,
        decision.choose(decision.candidates()[1]),
    );
    assert_eq!(count(&engine, ZoneKind::Library), 2);
    assert_eq!(shuffles(&engine), 1);
}

/// "Return a creature you control" waits for the controller's choice and
/// moves only the creature the controller chose.
#[test]
fn a_controlled_creature_is_chosen_and_moved() {
    let pack = cards("Sorcery", "Draw a card.");
    let (mut engine, mut driver) = game(&pack, &[ELF], &[CREATURE], &[BASIC]);
    let elf = object_in(&engine, Some(PLAYER), ZoneKind::Hand, ELF);
    driver.commit(&mut engine, PLAYER, MagicCommand::CastSpell { object: elf });
    let decision = pass_until_choice(&mut engine, &mut driver);
    // The elf and the other creature are both creatures the controller controls.
    assert_eq!(decision.candidates().len(), 2);
    let other = object_in(&engine, None, ZoneKind::Battlefield, CREATURE);
    assert!(decision.candidates().contains(&other));
    driver.commit(&mut engine, PLAYER, decision.choose(other));
    let returned = object_in(&engine, Some(PLAYER), ZoneKind::Hand, CREATURE);
    assert_ne!(returned, other);
    // Rule 400.7: the chosen creature is the only one that moved.
    assert_eq!(count(&engine, ZoneKind::Battlefield), 1);
    let _ = object_in(&engine, None, ZoneKind::Battlefield, ELF);
}
