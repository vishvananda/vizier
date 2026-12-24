//! Recipient and decision proofs for subtype searches.
use super::test_support::{Driver, assert_recipient_roots, object_in};
use crate::state::ZoneKind;
use crate::{
    CardPack, MagicCommand, MagicEngine, MagicOutcome, PendingObjectChoiceDecision,
    PendingObjectGroupDecision, PuzzleCard, PuzzleSetup,
};
use vizier_core::{MatchId, ObjectId, PlayerId};
const PLAYER: PlayerId = PlayerId(1);
const SPELL: &str = "00000000-0000-4000-8000-00000000c001";
const CARD: &str = "00000000-0000-4000-8000-00000000c002";

fn count(engine: &MagicEngine, zone: ZoneKind) -> usize {
    engine.objects_in(engine.location(zone, Some(PLAYER))).len()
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

fn shuffles(engine: &MagicEngine) -> usize {
    engine
        .batches()
        .iter()
        .flat_map(|batch| &batch.events)
        .filter(|event| matches!(event.kind, crate::state::MagicEventKind::RegionShuffled(_)))
        .count()
}

#[test]
fn maximus_can_find_cast_and_sacrifice_equipment_for_energy() {
    use super::test_support::{CARDS, MOUNTAIN, node_fixture_pack};
    use crate::{AbilityActivation, ManaPaymentChoice, PaymentSelection};
    let source = serde_json::json!({
        "oracle_id": SPELL, "name": "Maximus, Knight Apparent",
        "layout":"normal", "mana_cost":"{3}{R}", "type_line":"Legendary Creature — Human Knight",
        "oracle_text":"Trample\nWhen Maximus enters, you may search your library for an Equipment card with mana value 2, reveal it, put it into your hand, then shuffle.\n{1}, Sacrifice an artifact: You get {E}{E} (two energy counters).",
        "power":"4", "toughness":"4", "keywords":["Trample"]
    });
    let equipment = serde_json::json!({
        "oracle_id": CARD, "name": "Test Harness", "layout":"normal",
        "mana_cost":"{2}", "type_line":"Artifact — Equipment", "oracle_text":"Equip {1}", "keywords":["Equip"]
    });
    let mountain = CARDS.lines().find(|line| line.contains(MOUNTAIN)).unwrap();
    let pack = node_fixture_pack(&format!("{source}\n{equipment}\n{mountain}"));
    let ordinal = pack
        .abilities(pack.id_for_oracle(SPELL).unwrap())
        .iter()
        .find(|ability| ability.activation.is_some())
        .unwrap()
        .ordinal;
    let card = |id, zone| PuzzleCard {
        definition: pack.id_for_oracle(id).unwrap(),
        owner: PLAYER,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut cards = vec![
        card(SPELL, ZoneKind::Hand),
        card(CARD, ZoneKind::Library),
        card(MOUNTAIN, ZoneKind::Library),
    ];
    cards.extend((0..7).map(|_| card(MOUNTAIN, ZoneKind::Battlefield)));
    let mut engine = MagicEngine::new_puzzle(
        MatchId([0xc8; 16]),
        [0xc8; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut driver = Driver::new();
    for activation in engine.available_mana_abilities(PLAYER) {
        driver.commit(
            &mut engine,
            PLAYER,
            MagicCommand::ActivateManaAbility { activation },
        );
    }
    let prompt = cast_until_search(&mut engine, &mut driver);
    driver.checkpoint(&engine);
    let outcome = driver.submit(
        &mut engine,
        PLAYER,
        prompt.choose(prompt.candidates()[0]),
        String::new(),
    );
    let MagicOutcome::SuspendedObjectGroup(choice) = outcome else {
        panic!("{outcome:?}")
    };
    let found = object_in(&engine, Some(PLAYER), ZoneKind::Library, CARD);
    assert_eq!(choice.candidates, vec![found]);
    assert_recipient_roots(&engine);
    driver.commit(&mut engine, PLAYER, choice.choose(vec![found]).unwrap());
    assert_eq!(shuffles(&engine), 1);
    let object = object_in(&engine, Some(PLAYER), ZoneKind::Hand, CARD);
    driver.commit(&mut engine, PLAYER, MagicCommand::CastSpell { object });
    driver.resolve(&mut engine);
    let source = object_in(&engine, None, ZoneKind::Battlefield, SPELL);
    let artifact = object_in(&engine, None, ZoneKind::Battlefield, CARD);
    let activation = AbilityActivation {
        source,
        ability_ordinal: ordinal,
    };
    let outcome = driver.submit(
        &mut engine,
        PLAYER,
        MagicCommand::ActivateAbility { activation },
        String::new(),
    );
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("{outcome:?}")
    };
    driver.commit(
        &mut engine,
        PLAYER,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::Pay(PaymentSelection {
                floating: vec![0],
                sacrifices: vec![artifact],
                ..PaymentSelection::default()
            }),
        },
    );
    let energy = super::counter_kind::ENERGY_COUNTER;
    object_in(&engine, Some(PLAYER), ZoneKind::Graveyard, CARD);
    assert!(
        !engine.active_game().players[&PLAYER]
            .counters
            .contains_key(&energy)
    );
    assert_recipient_roots(&engine);
    driver.resolve(&mut engine);
    assert_eq!(
        engine.active_game().players[&PLAYER].counters[&energy].get(),
        2
    );
    assert_recipient_roots(&engine);
}

#[test]
fn optional_subtype_search_preserves_choice_reveal_and_kindred_cards() {
    const GOBLIN: &str = "00000000-0000-4000-8000-00000000c004";
    const KINDRED: &str = "00000000-0000-4000-8000-00000000c005";
    let source = serde_json::json!({"oracle_id": SPELL, "name": "Search Host", "layout": "normal", "mana_cost": "{0}", "type_line": "Creature — Human", "oracle_text": "When this creature enters, you may search your library for an Elf card, reveal it, put it into your hand, then shuffle.", "power": "1", "toughness": "1", "keywords": []});
    let elf = serde_json::json!({"oracle_id": CARD, "name": "Elf Creature", "layout": "normal", "mana_cost": "{0}", "type_line": "Creature — Elf", "oracle_text": "", "power": "1", "toughness": "1", "keywords": []});
    let goblin = serde_json::json!({"oracle_id": GOBLIN, "name": "Goblin Creature", "layout": "normal", "mana_cost": "{0}", "type_line": "Creature — Goblin", "oracle_text": "", "power": "1", "toughness": "1", "keywords": []});
    let kindred = serde_json::json!({"oracle_id": KINDRED, "name": "Elf Kindred", "layout": "normal", "mana_cost": "{0}", "type_line": "Kindred Enchantment — Elf", "oracle_text": "{T}: Add {G}.", "keywords": []});
    let grammar = vizier_content_magic_compiler::OracleGrammarCompiler::shared().unwrap();
    let ruleset = vizier_content_magic_compiler::default_ruleset().unwrap();
    let source_card = serde_json::from_value(source.clone()).unwrap();
    let (path, _) = grammar.compile_with_path(&source_card, &ruleset);
    assert_eq!(
        path,
        vizier_content_magic_compiler::oracle_node::CompilePath::Node
    );
    let pack =
        super::test_support::oracle_fixture_pack(&format!("{source}\n{elf}\n{goblin}\n{kindred}"));
    for answer in 0..3 {
        let (mut engine, mut driver) = library_game(&pack, &[CARD, GOBLIN, KINDRED]);
        let prompt = cast_until_search(&mut engine, &mut driver);
        assert_eq!(prompt.candidates().len(), 1);
        driver.checkpoint(&engine);
        if answer == 0 {
            driver.commit(&mut engine, PLAYER, prompt.decline());
            assert_eq!(shuffles(&engine), 0);
            assert_eq!(count(&engine, ZoneKind::Hand), 0);
        } else {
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
                .expect("subtype choice");
            let elf = object_in(&engine, Some(PLAYER), ZoneKind::Library, CARD);
            let kindred = object_in(&engine, Some(PLAYER), ZoneKind::Library, KINDRED);
            let goblin = object_in(&engine, Some(PLAYER), ZoneKind::Library, GOBLIN);
            assert_eq!(decision.candidates.len(), 2);
            assert!(decision.candidates.contains(&elf));
            assert!(decision.candidates.contains(&kindred));
            assert!(decision.choose(goblin).is_none());
            assert_recipient_roots(&engine);
            driver.checkpoint(&engine);
            let command = if answer == 1 {
                decision.cancel()
            } else {
                decision.choose(kindred).unwrap()
            };
            driver.commit(&mut engine, PLAYER, command);
            assert_eq!(shuffles(&engine), 1);
            assert_eq!(count(&engine, ZoneKind::Hand), usize::from(answer == 2));
            if answer == 2 {
                let found = object_in(&engine, Some(PLAYER), ZoneKind::Hand, KINDRED);
                assert!(
                    engine
                        .rules_query()
                        .object_knowledge(PlayerId(2), found)
                        .contains(crate::state::KnowledgeMask::DEFINITION)
                );
            }
        }
        assert_recipient_roots(&engine);
    }
}

#[test]
fn optional_mana_value_search_keeps_private_group_and_public_reveal() {
    const TOO_COSTLY: &str = "00000000-0000-4000-8000-00000000c006";
    const WRONG_TYPE: &str = "00000000-0000-4000-8000-00000000c007";
    let source = serde_json::json!({"oracle_id": SPELL, "name": "Search Mage", "layout": "normal", "mana_cost": "{0}", "type_line": "Creature — Human Wizard", "oracle_text": "When this creature enters, you may search your library for an artifact card with mana value 3, reveal it, put it into your hand, then shuffle.", "power": "1", "toughness": "1", "keywords": []});
    let found = serde_json::json!({"oracle_id": CARD, "name": "Matching Artifact", "layout": "normal", "mana_cost": "{3}", "type_line": "Artifact", "oracle_text": "{T}: Add {C}.", "keywords": []});
    let costly = serde_json::json!({"oracle_id": TOO_COSTLY, "name": "Costly Artifact", "layout": "normal", "mana_cost": "{4}", "type_line": "Artifact", "oracle_text": "{T}: Add {C}.", "keywords": []});
    let creature = serde_json::json!({"oracle_id": WRONG_TYPE, "name": "Other Card", "layout": "normal", "mana_cost": "{3}", "type_line": "Creature — Human", "oracle_text": "", "power": "1", "toughness": "1", "keywords": []});
    let pack = super::test_support::oracle_fixture_pack(&format!(
        "{source}\n{found}\n{costly}\n{creature}"
    ));
    for answer in 0..3 {
        let (mut engine, mut driver) = library_game(&pack, &[CARD, TOO_COSTLY, WRONG_TYPE]);
        let prompt = cast_until_search(&mut engine, &mut driver);
        driver.checkpoint(&engine);
        if answer == 0 {
            driver.commit(&mut engine, PLAYER, prompt.decline());
            assert_eq!(shuffles(&engine), 0);
            assert_recipient_roots(&engine);
            continue;
        }
        let outcome = driver.submit(
            &mut engine,
            PLAYER,
            prompt.choose(prompt.candidates()[0]),
            String::new(),
        );
        assert!(
            matches!(outcome, MagicOutcome::SuspendedObjectGroup(_)),
            "{outcome:?}"
        );
        let decision = engine.pending_object_group_decision().unwrap();
        assert_eq!(
            decision.kind,
            crate::ObjectGroupChoiceKind::LibrarySelection
        );
        assert_eq!(
            (decision.minimum, decision.maximum, decision.ordered),
            (0, 1, false)
        );
        let found = object_in(&engine, Some(PLAYER), ZoneKind::Library, CARD);
        let costly = object_in(&engine, Some(PLAYER), ZoneKind::Library, TOO_COSTLY);
        let wrong_type = object_in(&engine, Some(PLAYER), ZoneKind::Library, WRONG_TYPE);
        assert_eq!(decision.candidates, vec![found]);
        assert!(decision.choose(vec![costly]).is_none());
        assert!(decision.choose(vec![wrong_type]).is_none());
        let rejected = driver.submit(
            &mut engine,
            PLAYER,
            MagicCommand::ChooseObjectGroup {
                decision_id: decision.id,
                decision_revision: decision.expected_revision,
                objects: vec![costly],
            },
            "wrong mana value".to_owned(),
        );
        assert!(
            matches!(rejected, MagicOutcome::Rejected(_)),
            "{rejected:?}"
        );
        assert_eq!(engine.pending_object_group_decision().unwrap(), decision);
        assert_recipient_roots(&engine);
        driver.checkpoint(&engine);
        let command = decision
            .choose(if answer == 1 { Vec::new() } else { vec![found] })
            .unwrap();
        driver.commit(&mut engine, PLAYER, command);
        assert_eq!(shuffles(&engine), 1);
        assert_eq!(count(&engine, ZoneKind::Hand), usize::from(answer == 2));
        if answer == 2 {
            let found = object_in(&engine, Some(PLAYER), ZoneKind::Hand, CARD);
            assert!(
                engine
                    .rules_query()
                    .object_knowledge(PlayerId(2), found)
                    .contains(crate::state::KnowledgeMask::DEFINITION)
            );
        }
        assert_recipient_roots(&engine);
    }
}

#[test]
fn optional_composed_name_and_mana_search_keeps_its_continuation() {
    const TOO_COSTLY: &str = "00000000-0000-4000-8000-00000000c006";
    const WRONG_TYPE: &str = "00000000-0000-4000-8000-00000000c007";
    const WRONG_NAME: &str = "00000000-0000-4000-8000-00000000c008";
    let source = serde_json::json!({"oracle_id": SPELL, "name": "Search Mage", "layout": "normal", "mana_cost": "{0}", "type_line": "Creature — Human Wizard", "oracle_text": "When this creature enters, you may search your library for an artifact card named Ornithopter with mana value 3, reveal it, put it into your hand, then shuffle.", "power": "1", "toughness": "1", "keywords": []});
    let found = serde_json::json!({"oracle_id": CARD, "name": "Ornithopter", "layout": "normal", "mana_cost": "{3}", "type_line": "Artifact", "oracle_text": "{T}: Add {C}.", "keywords": []});
    let costly = serde_json::json!({"oracle_id": TOO_COSTLY, "name": "Ornithopter", "layout": "normal", "mana_cost": "{4}", "type_line": "Artifact", "oracle_text": "{T}: Add {C}.", "keywords": []});
    let creature = serde_json::json!({"oracle_id": WRONG_TYPE, "name": "Ornithopter", "layout": "normal", "mana_cost": "{3}", "type_line": "Creature — Human", "oracle_text": "", "power": "1", "toughness": "1", "keywords": []});
    let wrong_name = serde_json::json!({"oracle_id": WRONG_NAME, "name": "Different Relic", "layout": "normal", "mana_cost": "{3}", "type_line": "Artifact", "oracle_text": "{T}: Add {C}.", "keywords": []});
    let pack = super::test_support::oracle_fixture_pack(&format!(
        "{source}\n{found}\n{costly}\n{creature}\n{wrong_name}"
    ));
    for answer in 0..3 {
        let (mut engine, mut driver) =
            library_game(&pack, &[CARD, TOO_COSTLY, WRONG_TYPE, WRONG_NAME]);
        let prompt = cast_until_search(&mut engine, &mut driver);
        driver.checkpoint(&engine);
        if answer == 0 {
            driver.commit(&mut engine, PLAYER, prompt.decline());
            assert_eq!(shuffles(&engine), 0);
            assert_recipient_roots(&engine);
            continue;
        }
        let outcome = driver.submit(
            &mut engine,
            PLAYER,
            prompt.choose(prompt.candidates()[0]),
            String::new(),
        );
        assert!(
            matches!(outcome, MagicOutcome::SuspendedObjectGroup(_)),
            "{outcome:?}"
        );
        let decision = engine.pending_object_group_decision().unwrap();
        assert_eq!(
            decision.kind,
            crate::ObjectGroupChoiceKind::LibrarySelection
        );
        assert_eq!(
            (decision.minimum, decision.maximum, decision.ordered),
            (0, 1, false)
        );
        let found = object_in(&engine, Some(PLAYER), ZoneKind::Library, CARD);
        let costly = object_in(&engine, Some(PLAYER), ZoneKind::Library, TOO_COSTLY);
        let wrong_type = object_in(&engine, Some(PLAYER), ZoneKind::Library, WRONG_TYPE);
        let wrong_name = object_in(&engine, Some(PLAYER), ZoneKind::Library, WRONG_NAME);
        assert_eq!(decision.candidates, vec![found]);
        assert!(decision.choose(vec![costly]).is_none());
        assert!(decision.choose(vec![wrong_type]).is_none());
        assert!(decision.choose(vec![wrong_name]).is_none());
        let rejected = driver.submit(
            &mut engine,
            PLAYER,
            MagicCommand::ChooseObjectGroup {
                decision_id: decision.id,
                decision_revision: decision.expected_revision,
                objects: vec![costly],
            },
            "wrong mana value".to_owned(),
        );
        assert!(
            matches!(rejected, MagicOutcome::Rejected(_)),
            "{rejected:?}"
        );
        assert_eq!(engine.pending_object_group_decision().unwrap(), decision);
        assert_recipient_roots(&engine);
        driver.checkpoint(&engine);
        let command = decision
            .choose(if answer == 1 { Vec::new() } else { vec![found] })
            .unwrap();
        driver.commit(&mut engine, PLAYER, command);
        assert_eq!(shuffles(&engine), 1);
        assert_eq!(count(&engine, ZoneKind::Hand), usize::from(answer == 2));
        if answer == 2 {
            let found = object_in(&engine, Some(PLAYER), ZoneKind::Hand, CARD);
            assert!(
                engine
                    .rules_query()
                    .object_knowledge(PlayerId(2), found)
                    .contains(crate::state::KnowledgeMask::DEFINITION)
            );
        }
        assert_recipient_roots(&engine);
    }
}

#[test]
fn harbinger_search_top_preserves_choice_and_reveal() {
    const GOBLIN: &str = "00000000-0000-4000-8000-00000000c004";
    let source = serde_json::json!({"oracle_id": SPELL, "name": "Top Searcher", "layout": "normal", "mana_cost": "{0}", "type_line": "Creature — Human", "oracle_text": "When this creature enters, you may search your library for an Elf card, reveal it, then shuffle and put that card on top.", "power": "1", "toughness": "1", "keywords": []});
    let elf = serde_json::json!({"oracle_id": CARD, "name": "Elf Creature", "layout": "normal", "mana_cost": "{0}", "type_line": "Creature — Elf", "oracle_text": "", "power": "1", "toughness": "1", "keywords": []});
    let goblin = serde_json::json!({"oracle_id": GOBLIN, "name": "Goblin Creature", "layout": "normal", "mana_cost": "{0}", "type_line": "Creature — Goblin", "oracle_text": "", "power": "1", "toughness": "1", "keywords": []});
    let pack = super::test_support::oracle_fixture_pack(&format!("{source}\n{elf}\n{goblin}"));
    for answer in 0..3 {
        let (mut engine, mut driver) = library_game(&pack, &[CARD, GOBLIN]);
        let prompt = cast_until_search(&mut engine, &mut driver);
        driver.checkpoint(&engine);
        if answer == 0 {
            driver.commit(&mut engine, PLAYER, prompt.decline());
            assert_eq!(shuffles(&engine), 0);
            assert_recipient_roots(&engine);
            continue;
        }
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
        let decision = engine.pending_object_choice_decision().unwrap();
        let elf = object_in(&engine, Some(PLAYER), ZoneKind::Library, CARD);
        let goblin = object_in(&engine, Some(PLAYER), ZoneKind::Library, GOBLIN);
        assert_eq!(decision.candidates, vec![elf]);
        let rejected = driver.submit(
            &mut engine,
            PLAYER,
            MagicCommand::ChooseObject {
                decision_id: decision.id,
                decision_revision: decision.expected_revision,
                object: goblin,
            },
            "ineligible subtype".to_owned(),
        );
        assert!(
            matches!(rejected, MagicOutcome::Rejected(_)),
            "{rejected:?}"
        );
        assert_eq!(engine.pending_object_choice_decision().unwrap(), decision);
        assert_recipient_roots(&engine);
        driver.checkpoint(&engine);
        let command = if answer == 1 {
            decision.cancel()
        } else {
            decision.choose(elf).unwrap()
        };
        driver.commit(&mut engine, PLAYER, command);
        assert_eq!(shuffles(&engine), 1);
        if answer == 2 {
            assert_eq!(
                engine
                    .objects_in(engine.location(ZoneKind::Library, Some(PLAYER)))
                    .last(),
                Some(&elf)
            );
            assert!(
                engine
                    .rules_query()
                    .object_knowledge(PlayerId(2), elf)
                    .contains(crate::state::KnowledgeMask::DEFINITION)
            );
        }
        assert_recipient_roots(&engine);
    }
}

#[test]
fn nonoptional_basic_union_search_rejects_duals_and_keeps_reveal() {
    const MOUNTAIN: &str = "00000000-0000-4000-8000-00000000c009";
    const DUAL: &str = "00000000-0000-4000-8000-00000000c00a";
    const FOREST: &str = "00000000-0000-4000-8000-00000000c00b";
    let source = serde_json::json!({"oracle_id": SPELL, "name": "Monument Probe", "layout": "normal", "mana_cost": "{0}", "type_line": "Artifact", "oracle_text": "When this artifact enters, search your library for a basic Island, Mountain, or Plains card, reveal it, put it into your hand, then shuffle.", "keywords": []});
    let island = serde_json::json!({"oracle_id": CARD, "name": "Test Island", "layout": "normal", "type_line": "Basic Land — Island", "oracle_text": "", "keywords": []});
    let mountain = serde_json::json!({"oracle_id": MOUNTAIN, "name": "Test Mountain", "layout": "normal", "type_line": "Basic Land — Mountain", "oracle_text": "", "keywords": []});
    let dual = serde_json::json!({"oracle_id": DUAL, "name": "Test Dual", "layout": "normal", "type_line": "Land — Island Mountain", "oracle_text": "{T}: Add {U}.", "keywords": []});
    let forest = serde_json::json!({"oracle_id": FOREST, "name": "Test Forest", "layout": "normal", "type_line": "Basic Land — Forest", "oracle_text": "", "keywords": []});
    let pack = super::test_support::oracle_fixture_pack(&format!(
        "{source}\n{island}\n{mountain}\n{dual}\n{forest}"
    ));
    for choose in [false, true] {
        let (mut engine, mut driver) = library_game(&pack, &[CARD, MOUNTAIN, DUAL, FOREST]);
        let Search::Group(decision) = cast_until_search(&mut engine, &mut driver) else {
            panic!("expected a library selection group");
        };
        assert_eq!(
            decision.kind,
            crate::ObjectGroupChoiceKind::LibrarySelection
        );
        assert_eq!(
            (decision.minimum, decision.maximum, decision.ordered),
            (0, 1, false)
        );
        let island = object_in(&engine, Some(PLAYER), ZoneKind::Library, CARD);
        let mountain = object_in(&engine, Some(PLAYER), ZoneKind::Library, MOUNTAIN);
        let dual = object_in(&engine, Some(PLAYER), ZoneKind::Library, DUAL);
        let forest = object_in(&engine, Some(PLAYER), ZoneKind::Library, FOREST);
        assert_eq!(decision.candidates.len(), 2);
        assert!(decision.candidates.contains(&island));
        assert!(decision.candidates.contains(&mountain));
        assert!(decision.choose(vec![forest]).is_none());
        let rejected = driver.submit(
            &mut engine,
            PLAYER,
            MagicCommand::ChooseObjectGroup {
                decision_id: decision.id,
                decision_revision: decision.expected_revision,
                objects: vec![dual],
            },
            "nonbasic dual".to_owned(),
        );
        assert!(
            matches!(rejected, MagicOutcome::Rejected(_)),
            "{rejected:?}"
        );
        assert_eq!(engine.pending_object_group_decision().unwrap(), decision);
        assert_recipient_roots(&engine);
        driver.checkpoint(&engine);
        driver.commit(
            &mut engine,
            PLAYER,
            decision
                .choose(if choose { vec![island] } else { Vec::new() })
                .unwrap(),
        );
        assert_eq!(shuffles(&engine), 1);
        if choose {
            let found = object_in(&engine, Some(PLAYER), ZoneKind::Hand, CARD);
            assert!(
                engine
                    .rules_query()
                    .object_knowledge(PlayerId(2), found)
                    .contains(crate::state::KnowledgeMask::DEFINITION)
            );
        }
        assert_recipient_roots(&engine);
    }
}

#[test]
fn optional_basic_entry_search_preserves_choice_and_decline() {
    const FOREST: &str = "00000000-0000-4000-8000-00000000c00b";
    const DUAL: &str = "00000000-0000-4000-8000-00000000c00a";
    let source = serde_json::json!({"oracle_id": SPELL, "name": "Land Searcher", "layout": "normal", "mana_cost": "{0}", "type_line": "Creature — Elf", "oracle_text": "When this creature enters, you may search your library for a basic land card, put it onto the battlefield tapped, then shuffle.", "power": "1", "toughness": "1", "keywords": []});
    let island = serde_json::json!({"oracle_id": CARD, "name": "Test Island", "layout": "normal", "type_line": "Basic Land — Island", "oracle_text": "", "keywords": []});
    let forest = serde_json::json!({"oracle_id": FOREST, "name": "Test Forest", "layout": "normal", "type_line": "Basic Land — Forest", "oracle_text": "", "keywords": []});
    let dual = serde_json::json!({"oracle_id": DUAL, "name": "Test Dual", "layout": "normal", "type_line": "Land — Island Forest", "oracle_text": "{T}: Add {U}.", "keywords": []});
    let pack =
        super::test_support::oracle_fixture_pack(&format!("{source}\n{island}\n{forest}\n{dual}"));
    for answer in 0..3 {
        let (mut engine, mut driver) = library_game(&pack, &[CARD, FOREST, DUAL]);
        let prompt = cast_until_search(&mut engine, &mut driver);
        driver.checkpoint(&engine);
        if answer == 0 {
            driver.commit(&mut engine, PLAYER, prompt.decline());
            assert_eq!(shuffles(&engine), 0);
            assert_recipient_roots(&engine);
            continue;
        }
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
        let decision = engine.pending_object_choice_decision().unwrap();
        let island = object_in(&engine, Some(PLAYER), ZoneKind::Library, CARD);
        let forest = object_in(&engine, Some(PLAYER), ZoneKind::Library, FOREST);
        let dual = object_in(&engine, Some(PLAYER), ZoneKind::Library, DUAL);
        assert_eq!(decision.candidates.len(), 2);
        assert!(decision.candidates.contains(&island));
        assert!(decision.candidates.contains(&forest));
        let rejected = driver.submit(
            &mut engine,
            PLAYER,
            MagicCommand::ChooseObject {
                decision_id: decision.id,
                decision_revision: decision.expected_revision,
                object: dual,
            },
            "nonbasic dual".to_owned(),
        );
        assert!(
            matches!(rejected, MagicOutcome::Rejected(_)),
            "{rejected:?}"
        );
        assert_eq!(engine.pending_object_choice_decision().unwrap(), decision);
        assert_recipient_roots(&engine);
        driver.checkpoint(&engine);
        let command = if answer == 1 {
            decision.cancel()
        } else {
            decision.choose(forest).unwrap()
        };
        driver.commit(&mut engine, PLAYER, command);
        assert_eq!(shuffles(&engine), 1);
        if answer == 2 {
            let forest = object_in(&engine, None, ZoneKind::Battlefield, FOREST);
            assert!(
                matches!(&engine.state.objects().get(forest).unwrap().role, crate::state::ObjectRole::Permanent(permanent) if permanent.tapped)
            );
        }
        assert_recipient_roots(&engine);
    }
}

#[test]
fn optional_aura_search_preserves_scalar_choice_and_reveal() {
    const OTHER: &str = "00000000-0000-4000-8000-00000000c00c";
    let source = serde_json::json!({"oracle_id": SPELL, "name": "Aura Searcher", "layout": "normal", "mana_cost": "{0}", "type_line": "Creature — Human", "oracle_text": "When this creature enters, you may search your library for an Aura card, reveal it, put it into your hand, then shuffle.", "power": "1", "toughness": "1", "keywords": []});
    let aura = serde_json::json!({"oracle_id": CARD, "name": "Test Aura", "layout": "normal", "mana_cost": "{1}", "type_line": "Enchantment — Aura", "oracle_text": "Enchant creature\nEnchanted creature gets +1/+1.", "keywords": ["Enchant"]});
    let other = serde_json::json!({"oracle_id": OTHER, "name": "Other Enchantment", "layout": "normal", "mana_cost": "{1}", "type_line": "Enchantment", "oracle_text": "{T}: Add {G}.", "keywords": []});
    let pack = super::test_support::oracle_fixture_pack(&format!("{source}\n{aura}\n{other}"));
    for answer in 0..3 {
        let (mut engine, mut driver) = library_game(&pack, &[CARD, OTHER]);
        let prompt = cast_until_search(&mut engine, &mut driver);
        driver.checkpoint(&engine);
        if answer == 0 {
            driver.commit(&mut engine, PLAYER, prompt.decline());
            assert_eq!(shuffles(&engine), 0);
            assert_recipient_roots(&engine);
            continue;
        }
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
        let decision = engine.pending_object_choice_decision().unwrap();
        let aura = object_in(&engine, Some(PLAYER), ZoneKind::Library, CARD);
        let other = object_in(&engine, Some(PLAYER), ZoneKind::Library, OTHER);
        assert_eq!(decision.candidates, vec![aura]);
        let rejected = driver.submit(
            &mut engine,
            PLAYER,
            MagicCommand::ChooseObject {
                decision_id: decision.id,
                decision_revision: decision.expected_revision,
                object: other,
            },
            "non-Aura".to_owned(),
        );
        assert!(
            matches!(rejected, MagicOutcome::Rejected(_)),
            "{rejected:?}"
        );
        assert_eq!(engine.pending_object_choice_decision().unwrap(), decision);
        assert_recipient_roots(&engine);
        driver.checkpoint(&engine);
        let command = if answer == 1 {
            decision.cancel()
        } else {
            decision.choose(aura).unwrap()
        };
        driver.commit(&mut engine, PLAYER, command);
        assert_eq!(shuffles(&engine), 1);
        if answer == 2 {
            let aura = object_in(&engine, Some(PLAYER), ZoneKind::Hand, CARD);
            assert!(
                engine
                    .rules_query()
                    .object_knowledge(PlayerId(2), aura)
                    .contains(crate::state::KnowledgeMask::DEFINITION)
            );
        }
        assert_recipient_roots(&engine);
    }
}

#[test]
fn printed_primeval_herald_searches_from_attack_after_declining_entry() {
    const HERALD: &str = "495348d7-bc11-4209-8b0f-72db2e6c6993";
    const FOREST: &str = "00000000-0000-4000-8000-00000000c00b";
    let herald = serde_json::json!({"oracle_id": HERALD, "name": "Primeval Herald", "layout": "normal", "mana_cost": "{3}{G}", "type_line": "Creature — Elf Scout", "oracle_text": "Trample\nWhenever this creature enters or attacks, you may search your library for a basic land card, put it onto the battlefield tapped, then shuffle.", "power": "3", "toughness": "1", "keywords": ["Trample"]});
    let forest = serde_json::json!({"oracle_id": FOREST, "name": "Test Forest", "layout": "normal", "type_line": "Basic Land — Forest", "oracle_text": "", "keywords": []});
    let island = serde_json::json!({"oracle_id": CARD, "name": "Test Island", "layout": "normal", "type_line": "Basic Land — Island", "oracle_text": "", "keywords": []});
    let pack = super::test_support::oracle_fixture_pack(&format!("{herald}\n{forest}\n{island}"));
    let card = |oracle: &str, zone| PuzzleCard {
        definition: pack.id_for_oracle(oracle).unwrap(),
        owner: PLAYER,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut engine = MagicEngine::new_puzzle(
        MatchId([0xcd; 16]),
        [0xcd; 32],
        pack.clone(),
        &PuzzleSetup {
            life: [20, 20],
            cards: vec![
                card(HERALD, ZoneKind::Battlefield),
                card(FOREST, ZoneKind::Library),
                card(CARD, ZoneKind::Library),
            ],
        },
    )
    .unwrap();
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let mut entry = None;
    for _ in 0..12 {
        if let Some(decision) = engine.pending_object_choice_decision() {
            entry = Some(decision);
            break;
        }
        driver.pass_holder(&mut engine);
    }
    let entry = entry.expect("entry trigger choice");
    driver.checkpoint(&engine);
    driver.commit(&mut engine, PLAYER, entry.cancel());
    assert_eq!(shuffles(&engine), 0);
    assert_recipient_roots(&engine);
    let source = object_in(&engine, None, ZoneKind::Battlefield, HERALD);
    driver.enter_attack_declaration(&mut engine);
    driver.commit(
        &mut engine,
        PLAYER,
        MagicCommand::DeclareAttackers {
            attackers: vec![source],
            defender: PlayerId(2),
            attacker_defenders: Vec::new(),
            bands: Vec::new(),
        },
    );
    let mut attack = None;
    for _ in 0..12 {
        if let Some(decision) = engine.pending_object_choice_decision() {
            attack = Some(decision);
            break;
        }
        driver.pass_holder(&mut engine);
    }
    let attack = attack.expect("attack trigger choice");
    driver.checkpoint(&engine);
    let outcome = driver.submit(
        &mut engine,
        PLAYER,
        attack.choose(attack.candidates[0]).unwrap(),
        String::new(),
    );
    assert!(
        matches!(outcome, MagicOutcome::SuspendedObjectChoice(_)),
        "{outcome:?}"
    );
    let selection = engine.pending_object_choice_decision().unwrap();
    let forest = object_in(&engine, Some(PLAYER), ZoneKind::Library, FOREST);
    assert!(selection.candidates.contains(&forest));
    assert_recipient_roots(&engine);
    driver.checkpoint(&engine);
    driver.commit(&mut engine, PLAYER, selection.choose(forest).unwrap());
    let forest = object_in(&engine, None, ZoneKind::Battlefield, FOREST);
    assert!(
        matches!(&engine.state.objects().get(forest).unwrap().role, crate::state::ObjectRole::Permanent(permanent) if permanent.tapped)
    );
    assert_eq!(shuffles(&engine), 1);
    assert_recipient_roots(&engine);
}

#[test]
fn basic_land_search_top_preserves_choice_and_reveal() {
    const DUAL: &str = "00000000-0000-4000-8000-00000000c004";
    let source = serde_json::json!({"oracle_id": SPELL, "name": "Top Land Searcher", "layout": "normal", "mana_cost": "{0}", "type_line": "Creature — Insect", "oracle_text": "When this creature enters, you may search your library for a basic land card, reveal it, then shuffle and put that card on top.", "power": "1", "toughness": "1", "keywords": []});
    let forest = serde_json::json!({"oracle_id": CARD, "name": "Test Forest", "layout": "normal", "mana_cost": "{0}", "type_line": "Basic Land — Forest", "oracle_text": "", "keywords": []});
    let dual = serde_json::json!({"oracle_id": DUAL, "name": "Test Dual", "layout": "normal", "mana_cost": "{0}", "type_line": "Land — Forest Island", "oracle_text": "{T}: Add {G}.", "keywords": []});
    let pack = super::test_support::oracle_fixture_pack(&format!("{source}\n{forest}\n{dual}"));
    for answer in 0..3 {
        let (mut engine, mut driver) = library_game(&pack, &[CARD, DUAL]);
        let prompt = cast_until_search(&mut engine, &mut driver);
        driver.checkpoint(&engine);
        if answer == 0 {
            driver.commit(&mut engine, PLAYER, prompt.decline());
            assert_eq!(shuffles(&engine), 0);
            assert_recipient_roots(&engine);
            continue;
        }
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
        let decision = engine.pending_object_choice_decision().unwrap();
        let forest = object_in(&engine, Some(PLAYER), ZoneKind::Library, CARD);
        let dual = object_in(&engine, Some(PLAYER), ZoneKind::Library, DUAL);
        assert_eq!(decision.candidates, vec![forest]);
        let rejected = driver.submit(
            &mut engine,
            PLAYER,
            MagicCommand::ChooseObject {
                decision_id: decision.id,
                decision_revision: decision.expected_revision,
                object: dual,
            },
            "nonbasic dual".to_owned(),
        );
        assert!(
            matches!(rejected, MagicOutcome::Rejected(_)),
            "{rejected:?}"
        );
        assert_eq!(engine.pending_object_choice_decision().unwrap(), decision);
        assert_recipient_roots(&engine);
        driver.checkpoint(&engine);
        let command = if answer == 1 {
            decision.cancel()
        } else {
            decision.choose(forest).unwrap()
        };
        driver.commit(&mut engine, PLAYER, command);
        assert_eq!(shuffles(&engine), 1);
        if answer == 2 {
            assert_eq!(
                engine
                    .objects_in(engine.location(ZoneKind::Library, Some(PLAYER)))
                    .last(),
                Some(&forest)
            );
            assert!(
                engine
                    .rules_query()
                    .object_knowledge(PlayerId(2), forest)
                    .contains(crate::state::KnowledgeMask::DEFINITION)
            );
        }
        assert_recipient_roots(&engine);
    }
}
