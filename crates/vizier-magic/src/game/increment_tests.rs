//! The cast's captured payment is immutable while source characteristics are re-read.
use super::test_support::{CARDS, setup_battlefield_with_pack};
use crate::state::{ObjectReference, TypedValue};
use vizier_core::{MatchId, PlayerId};

pub(crate) fn condition_binds_actual_payment_and_uses_strict_or() {
    const SOURCE: &str = "00000000-0000-4000-8000-00000000e191";
    for (power, toughness, paid, expected) in [
        (2, 4, 3, true),
        (4, 2, 3, true),
        (2, 2, 3, true),
        (3, 3, 3, false),
        (4, 5, 3, false),
        (0, 3, 1, true),
        (0, 3, 0, false),
        (-1, 3, 0, true),
    ] {
        let cards = format!(
            "{CARDS}\n{}",
            serde_json::json!({
                "oracle_id": SOURCE, "name": "Generic Incrementing Subject", "layout": "normal",
                "mana_cost": "{0}", "type_line": "Creature", "oracle_text": "Increment",
                "keywords": ["Increment"], "power": power.to_string(), "toughness": toughness.to_string()
            })
        );
        let pack = crate::CardPack::from_json_lines(&cards).unwrap();
        let (engine, _, _, objects, _) =
            setup_battlefield_with_pack(MatchId([191; 16]), pack, &[SOURCE], &[]);
        let query = engine.rules_query();
        let source = ObjectReference::Live(objects[0]);
        let ability = &engine.pack.trigger_definitions_for_face(
            engine.card_definition(objects[0]).unwrap(),
            None,
            vizier_content_magic::TriggerEventKind::SpellCast,
        )[0];
        assert_eq!(
            super::trigger_condition::boundary_holds_with_captures(
                query,
                &source,
                PlayerId(1),
                ability,
                &[
                    TypedValue::Object(source.clone()),
                    TypedValue::Integer(paid.into())
                ]
            )
            .unwrap(),
            expected,
            "{power}/{toughness}, paid {paid}"
        );
        assert!(
            super::trigger_condition::boundary_holds_with_captures(
                query,
                &source,
                PlayerId(1),
                ability,
                &[]
            )
            .is_err()
        );
    }
}
