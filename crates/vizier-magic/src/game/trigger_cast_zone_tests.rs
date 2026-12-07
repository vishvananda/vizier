//! Cast-source discovery respects the ability's declared active zones.
use crate::game::MagicCommand;
use crate::game::test_support::{Driver, engine_with_card_source_and_opening, object_in};
use crate::state::ZoneKind;
use vizier_core::{MatchId, PlayerId};

pub(in crate::game::triggers) fn cast_sources_require_stack_active_abilities() {
    for (text, expected_stack) in [
        ("Extort", 1),
        ("Prowess", 1),
        (
            "When you cast this spell, counter it unless you sacrifice a creature.",
            2,
        ),
    ] {
        let source = serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-0000000e0103",
            "name":"Generic Cast Zone Subject", "layout":"normal", "mana_cost":"{0}",
            "type_line":"Creature", "power":"2", "toughness":"3", "oracle_text":text,
        })
        .to_string();
        let mut engine = engine_with_card_source_and_opening(
            MatchId([103; 16]),
            &source,
            &["00000000-0000-4000-8000-0000000e0103"],
            &["00000000-0000-4000-8000-0000000e0103"],
            1,
        );
        let object = object_in(
            &engine,
            Some(PlayerId(1)),
            ZoneKind::Hand,
            "00000000-0000-4000-8000-0000000e0103",
        );
        let mut driver = Driver::new();
        driver.commit(&mut engine, PlayerId(1), MagicCommand::CastSpell { object });
        assert_eq!(engine.stack_objects().len(), expected_stack, "{text}");
        assert!(engine.pending_trigger_order_decision().is_none());
    }
}
