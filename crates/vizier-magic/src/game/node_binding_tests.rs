//! Node-lowered abilities that read a binding: the source as "other", a
//! graveyard card as a target, an attachment, a fight and a designation.

use super::monarch;
use super::test_support::{Driver, assert_recipient_roots, node_fixture_pack};
use crate::state::ZoneKind;
use crate::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target, TargetSelection,
};
use vizier_core::{MatchId, ObjectId, PlayerId};

const PLAYER: PlayerId = PlayerId(1);
const OPPONENT: PlayerId = PlayerId(2);
const SOURCE: &str = "Generic Binding Source";
const MATE: &str = "Generic Binding Mate";
const FOE: &str = "Generic Binding Foe";
const FILLER: &str = "Generic Binding Filler";

/// A card beside the source: its name, type line, owner and zone.
struct Extra {
    text: &'static str,
    name: &'static str,
    type_line: &'static str,
    owner: PlayerId,
    zone: ZoneKind,
}

fn extra(name: &'static str, type_line: &'static str, owner: PlayerId, zone: ZoneKind) -> Extra {
    Extra {
        text: "",
        name,
        type_line,
        owner,
        zone,
    }
}

/// A puzzle with the source in `zone`, the first player's creature `MATE`
/// and the second player's creature `FOE` on the battlefield, and cards to
/// draw. Every card costs {0}; creatures are 2/2.
fn game(seed: u8, type_line: &str, text: &str, zone: ZoneKind, others: &[Extra]) -> MagicEngine {
    let card = |suffix: &str, name: &str, type_line: &str, text: &str| {
        let mut card = serde_json::json!({
            "oracle_id": format!("00000000-0000-4000-8000-0000000{suffix}"), "name": name,
            "layout": "normal", "mana_cost": "{0}", "type_line": type_line,
            "oracle_text": text,
        });
        if type_line.starts_with("Creature") || type_line.contains("Artifact Creature") {
            card["power"] = "2".into();
            card["toughness"] = "2".into();
        }
        card.to_string()
    };
    let mut lines = vec![
        card("0b101", SOURCE, type_line, text),
        card("0b102", FILLER, "Creature — Bird", ""),
    ];
    for (index, other) in others.iter().enumerate() {
        lines.push(card(
            &format!("0b2{index:02x}"),
            other.name,
            other.type_line,
            other.text,
        ));
    }
    let pack = node_fixture_pack(&lines.join("\n"));
    let id = |name| pack.id_for_name(name).expect("definition");
    let place = |definition, owner, zone| PuzzleCard {
        definition,
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut cards = vec![place(id(SOURCE), PLAYER, zone)];
    cards.extend(
        others
            .iter()
            .map(|other| place(id(other.name), other.owner, other.zone)),
    );
    for owner in [PLAYER, OPPONENT] {
        for _ in 0..3 {
            cards.push(place(id(FILLER), owner, ZoneKind::Library));
        }
    }
    MagicEngine::new_puzzle(
        MatchId([seed; 16]),
        [seed; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .expect("puzzle")
}

/// The creatures on both sides of the board: one for each player.
fn board() -> [Extra; 2] {
    [
        extra(MATE, "Creature — Bird", PLAYER, ZoneKind::Battlefield),
        extra(FOE, "Creature — Bird", OPPONENT, ZoneKind::Battlefield),
    ]
}

fn named(engine: &MagicEngine, zone: ZoneKind, player: Option<PlayerId>, name: &str) -> ObjectId {
    find(engine, zone, player, name).expect("object")
}

fn find(
    engine: &MagicEngine,
    zone: ZoneKind,
    player: Option<PlayerId>,
    name: &str,
) -> Option<ObjectId> {
    let definition = engine.pack.id_for_name(name).expect("definition");
    engine
        .objects_in(engine.location(zone, player))
        .iter()
        .copied()
        .find(|object| engine.card_definition(*object) == Some(definition))
}

fn on_battlefield(engine: &MagicEngine, name: &str) -> bool {
    find(engine, ZoneKind::Battlefield, None, name).is_some()
}

fn counters(engine: &MagicEngine, object: ObjectId) -> u32 {
    engine
        .state
        .objects()
        .get(object)
        .expect("object")
        .counters
        .get(&super::PLUS_ONE_PLUS_ONE_COUNTER)
        .map_or(0, |amount| u32::try_from(amount.get()).expect("count"))
}

/// Cast the source from hand and put its entry trigger on the stack,
/// choosing `target` when the trigger announces one. Then resolve the stack.
fn cast_and_resolve(engine: &mut MagicEngine, driver: &mut Driver, target: Option<ObjectId>) {
    let object = named(engine, ZoneKind::Hand, Some(PLAYER), SOURCE);
    driver.commit(engine, PLAYER, MagicCommand::CastSpell { object });
    // Pass priority until the spell and its trigger have resolved, naming
    // the trigger's target when the engine asks for it.
    for _ in 0..8 {
        if let Some(decision) = engine.pending_target_decision() {
            let target = target.expect("a target decision");
            let choice = decision
                .choose_single(Target::Object(target))
                .expect("legal target");
            let mut meta = engine.in_flight.as_ref().expect("target continuation").meta;
            meta.player = decision.authority;
            meta.actor = vizier_core::ActorId(u64::from(decision.authority.0));
            let outcome = engine.submit(meta, choice);
            assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
        } else {
            driver.pass_holder(engine);
        }
        if engine.stack_objects().is_empty()
            && find(engine, ZoneKind::Hand, Some(PLAYER), SOURCE).is_none()
            && engine.pending_target_decision().is_none()
            && (target.is_none() || !on_battlefield(engine, SOURCE) || !on_battlefield(engine, FOE))
        {
            break;
        }
    }
}

/// "Other" excludes the source (rule 201.5): 3 damage to each other
/// creature destroys both bystanders and leaves the source, which is a 2/2
/// that no later damage touches.
#[test]
fn damage_to_each_other_creature_spares_the_source() {
    let text = "When this creature enters, it deals 3 damage to each other creature.";
    let mut engine = game(1, "Creature — Bird", text, ZoneKind::Hand, &board());
    let mut driver = Driver::new();
    cast_and_resolve(&mut engine, &mut driver, None);
    assert!(on_battlefield(&engine, SOURCE));
    assert!(!on_battlefield(&engine, MATE));
    assert!(!on_battlefield(&engine, FOE));
}

/// A counter on each other creature you control skips the source and the
/// opponent's creature.
#[test]
fn counters_on_each_other_creature_you_control_skip_the_source() {
    let text = "When this creature enters, put a +1/+1 counter on each other creature you control.";
    let mut engine = game(2, "Creature — Bird", text, ZoneKind::Hand, &board());
    let mut driver = Driver::new();
    cast_and_resolve(&mut engine, &mut driver, None);
    let at = |name| counters(&engine, named(&engine, ZoneKind::Battlefield, None, name));
    assert_eq!(at(MATE), 1);
    assert_eq!(at(SOURCE), 0);
    assert_eq!(at(FOE), 0);
}

/// Rule 725.1 and 725.3: the player becomes the one monarch.
#[test]
fn becoming_the_monarch_designates_the_controller() {
    let text = "When this creature enters, you become the monarch.";
    let mut engine = game(3, "Creature — Bird", text, ZoneKind::Hand, &[]);
    let mut driver = Driver::new();
    assert_eq!(monarch::holder(engine.rules_query()), None);
    cast_and_resolve(&mut engine, &mut driver, None);
    assert_eq!(monarch::holder(engine.rules_query()), Some(PLAYER));
}

/// Rule 701.14a: the source and the target each deal damage equal to their
/// power to the other, so two 2/2 creatures destroy each other.
#[test]
fn a_creature_fights_its_target() {
    let text = "When this creature enters, it fights target creature you don't control.";
    let mut engine = game(4, "Creature — Bird", text, ZoneKind::Hand, &board());
    let mut driver = Driver::new();
    let foe = named(&engine, ZoneKind::Battlefield, None, FOE);
    cast_and_resolve(&mut engine, &mut driver, Some(foe));
    assert!(!on_battlefield(&engine, SOURCE));
    assert!(!on_battlefield(&engine, FOE));
    assert!(on_battlefield(&engine, MATE));
}

/// Rule 701.14a: a spell makes two targets fight each other.
#[test]
fn a_spell_makes_two_creatures_fight() {
    let text = "Target creature you control fights target creature you don't control.";
    let mut engine = game(5, "Sorcery", text, ZoneKind::Hand, &board());
    let mut driver = Driver::new();
    let [mate, foe] = [MATE, FOE].map(|name| named(&engine, ZoneKind::Battlefield, None, name));
    let object = named(&engine, ZoneKind::Hand, Some(PLAYER), SOURCE);
    let outcome = driver.submit(
        &mut engine,
        PLAYER,
        MagicCommand::CastSpell { object },
        String::new(),
    );
    let MagicOutcome::Suspended(decision) = outcome else {
        panic!("target decision: {outcome:?}");
    };
    let choice = MagicCommand::ChooseTargets {
        decision_id: decision.id,
        decision_revision: decision.expected_revision,
        groups: decision
            .groups
            .iter()
            .zip([mate, foe])
            .map(|(group, target)| TargetSelection {
                group_id: group.id,
                targets: vec![Target::Object(target)],
                divisions: Vec::new(),
            })
            .collect(),
    };
    driver.commit(&mut engine, PLAYER, choice);
    driver.resolve(&mut engine);
    assert!(!on_battlefield(&engine, MATE));
    assert!(!on_battlefield(&engine, FOE));
}

/// Rule 701.3a and 702.6a: the Equipment's entry trigger attaches it to the
/// creature its controller chose.
#[test]
fn an_equipment_attaches_itself_to_its_target() {
    let text = "When this Equipment enters, attach it to target creature you control.";
    let mut engine = game(6, "Artifact — Equipment", text, ZoneKind::Hand, &board());
    let mut driver = Driver::new();
    let mate = named(&engine, ZoneKind::Battlefield, None, MATE);
    cast_and_resolve(&mut engine, &mut driver, Some(mate));
    let equipment = named(&engine, ZoneKind::Battlefield, None, SOURCE);
    assert_eq!(engine.rules_query().attachments(mate), [equipment]);
}

/// Rule 115.1 and 404.1: a card in its controller's graveyard is a legal
/// target, and the spell returns it to its owner's hand.
#[test]
fn a_graveyard_card_is_a_target_the_spell_returns() {
    let text = "Return target creature card from your graveyard to your hand.";
    let others = [
        extra(MATE, "Creature — Bird", PLAYER, ZoneKind::Graveyard),
        extra(FOE, "Creature — Bird", OPPONENT, ZoneKind::Graveyard),
    ];
    let mut engine = game(7, "Sorcery", text, ZoneKind::Hand, &others);
    let mut driver = Driver::new();
    let mate = named(&engine, ZoneKind::Graveyard, Some(PLAYER), MATE);
    let object = named(&engine, ZoneKind::Hand, Some(PLAYER), SOURCE);
    let outcome = driver.submit(
        &mut engine,
        PLAYER,
        MagicCommand::CastSpell { object },
        String::new(),
    );
    let MagicOutcome::Suspended(decision) = outcome else {
        panic!("target decision: {outcome:?}");
    };
    // Only the controller's own graveyard card is legal.
    assert_eq!(decision.groups[0].legal_targets, [Target::Object(mate)]);
    let choice = decision
        .choose_single(Target::Object(mate))
        .expect("legal target");
    driver.commit(&mut engine, PLAYER, choice);
    driver.resolve(&mut engine);
    assert!(find(&engine, ZoneKind::Hand, Some(PLAYER), MATE).is_some());
    assert!(find(&engine, ZoneKind::Graveyard, Some(OPPONENT), FOE).is_some());
}

/// Rule 726.1 and 726.3: taking the initiative designates the player.
#[test]
fn taking_the_initiative_designates_the_controller() {
    let text = "When this creature enters, you take the initiative.";
    let mut engine = game(8, "Creature — Bird", text, ZoneKind::Hand, &[]);
    let mut driver = Driver::new();
    let object = named(&engine, ZoneKind::Hand, Some(PLAYER), SOURCE);
    driver.commit(&mut engine, PLAYER, MagicCommand::CastSpell { object });
    for _ in 0..2 {
        driver.pass_holder(&mut engine);
    }
    // The entry trigger is on the stack. Resolving it takes the initiative,
    // and the venture it triggers (rule 726.2) then waits for a dungeon.
    assert_eq!(engine.stack_objects().len(), 1);
    let outcome = driver.pass_holder(&mut engine);
    let outcome = if matches!(outcome, MagicOutcome::Committed(_)) {
        driver.pass_holder(&mut engine)
    } else {
        outcome
    };
    assert!(
        matches!(
            outcome,
            MagicOutcome::Committed(_) | MagicOutcome::SuspendedVenture(_)
        ),
        "{outcome:?}"
    );
    assert_eq!(
        crate::state::initiative::holder(&engine.state),
        Ok(Some(PLAYER))
    );
}

/// "A graveyard" includes every player's (rules 404.1 and 115.1a).
#[test]
fn a_graveyard_target_can_belong_to_either_player() {
    let others = [
        extra(MATE, "Creature — Bird", PLAYER, ZoneKind::Graveyard),
        extra(FOE, "Creature — Bird", OPPONENT, ZoneKind::Graveyard),
    ];
    let mut engine = game(
        9,
        "Sorcery",
        "Exile target card from a graveyard.",
        ZoneKind::Hand,
        &others,
    );
    let mut driver = Driver::new();
    let first = named(&engine, ZoneKind::Graveyard, Some(PLAYER), MATE);
    let second = named(&engine, ZoneKind::Graveyard, Some(OPPONENT), FOE);
    let object = named(&engine, ZoneKind::Hand, Some(PLAYER), SOURCE);
    let outcome = driver.submit(
        &mut engine,
        PLAYER,
        MagicCommand::CastSpell { object },
        String::new(),
    );
    let MagicOutcome::Suspended(decision) = outcome else {
        panic!("target decision: {outcome:?}");
    };
    let legal = &decision.groups[0].legal_targets;
    assert_eq!(legal.len(), 2);
    assert!(legal.contains(&Target::Object(first)));
    let choice = decision.choose_single(Target::Object(second)).unwrap();
    driver.commit(&mut engine, PLAYER, choice);
    assert_recipient_roots(&engine);
    driver.resolve(&mut engine);
    assert_eq!(
        named(&engine, ZoneKind::Graveyard, Some(PLAYER), MATE),
        first
    );
    assert!(find(&engine, ZoneKind::Exile, None, FOE).is_some());
    assert_recipient_roots(&engine);
}

/// The arriving object is a new permanent controlled by the player
/// resolving the spell, even if it came from another graveyard (400.7).
#[test]
fn a_graveyard_target_enters_under_the_spells_controller() {
    for (text, name, owner, tapped) in [
        (
            "Return target creature card from your graveyard to the battlefield.",
            MATE,
            PLAYER,
            false,
        ),
        (
            "Return target creature card from your graveyard to the battlefield tapped.",
            MATE,
            PLAYER,
            true,
        ),
        (
            "Put target creature card from a graveyard onto the battlefield under your control.",
            FOE,
            OPPONENT,
            false,
        ),
    ] {
        let others = [extra(name, "Creature — Bird", owner, ZoneKind::Graveyard)];
        let mut engine = game(71, "Sorcery", text, ZoneKind::Hand, &others);
        let mut driver = Driver::new();
        let card = named(&engine, ZoneKind::Graveyard, Some(owner), name);
        let object = named(&engine, ZoneKind::Hand, Some(PLAYER), SOURCE);
        driver.cast_target(&mut engine, PLAYER, object, Target::Object(card));
        assert_recipient_roots(&engine);
        driver.resolve(&mut engine);
        let arrived = named(&engine, ZoneKind::Battlefield, None, name);
        assert_ne!(arrived, card);
        assert!(find(&engine, ZoneKind::Graveyard, Some(owner), name).is_none());
        assert_eq!(engine.controller(arrived), Some(PLAYER));
        let object = engine.state.objects().get(arrived).unwrap();
        assert_eq!(engine.rules_query().owner(arrived), Some(owner));
        assert!(
            matches!(&object.role, crate::state::ObjectRole::Permanent(permanent) if permanent.tapped == tapped)
        );
        assert_recipient_roots(&engine);
    }
}

/// An announced creature spell is on the stack, not yet on the battlefield
/// (rules 112.1 and 701.5a).
#[test]
fn a_counterspell_targets_a_creature_on_the_stack() {
    let others = [extra(MATE, "Creature — Bird", PLAYER, ZoneKind::Hand)];
    let mut engine = game(
        10,
        "Instant",
        "Counter target creature spell.",
        ZoneKind::Hand,
        &others,
    );
    let mut driver = Driver::new();
    let creature = named(&engine, ZoneKind::Hand, Some(PLAYER), MATE);
    let counter = named(&engine, ZoneKind::Hand, Some(PLAYER), SOURCE);
    driver.commit(
        &mut engine,
        PLAYER,
        MagicCommand::CastSpell { object: creature },
    );
    let spell = *engine.stack_objects().last().unwrap();
    driver.cast_target(&mut engine, PLAYER, counter, Target::Object(spell));
    assert_recipient_roots(&engine);
    driver.resolve(&mut engine);
    assert!(engine.stack_objects().is_empty());
    assert!(find(&engine, ZoneKind::Graveyard, Some(PLAYER), MATE).is_some());
    assert_recipient_roots(&engine);
}

/// Odunos River Trawler needs a card with both types in its controller's
/// graveyard. Neither type on its own is enough (rules 205.2b and 404.1).
fn graveyard_pack(domain: &str) -> crate::CardPack {
    let spell = format!(
        r#"{{"oracle_id":"00000000-0000-4000-8000-00000000b301","name":"{SOURCE}","layout":"normal","type_line":"Sorcery","mana_cost":"{{0}}","oracle_text":"Return target enchantment creature card from {domain} graveyard to its owner's hand."}}"#
    );
    let both = r#"{"oracle_id":"00000000-0000-4000-8000-00000000b302","name":"Both Types","layout":"normal","type_line":"Enchantment Creature — Bird","mana_cost":"{1}","power":"2","toughness":"2","oracle_text":""}"#;
    let creature = r#"{"oracle_id":"00000000-0000-4000-8000-00000000b303","name":"Only Creature","layout":"normal","type_line":"Creature — Bird","mana_cost":"{1}","power":"2","toughness":"2","oracle_text":""}"#;
    let enchantment = r#"{"oracle_id":"00000000-0000-4000-8000-00000000b304","name":"Only Enchantment","layout":"normal","type_line":"Enchantment","mana_cost":"{1}","oracle_text":"Creatures you control get +1/+1."}"#;
    node_fixture_pack(&format!("{spell}\n{both}\n{creature}\n{enchantment}"))
}

fn graveyards(count: usize, domain: &str) -> MagicEngine {
    let pack = graveyard_pack(domain);
    let place = |name, owner, zone| PuzzleCard {
        definition: pack.id_for_name(name).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut cards = vec![place(SOURCE, PLAYER, ZoneKind::Hand)];
    for i in 0..count {
        let name = if i == 0 {
            "Both Types"
        } else if i % 2 == 0 {
            "Only Creature"
        } else {
            "Only Enchantment"
        };
        cards.push(place(name, PLAYER, ZoneKind::Graveyard));
    }
    cards.push(place("Both Types", OPPONENT, ZoneKind::Graveyard));
    for player in [PLAYER, OPPONENT] {
        cards.push(place("Only Creature", player, ZoneKind::Library));
    }
    MagicEngine::new_puzzle(
        MatchId([11; 16]),
        [11; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

#[test]
fn both_card_types_and_the_graveyard_owner_limit_targeting() {
    for (domain, expected, owner) in [("your", 1, PLAYER), ("a", 2, OPPONENT)] {
        let mut engine = graveyards(3, domain);
        let mut driver = Driver::new();
        let object = named(&engine, ZoneKind::Hand, Some(PLAYER), SOURCE);
        let both = named(&engine, ZoneKind::Graveyard, Some(owner), "Both Types");
        let outcome = driver.submit(
            &mut engine,
            PLAYER,
            MagicCommand::CastSpell { object },
            String::new(),
        );
        let MagicOutcome::Suspended(decision) = outcome else {
            panic!("target decision: {outcome:?}");
        };
        assert_eq!(decision.groups[0].legal_targets.len(), expected);
        let choice = decision.choose_single(Target::Object(both)).unwrap();
        driver.commit(&mut engine, PLAYER, choice);
        assert_recipient_roots(&engine);
        driver.resolve(&mut engine);
        assert!(find(&engine, ZoneKind::Hand, Some(owner), "Both Types").is_some());
        assert_recipient_roots(&engine);
    }
}

#[test]
fn graveyard_predicate_visits_each_candidate_once() {
    use crate::state::{ObjectReference, profile};
    for count in [50, 200, 800] {
        let pack = graveyard_pack("your");
        let mut library = vec![pack.id_for_name("Only Creature").unwrap(); count - 1];
        library.push(pack.id_for_name("Both Types").unwrap());
        library.push(pack.id_for_name(SOURCE).unwrap());
        let opposing = vec![pack.id_for_name("Both Types").unwrap()];
        let mut engine = MagicEngine::new_with_opening_hands(
            MatchId([12; 16]),
            [12; 32],
            pack,
            [(PLAYER, library), (OPPONENT, opposing)],
            0,
        )
        .unwrap();
        let spell = named(&engine, ZoneKind::Library, Some(PLAYER), SOURCE);
        super::test_support::move_to_zone(
            &mut engine,
            spell,
            ZoneKind::Hand,
            Some(PLAYER),
            crate::state::ObjectRole::ZoneCard,
            1,
        );
        let objects = engine
            .objects_in(engine.location(ZoneKind::Library, Some(PLAYER)))
            .to_vec();
        super::test_support::move_batch_to_zone(
            &mut engine,
            &objects,
            ZoneKind::Graveyard,
            Some(PLAYER),
            crate::state::ObjectRole::ZoneCard,
            2,
        );
        let spell = named(&engine, ZoneKind::Hand, Some(PLAYER), SOURCE);
        let both = named(&engine, ZoneKind::Graveyard, Some(PLAYER), "Both Types");
        let predicate = engine
            .pack
            .catalog()
            .abilities
            .iter()
            .flat_map(|ability| &ability.targets)
            .find(|target| {
                matches!(
                    target.predicate,
                    vizier_content_magic::TargetPredicate::ObjectMatching {
                        domain: vizier_content_magic::TargetObjectDomain::ControllerGraveyard,
                        ..
                    }
                )
            })
            .expect("the zone predicate");
        profile::begin_transition_counts();
        let legal = engine.rules_query().targets_for_predicate(
            &predicate.predicate,
            PLAYER,
            &ObjectReference::Live(spell),
            None,
            super::query::TargetingContext::default(),
            &[],
        );
        let counts = profile::finish_transition_counts();
        assert_eq!(legal, [Target::Object(both)]);
        assert_eq!(counts.target_predicate_visits, count);
        assert_eq!(counts.proposal_queries, 0);
    }
}

/// Target legality is checked again using current power (rules 208.1,
/// 608.2b). A response can put the creature outside the printed bound.
#[test]
fn a_power_bound_is_checked_again_after_a_response() {
    for respond in [false, true] {
        let response = Extra {
            text: "Target creature gets +1/+1 until end of turn.",
            ..extra("Response", "Instant", PLAYER, ZoneKind::Hand)
        };
        let mut engine = game(
            13,
            "Sorcery",
            "Destroy target creature with power 2 or less.",
            ZoneKind::Hand,
            &[
                response,
                extra(FOE, "Creature — Bird", OPPONENT, ZoneKind::Battlefield),
            ],
        );
        let mut driver = Driver::new();
        let creature = named(&engine, ZoneKind::Battlefield, None, FOE);
        let spell = named(&engine, ZoneKind::Hand, Some(PLAYER), SOURCE);
        driver.cast_target(&mut engine, PLAYER, spell, Target::Object(creature));
        if respond {
            let pump = named(&engine, ZoneKind::Hand, Some(PLAYER), "Response");
            driver.cast_target(&mut engine, PLAYER, pump, Target::Object(creature));
            driver.resolve(&mut engine);
            assert_eq!(
                engine
                    .current_characteristics(creature)
                    .unwrap()
                    .power
                    .unwrap()
                    .get(),
                3
            );
        }
        assert_recipient_roots(&engine);
        driver.resolve(&mut engine);
        assert_eq!(on_battlefield(&engine, FOE), respond);
        assert_recipient_roots(&engine);
    }
}

/// Stromkirk Mentor's source is also a Vampire. Only a different Vampire
/// with the right controller is legal (rules 201.5 and 603.3d).
#[test]
fn another_target_excludes_the_trigger_source() {
    let mut engine = game(
        14,
        "Creature — Vampire Soldier",
        "When this creature enters, put a +1/+1 counter on another target Vampire you control.",
        ZoneKind::Hand,
        &[
            extra(MATE, "Creature — Vampire", PLAYER, ZoneKind::Battlefield),
            extra(FOE, "Creature — Vampire", OPPONENT, ZoneKind::Battlefield),
            extra(
                "Not a Vampire",
                "Creature — Bird",
                PLAYER,
                ZoneKind::Battlefield,
            ),
        ],
    );
    let mut driver = Driver::new();
    let mate = named(&engine, ZoneKind::Battlefield, None, MATE);
    let object = named(&engine, ZoneKind::Hand, Some(PLAYER), SOURCE);
    driver.commit(&mut engine, PLAYER, MagicCommand::CastSpell { object });
    driver.pass_holder(&mut engine);
    driver.pass_holder(&mut engine);
    let decision = engine.pending_target_decision().expect("entry target");
    assert_eq!(decision.groups[0].legal_targets, [Target::Object(mate)]);
    let choice = decision.choose_single(Target::Object(mate)).unwrap();
    let mut meta = engine.in_flight.as_ref().unwrap().meta;
    meta.player = decision.authority;
    meta.actor = vizier_core::ActorId(u64::from(decision.authority.0));
    assert!(matches!(
        engine.submit(meta, choice),
        MagicOutcome::Committed(_)
    ));
    assert_recipient_roots(&engine);
    driver.resolve(&mut engine);
    assert_eq!(counters(&engine, mate), 1);
    for name in [SOURCE, FOE, "Not a Vampire"] {
        assert_eq!(
            counters(&engine, named(&engine, ZoneKind::Battlefield, None, name)),
            0
        );
    }
    assert_recipient_roots(&engine);
}

/// A "may" trigger still announces its target (rules 603.3d and 603.5).
/// The controller can decline the fight at resolution.
#[test]
fn an_optional_fight_targets_before_acceptance_and_survives_checkpoint() {
    for accept in [false, true] {
        let mut engine = game(
            15,
            "Creature — Beast",
            "When this creature enters, you may have it fight target creature you don't control.",
            ZoneKind::Hand,
            &board(),
        );
        let mut driver = Driver::new();
        let foe = named(&engine, ZoneKind::Battlefield, None, FOE);
        let object = named(&engine, ZoneKind::Hand, Some(PLAYER), SOURCE);
        driver.commit(&mut engine, PLAYER, MagicCommand::CastSpell { object });
        driver.pass_holder(&mut engine);
        driver.pass_holder(&mut engine);
        let targets = engine.pending_target_decision().expect("entry target");
        assert_eq!(targets.groups[0].legal_targets, [Target::Object(foe)]);
        assert_recipient_roots(&engine);
        driver.next_command = engine.pending_command_id().unwrap().0;
        driver.commit(
            &mut engine,
            PLAYER,
            targets.choose_single(Target::Object(foe)).unwrap(),
        );
        driver.pass_holder(&mut engine);
        driver.pass_holder(&mut engine);
        decide_trigger(&mut engine, &mut driver, accept);
        assert_eq!(on_battlefield(&engine, SOURCE), !accept);
        assert_eq!(on_battlefield(&engine, FOE), !accept);
        assert!(on_battlefield(&engine, MATE));
        assert_recipient_roots(&engine);
    }
}

fn decide_trigger(engine: &mut MagicEngine, driver: &mut Driver, accept: bool) {
    let choice = engine
        .pending_object_choice_decision()
        .expect("optional triggered effect");
    assert_eq!(choice.player, PLAYER);
    assert_eq!(choice.candidates, engine.stack_objects());
    assert!(engine.offers_optional_resolution(choice.source));
    assert_eq!(choice.candidates.len(), 1);
    assert_recipient_roots(engine);
    driver.checkpoint(engine);
    driver.next_command = engine.pending_command_id().unwrap().0;
    let command = if accept {
        MagicCommand::ChooseObject {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            object: choice.candidates[0],
        }
    } else {
        choice.cancel()
    };
    driver.commit(engine, PLAYER, command);
    assert!(engine.stack_objects().is_empty());
}

#[test]
fn an_optional_effect_applies_to_the_controller_group_without_a_target() {
    for accept in [false, true] {
        let mut engine = game(
            16,
            "Creature — Human Berserker Ally",
            "Whenever this creature or another Ally you control enters, you may have Ally creatures you control get +1/+0 until end of turn.",
            ZoneKind::Hand,
            &[
                extra(MATE, "Creature — Ally", PLAYER, ZoneKind::Battlefield),
                extra(FOE, "Creature — Ally", OPPONENT, ZoneKind::Battlefield),
            ],
        );
        let mut driver = Driver::new();
        let object = named(&engine, ZoneKind::Hand, Some(PLAYER), SOURCE);
        driver.commit(&mut engine, PLAYER, MagicCommand::CastSpell { object });
        driver.pass_holder(&mut engine);
        driver.pass_holder(&mut engine);
        assert!(engine.pending_target_decision().is_none());
        driver.pass_holder(&mut engine);
        driver.pass_holder(&mut engine);
        decide_trigger(&mut engine, &mut driver, accept);
        for name in [SOURCE, MATE, FOE] {
            let object = named(&engine, ZoneKind::Battlefield, None, name);
            assert_eq!(
                engine
                    .current_characteristics(object)
                    .unwrap()
                    .power
                    .unwrap()
                    .get(),
                if accept && name != FOE { 3 } else { 2 },
            );
        }
        assert_recipient_roots(&engine);
    }
}

#[test]
fn zone_counts_distinguish_owners_and_read_the_hand_after_a_draw() {
    for (text, gain) in [
        (
            "You gain life equal to the number of creature cards in your graveyard.",
            1,
        ),
        (
            "You gain life equal to the number of creature cards in all graveyards.",
            2,
        ),
        (
            "You gain life equal to the number of cards in your library.",
            3,
        ),
        (
            "Draw a card, then you gain life equal to the number of cards in your hand.",
            1,
        ),
    ] {
        let mut engine = game(
            17,
            "Instant",
            text,
            ZoneKind::Hand,
            &[
                extra(MATE, "Creature — Bird", PLAYER, ZoneKind::Graveyard),
                extra("Forest", "Basic Land — Forest", PLAYER, ZoneKind::Graveyard),
                extra(FOE, "Creature — Bird", OPPONENT, ZoneKind::Graveyard),
            ],
        );
        let mut driver = Driver::new();
        assert_recipient_roots(&engine);
        cast_and_resolve(&mut engine, &mut driver, None);
        assert_eq!(
            engine.player(PLAYER).unwrap().life.get(),
            20 + gain,
            "{text}"
        );
        assert_recipient_roots(&engine);
    }
}

#[test]
fn a_trigger_counts_the_cards_it_just_milled() {
    let mut engine = game(
        18,
        "Creature — Insect",
        "When this creature enters, mill two cards, then put a +1/+1 counter on this creature for each creature card in your graveyard.",
        ZoneKind::Hand,
        &[extra(MATE, "Creature — Bird", PLAYER, ZoneKind::Graveyard)],
    );
    cast_and_resolve(&mut engine, &mut Driver::new(), None);
    let source = named(&engine, ZoneKind::Battlefield, None, SOURCE);
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(PLAYER)))
            .len(),
        3
    );
    assert_eq!(counters(&engine, source), 3);
    assert_recipient_roots(&engine);
}

#[test]
fn discarding_a_whole_hand_needs_no_private_choice() {
    let mut engine = game(
        19,
        "Sorcery",
        "Target player discards their hand.",
        ZoneKind::Hand,
        &[
            extra(MATE, "Creature — Bird", OPPONENT, ZoneKind::Hand),
            extra(FOE, "Creature — Bird", OPPONENT, ZoneKind::Hand),
        ],
    );
    let mut driver = Driver::new();
    let spell = named(&engine, ZoneKind::Hand, Some(PLAYER), SOURCE);
    driver.cast_target(&mut engine, PLAYER, spell, Target::Player(OPPONENT));
    assert_recipient_roots(&engine);
    driver.resolve(&mut engine);
    for card in [MATE, FOE] {
        named(&engine, ZoneKind::Graveyard, Some(OPPONENT), card);
    }
    assert_recipient_roots(&engine);
}

#[test]
fn a_graveyard_exile_obeys_the_player_target_after_sacrificing_its_source() {
    let mut engine = game(
        20,
        "Artifact",
        "{T}, Sacrifice this artifact: Exile target player's graveyard.",
        ZoneKind::Battlefield,
        &[
            extra(MATE, "Creature — Bird", PLAYER, ZoneKind::Graveyard),
            extra(FOE, "Creature — Bird", OPPONENT, ZoneKind::Graveyard),
            extra(
                "Forest",
                "Basic Land — Forest",
                OPPONENT,
                ZoneKind::Graveyard,
            ),
        ],
    );
    let mut driver = Driver::new();
    let source = named(&engine, ZoneKind::Battlefield, None, SOURCE);
    let MagicOutcome::Suspended(target) = driver.submit(
        &mut engine,
        PLAYER,
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
        String::new(),
    ) else {
        panic!("graveyard target")
    };
    driver.commit(
        &mut engine,
        PLAYER,
        target.choose_single(Target::Player(OPPONENT)).unwrap(),
    );
    named(&engine, ZoneKind::Graveyard, Some(PLAYER), SOURCE);
    assert_recipient_roots(&engine);
    driver.checkpoint(&engine);
    driver.resolve(&mut engine);
    for card in [FOE, "Forest"] {
        named(&engine, ZoneKind::Exile, None, card);
    }
    for card in [MATE, SOURCE] {
        named(&engine, ZoneKind::Graveyard, Some(PLAYER), card);
    }
    assert_recipient_roots(&engine);
}

#[test]
fn the_target_chooses_two_discards_after_the_ability_source_leaves() {
    let mut engine = game(
        21,
        "Creature — Zombie",
        "Sacrifice this creature: Target player discards two cards.",
        ZoneKind::Battlefield,
        &[
            extra(MATE, "Creature — Bird", OPPONENT, ZoneKind::Hand),
            extra(FOE, "Creature — Bird", OPPONENT, ZoneKind::Hand),
            extra("Spare", "Creature — Cat", OPPONENT, ZoneKind::Hand),
        ],
    );
    let mut driver = Driver::new();
    let source = named(&engine, ZoneKind::Battlefield, None, SOURCE);
    let MagicOutcome::Suspended(target) = driver.submit(
        &mut engine,
        PLAYER,
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
        String::new(),
    ) else {
        panic!("discard target")
    };
    driver.commit(
        &mut engine,
        PLAYER,
        target.choose_single(Target::Player(OPPONENT)).unwrap(),
    );
    named(&engine, ZoneKind::Graveyard, Some(PLAYER), SOURCE);
    assert_recipient_roots(&engine);
    driver.checkpoint(&engine);
    assert!(matches!(
        driver.pass_holder(&mut engine),
        MagicOutcome::Committed(_)
    ));
    driver.pass_holder(&mut engine);
    driver.next_command = engine.pending_command_id().unwrap().0;
    let choice = engine.pending_object_group_decision().unwrap();
    assert_eq!(choice.player, OPPONENT);
    assert_eq!((choice.minimum, choice.maximum), (2, 2));
    let [first, second, spare] =
        [MATE, FOE, "Spare"].map(|name| named(&engine, ZoneKind::Hand, Some(OPPONENT), name));
    assert_eq!(choice.candidates.len(), 3);
    for card in [first, second, spare] {
        assert!(choice.candidates.contains(&card));
    }
    assert_recipient_roots(&engine);
    driver.checkpoint(&engine);
    for viewer in [PLAYER, OPPONENT] {
        let graph = engine.semantic_reference_graph(viewer).unwrap();
        assert_eq!(graph.pending_object_group.is_some(), viewer == OPPONENT);
    }
    let choose = |objects| MagicCommand::ChooseObjectGroup {
        decision_id: choice.id,
        decision_revision: choice.expected_revision,
        objects,
    };
    for (player, objects) in [
        (PLAYER, vec![first, second]),
        (OPPONENT, vec![first, first]),
    ] {
        let before = engine.state.canonical_hash();
        let outcome = driver.submit(&mut engine, player, choose(objects), String::new());
        assert!(matches!(outcome, MagicOutcome::Rejected(_)), "{outcome:?}");
        assert_eq!(engine.state.canonical_hash(), before);
    }
    driver.commit(&mut engine, OPPONENT, choose(vec![first, second]));
    for card in [MATE, FOE] {
        named(&engine, ZoneKind::Graveyard, Some(OPPONENT), card);
    }
    assert_eq!(
        named(&engine, ZoneKind::Hand, Some(OPPONENT), "Spare"),
        spare
    );
    assert_recipient_roots(&engine);
}

/// Rules 608.2c and 701.47. Returning the only Army leaves no choice of
/// creature. Amass makes a new token, then puts the counter on that token.
#[test]
fn amass_considers_the_battlefield_after_returning_the_only_army() {
    let mut engine = game(
        22,
        "Sorcery",
        "Return target nonland permanent to its owner's hand.\nAmass Zombies 1.",
        ZoneKind::Hand,
        &[extra(
            MATE,
            "Creature — Orc Army",
            PLAYER,
            ZoneKind::Battlefield,
        )],
    );
    let mut driver = Driver::new();
    let army = named(&engine, ZoneKind::Battlefield, None, MATE);
    let object = named(&engine, ZoneKind::Hand, Some(PLAYER), SOURCE);
    let MagicOutcome::Suspended(decision) = driver.submit(
        &mut engine,
        PLAYER,
        MagicCommand::CastSpell { object },
        String::new(),
    ) else {
        panic!("return target");
    };
    driver.commit(
        &mut engine,
        PLAYER,
        decision.choose_single(Target::Object(army)).unwrap(),
    );
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
    driver.resolve(&mut engine);
    assert!(engine.pending_object_choice_decision().is_none());
    named(&engine, ZoneKind::Hand, Some(PLAYER), MATE);
    let &[token] = engine.objects_in(engine.location(ZoneKind::Battlefield, None)) else {
        panic!("only the new Army remains");
    };
    assert_ne!(token, army);
    assert_eq!(engine.controller(token), Some(PLAYER));
    assert_eq!(counters(&engine, token), 1);
    assert_recipient_roots(&engine);
}
