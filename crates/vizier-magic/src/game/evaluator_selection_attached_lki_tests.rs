use super::selection::evaluate_objects_sharing_attached_creature_type;
use super::*;
use crate::CardPack;
use crate::game::{MagicEngine, PuzzleCard, PuzzleSetup};
use crate::state::{ObjectReference, ObjectRole, RegionPlacement, ZoneChangeRequest, ZoneKind};
use std::sync::Arc;
use vizier_core::{MatchId, PlayerId};
use vizier_rules::{ObjectRelationKind, Register, SelectorKind, ValueType};

const AURA: &str = "00000000-0000-4000-8000-000000000941";
const HOST: &str = "00000000-0000-4000-8000-000000000942";
const SHARED: &str = "00000000-0000-4000-8000-000000000943";
const OTHER: &str = "00000000-0000-4000-8000-000000000944";

pub(in crate::game) fn attached_type_selection_uses_the_sacrificed_aura_last_known_attachment() {
    let sources = [
        serde_json::json!({
            "oracle_id": AURA,
            "name": "Generic Shared Type Aura",
            "layout": "normal",
            "mana_cost": "{0}",
            "type_line": "Enchantment — Aura",
            "keywords": ["Enchant"],
            "oracle_text": "Enchant creature\nEnchanted creature gets +1/+1."
        }),
        serde_json::json!({
            "oracle_id": HOST,
            "name": "Generic Elf Warrior",
            "layout": "normal",
            "mana_cost": "{0}",
            "type_line": "Creature — Elf Warrior",
            "power": "2",
            "toughness": "2"
        }),
        serde_json::json!({
            "oracle_id": SHARED,
            "name": "Generic Elf Rogue",
            "layout": "normal",
            "mana_cost": "{0}",
            "type_line": "Creature — Elf Rogue",
            "power": "2",
            "toughness": "2"
        }),
        serde_json::json!({
            "oracle_id": OTHER,
            "name": "Generic Goblin",
            "layout": "normal",
            "mana_cost": "{0}",
            "type_line": "Creature — Goblin",
            "power": "2",
            "toughness": "2"
        }),
    ];
    let pack = CardPack::from_json_lines(
        &sources
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n"),
    )
    .expect("card pack");
    let setup = PuzzleSetup {
        life: [20, 20],
        cards: [
            (HOST, 1, None),
            (SHARED, 2, None),
            (OTHER, 2, None),
            (AURA, 1, Some(0)),
        ]
        .into_iter()
        .map(|(oracle, owner, attached_to)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).expect("definition"),
            owner: PlayerId(owner),
            zone: ZoneKind::Battlefield,
            tapped: false,
            plus_one_counters: 0,
            attached_to,
        })
        .collect(),
    };
    let mut engine =
        MagicEngine::new_puzzle(MatchId([94; 16]), [95; 32], pack, &setup).expect("puzzle engine");
    let host = crate::game::test_support::object_in(&engine, None, ZoneKind::Battlefield, HOST);
    let shared = crate::game::test_support::object_in(&engine, None, ZoneKind::Battlefield, SHARED);
    let other = crate::game::test_support::object_in(&engine, None, ZoneKind::Battlefield, OTHER);
    let aura = crate::game::test_support::object_in(&engine, None, ZoneKind::Battlefield, AURA);
    let departure = engine
        .zone_batch(&[ZoneChangeRequest::move_to(
            aura,
            engine.state.active_game_id(),
            engine.location(ZoneKind::Graveyard, Some(PlayerId(1))),
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )])
        .expect("Aura departure");
    let last_known = Arc::make_mut(&mut engine.state.last_known)
        .insert(departure.transitions[0].last_known.clone())
        .expect("last-known Aura");
    let query = engine.rules_query();
    // The predicate compares the snapshot's object identity, not the
    // distinct successor allocated for its zone change.
    let source = ObjectReference::LastKnown(last_known);
    let successor = ObjectReference::Live(departure.transitions[0].successors[0].object.id);
    let not_source =
        vizier_rules::ObjectPredicate::Not(Box::new(vizier_rules::ObjectPredicate::SameObject(0)));
    assert_eq!(
        predicate_holds(
            &query,
            &ObjectReference::Live(aura),
            &not_source,
            &[PredicateInput::Object(&source)],
            &[]
        ),
        Ok(false)
    );
    assert_eq!(
        predicate_holds(
            &query,
            &successor,
            &not_source,
            &[PredicateInput::Object(&source)],
            &[]
        ),
        Ok(true)
    );
    assert_eq!(
        RuntimeQueries::related_objects(
            &query,
            &ObjectReference::LastKnown(last_known),
            ObjectRelationKind::Attachment,
        ),
        Some(vec![ObjectReference::Live(host)]),
    );
    let registers = RegisterFile {
        values: vec![
            Some(RuntimeValue::ObjectSet(vec![
                ObjectReference::Live(host),
                ObjectReference::Live(shared),
                ObjectReference::Live(other),
            ])),
            Some(RuntimeValue::Object(ObjectReference::LastKnown(last_known))),
        ],
    };
    let selected = evaluate_objects_sharing_attached_creature_type(
        &query,
        SelectorKind::ObjectsInSetSharingCreatureTypeWithAttachedObject,
        Register::new(0, ValueType::ObjectSet),
        Register::new(1, ValueType::Object),
        vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        &registers,
    )
    .expect("shared type selection");
    let RuntimeValue::ObjectSet(selected) = selected else {
        panic!("object set selection result");
    };
    assert_eq!(
        selected,
        vec![ObjectReference::Live(host), ObjectReference::Live(shared)]
    );
    // The named host remains in the union independently of membership in the
    // candidate creature set, as when it has lost the creature card type.
    let candidates_without_host = RegisterFile {
        values: vec![
            Some(RuntimeValue::ObjectSet(vec![
                ObjectReference::Live(shared),
                ObjectReference::Live(other),
            ])),
            Some(RuntimeValue::Object(ObjectReference::LastKnown(last_known))),
        ],
    };
    assert_eq!(
        evaluate_objects_sharing_attached_creature_type(
            &query,
            SelectorKind::ObjectsInSetSharingCreatureTypeWithAttachedObject,
            Register::new(0, ValueType::ObjectSet),
            Register::new(1, ValueType::Object),
            vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            &candidates_without_host,
        ),
        Ok(RuntimeValue::ObjectSet(vec![
            ObjectReference::Live(shared),
            ObjectReference::Live(host)
        ])),
    );
}
