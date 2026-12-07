use super::shared_creature_type_objects;
use crate::state::{ObjectReference, ZoneKind};
use crate::{CardPack, MagicEngine, PuzzleCard, PuzzleSetup};
use std::collections::BTreeSet;
use vizier_core::{MatchId, PlayerId};

pub(super) fn shared_creature_type_relation_includes_matching_creatures_only() {
    let pack = CardPack::from_json_lines(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000009311","name":"Wizard Source","layout":"normal","type_line":"Creature — Wizard Shaman","power":"2","toughness":"2","oracle_text":""}
{"oracle_id":"00000000-0000-4000-8000-000000009312","name":"Shared Wizard","layout":"normal","type_line":"Creature — Wizard","power":"1","toughness":"1","oracle_text":""}
{"oracle_id":"00000000-0000-4000-8000-000000009313","name":"Unshared Goblin","layout":"normal","type_line":"Creature — Goblin","power":"1","toughness":"1","oracle_text":""}
{"oracle_id":"00000000-0000-4000-8000-000000009314","name":"Wizard Equipment","layout":"normal","type_line":"Artifact — Equipment Wizard","oracle_text":"{T}: Add {C}."}"#,
    )
    .unwrap();
    let card = |name| PuzzleCard {
        definition: pack.id_for_name(name).unwrap(),
        owner: PlayerId(1),
        zone: ZoneKind::Battlefield,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let engine = MagicEngine::new_puzzle(
        MatchId([211; 16]),
        [118; 32],
        pack.clone(),
        &PuzzleSetup {
            life: [20, 20],
            cards: vec![
                card("Wizard Source"),
                card("Shared Wizard"),
                card("Unshared Goblin"),
                card("Wizard Equipment"),
            ],
        },
    )
    .unwrap();
    let objects = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .to_vec();
    assert_eq!(
        shared_creature_type_objects(engine.rules_query(), &ObjectReference::Live(objects[0]),),
        Some(BTreeSet::from([objects[0], objects[1]]))
    );
}
