//! The v248 static player rule has no subtype word. It references the
//! choice made by the entering object (rule 607.2d).
use super::*;
use crate::oracle_node::replacement::EntryChoice;
use vizier_rules::{EntryValueKind, ValueType};

#[test]
fn chosen_creature_type_requires_an_entry_choice_and_live_permission() {
    let rule: ir::PlayerRule = serde_json::from_value(serde_json::json!({
        "PlayPermission": {
            "action": "CastSpell",
            "cards": {"kind": "Take", "args": {
                "count": {"kind": "Constant", "args": 1},
                "from": "Top",
                "objects": {"kind": "Zone", "args": {
                    "filter": {"kind": "Any"},
                    "kind": "Card",
                    "scope": {"Players": {
                        "players": {"kind": "One", "args": {"kind": "Affected"}},
                        "zone": "Library"
                    }}
                }}
            }},
            "cast_effects": null,
            "counter_payment": null,
            "filter": {"kind": "AllOf", "args": [
                {"kind": "CardType", "args": "Creature"},
                {"kind": "Chosen", "args": "CreatureType"}
            ]},
            "origins": ["Library"],
            "terms": null
        }
    }))
    .unwrap();
    let mut context = Lowering::default();
    assert!(lower(&mut context, &rule, ScopeKind::Controller).is_err());
    let mut context = Lowering::default();
    context.entry_value = Some(EntryChoice::Single(EntryValueKind::CreatureType));
    let permission = lower(&mut context, &rule, ScopeKind::Controller).unwrap();
    let program = &permission.program;
    assert!(
        matches!(program.parameters.as_slice(), [source] if source.value_type == ValueType::Object)
    );
    let rows = decode_static_play_permissions(program).unwrap();
    let [row] = rows.as_slice() else {
        panic!("one static permission")
    };
    assert!(row.binds_source);
    assert_eq!(row.permission.zone, PlayZone::LibraryTop);
    assert_eq!(row.permission.actions, PlayActions::Spells);
    assert_eq!(row.permission.terms, PlayTerms::NORMAL);
    assert_eq!(row.words.iter().count(), 0);
    let Some(ObjectPredicate::All(conditions)) = row.predicate else {
        panic!("the creature requirement must survive")
    };
    assert!(conditions.contains(&ObjectPredicate::CardTypes(
        PermanentType::Creature.runtime_bit()
    )));
    assert!(conditions.contains(&ObjectPredicate::ChosenBySource {
        source: 0,
        kind: EntryValueKind::CreatureType,
    }));
    assert!(lower(&mut context, &rule, ScopeKind::Timed).is_err());
}
