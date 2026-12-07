//! Runtime binding must keep the observed incarnation distinct from the source.
use super::test_support::{CARDS, setup_battlefield_with_pack};
use crate::state::{ObjectReference, TypedValue};
use vizier_core::{MatchId, PlayerId};

const SOURCE: &str = "00000000-0000-4000-8000-00000000e100";
const ENTRANT: &str = "00000000-0000-4000-8000-00000000e101";

pub(crate) fn comparison_binds_the_captured_creature_and_uses_strict_or() {
    for (power, toughness, expected) in [
        (3, 1, true),
        (1, 4, true),
        (3, 4, true),
        (2, 3, false),
        (1, 2, false),
    ] {
        let cards = format!(
            "{CARDS}\n{}\n{}",
            serde_json::json!({
                "oracle_id": SOURCE, "name": "Generic Evolving Subject", "layout": "normal",
                "mana_cost": "{0}", "type_line": "Creature", "oracle_text": "Evolve",
                "keywords": ["Evolve"], "power": "2", "toughness": "3"
            }),
            serde_json::json!({
                "oracle_id": ENTRANT, "name": "Generic Observed Creature", "layout": "normal",
                "mana_cost": "{0}", "type_line": "Creature", "oracle_text": "",
                "power": power.to_string(), "toughness": toughness.to_string()
            })
        );
        let pack = crate::CardPack::from_json_lines(&cards).unwrap();
        let (engine, _, _, objects, _) =
            setup_battlefield_with_pack(MatchId([100; 16]), pack, &[SOURCE, ENTRANT], &[]);
        let query = engine.rules_query();
        let ability = &engine.pack.trigger_definitions_for_face(
            engine.card_definition(objects[0]).unwrap(),
            None,
            vizier_content_magic::TriggerEventKind::ZoneChange,
        )[0];
        assert_eq!(
            super::trigger_condition::boundary_holds_with_captures(
                query,
                &ObjectReference::Live(objects[0]),
                PlayerId(1),
                ability,
                &[TypedValue::Object(ObjectReference::Live(objects[1]))],
            )
            .unwrap(),
            expected
        );
        assert!(
            !super::trigger_condition::boundary_holds_with_captures(
                query,
                &ObjectReference::Live(objects[0]),
                PlayerId(1),
                ability,
                &[TypedValue::Object(ObjectReference::Live(objects[0]))],
            )
            .unwrap()
        );
        assert!(
            super::trigger_condition::boundary_holds_with_captures(
                query,
                &ObjectReference::Live(objects[0]),
                PlayerId(1),
                ability,
                &[],
            )
            .is_err()
        );
    }
}
