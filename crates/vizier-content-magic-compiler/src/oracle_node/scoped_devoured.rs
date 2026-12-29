//! The recorded entry count as the guard of a source's static ability.
use oracle_ir_grammar::model::{ir, mtg_types::CardType};
#[cfg(test)]
use vizier_rules::{Capability, IntegerComparison, Operation, QueryKind, ValueType};

use super::super::context::{AbilityOrigin, Lowered, Lowering, NodeCapability};
use super::{EffectCondition, Guard};
use vizier_content_magic::devour_count::positive_source_guard as program;

/// Only one unscoped, numeric creature-devour producer can account for the
/// slot. Other entry producers also use it, so a face with other mechanics or
/// replacement abilities is not enough evidence that the count is creatures.
pub(in super::super) fn creature_devour_face(abilities: &[ir::Ability]) -> bool {
    let mut count = 0;
    for ability in abilities {
        if creature_devour(ability) {
            count += 1;
        } else if !static_only(ability) {
            return false;
        }
    }
    count == 1
}

fn creature_devour(ability: &ir::Ability) -> bool {
    if let ir::Ability::WithPresentation { ability, .. } = ability {
        return creature_devour(ability);
    }
    matches!(ability, ir::Ability::Mechanic {
        mechanic: ir::Mechanic::Devour,
        cost: None,
        amount: Some(ir::Expr::Constant(amount)),
        filter: Some(filter),
    } if u32::try_from(*amount).is_ok()
        && matches!(filter, ir::ObjectFilter::CardType(CardType::Creature)))
}

fn static_only(ability: &ir::Ability) -> bool {
    match ability {
        ir::Ability::WithPresentation { ability, .. } => static_only(ability),
        ir::Ability::Static { .. } => true,
        ir::Ability::Conditional {
            then, otherwise, ..
        } => then.iter().chain(otherwise).all(static_only),
        ir::Ability::Scoped { .. }
        | ir::Ability::Keyword(_)
        | ir::Ability::Casting(_)
        | ir::Ability::Replacement { .. }
        | ir::Ability::Enchant { .. }
        | ir::Ability::Spell { .. }
        | ir::Ability::Activated { .. }
        | ir::Ability::Triggered { .. }
        | ir::Ability::CostBranch { .. }
        | ir::Ability::CostOptions { .. }
        | ir::Ability::Saga { .. }
        | ir::Ability::Class { .. }
        | ir::Ability::Named(_)
        | ir::Ability::Primitive { .. }
        | ir::Ability::OpeningHand { .. }
        | ir::Ability::CounterStages { .. }
        | ir::Ability::Backup { .. }
        | ir::Ability::DeckRule(_)
        | ir::Ability::Mechanic { .. }
        | ir::Ability::Gift { .. }
        | ir::Ability::Spree { .. }
        | ir::Ability::Prototype { .. }
        | ir::Ability::Visit { .. }
        | ir::Ability::DungeonRoom { .. }
        | ir::Ability::TriggerRule { .. }
        | ir::Ability::DraftRule(_)
        | ir::Ability::Companion(_)
        | ir::Ability::CommanderDeckRule(_)
        | ir::Ability::Offering(_)
        | ir::Ability::FlashIf(_)
        | ir::Ability::Craft { .. }
        | ir::Ability::Mystery { .. }
        | ir::Ability::ProtectionExcept { .. }
        | ir::Ability::DamageCantBePrevented { .. }
        | ir::Ability::CantEnter { .. }
        | ir::Ability::AttackCap { .. }
        | ir::Ability::AsEvent { .. }
        | ir::Ability::BeforeGame { .. }
        | ir::Ability::Modified { .. }
        | ir::Ability::Tiered { .. }
        | ir::Ability::PayToIgnore { .. }
        | ir::Ability::CountsAsNamed { .. }
        | ir::Ability::WhileOnTopOfLibrary(_)
        | ir::Ability::KickedHas { .. }
        | ir::Ability::StartingHandSize(_)
        | ir::Ability::VillainousChoiceTwice(_)
        | ir::Ability::ExilesSearchedCards { .. }
        | ir::Ability::Unique(_)
        | ir::Ability::Triggers(_)
        | ir::Ability::StartingLife(_)
        | ir::Ability::LimitedReplacement { .. }
        | ir::Ability::StartingPlayerChooser(_)
        | ir::Ability::DeckOnlyCards { .. }
        | ir::Ability::LandPlayCost { .. } => false,
    }
}

pub(super) fn source_condition(condition: &ir::Condition) -> bool {
    matches!(
        condition,
        ir::Condition::ObjectMatches {
            object: ir::ObjectRef::Source,
            filter: ir::ObjectFilter::State(ir::ObjectState::DevouredACreature),
        }
    )
}

/// No source-derived face fact is valid in a quoted ability of a recipient.
pub(super) fn guard(lowering: &mut Lowering, condition: &ir::Condition) -> Lowered<Guard> {
    if lowering.origin != AbilityOrigin::Printed
        || !lowering
            .printed_face
            .as_ref()
            .is_some_and(|face| face.entry.creature_devour)
    {
        return Err(lowering.refuse(
            "Condition",
            condition,
            NodeCapability::Engine(
                "creature devour record requires a sole creature devour entry producer",
            ),
        ));
    }
    let program = program();
    if !vizier_content_magic::guards_static_ability(&program) {
        return Err(lowering.refuse(
            "Condition",
            condition,
            NodeCapability::Engine("static guard reading the source devour record"),
        ));
    }
    Ok(Guard::Condition(EffectCondition::Program(Box::new(
        program,
    ))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn ability(value: serde_json::Value) -> ir::Ability {
        serde_json::from_value(value).unwrap()
    }

    fn devour(filter: &str, amount: i64) -> ir::Ability {
        ability(json!({"kind":"Mechanic", "args":{
            "mechanic":"Devour", "cost":null,
            "amount":{"kind":"Constant","args":amount},
            "filter":{"kind":"CardType","args":filter}
        }}))
    }

    fn condition(object: &str, state: &str) -> ir::Condition {
        serde_json::from_value(json!({"kind":"ObjectMatches","args":{
            "object":{"kind":object}, "filter":{"kind":"State","args":state}
        }}))
        .unwrap()
    }

    #[test]
    fn source_and_entry_producer_are_exact() {
        let exact = condition("Source", "DevouredACreature");
        assert!(source_condition(&exact));
        assert!(!source_condition(&condition(
            "Candidate",
            "DevouredACreature"
        )));
        assert!(!source_condition(&condition("Source", "BlockedThisTurn")));
        assert!(creature_devour_face(&[devour("Creature", 1)]));
        assert!(creature_devour_face(&[devour("Creature", 0)]));
        assert!(!creature_devour_face(&[]));
        assert!(!creature_devour_face(&[devour("Artifact", 1)]));
        assert!(!creature_devour_face(&[devour("Creature", -1)]));
        assert!(!creature_devour_face(&[
            devour("Creature", 1),
            devour("Creature", 1)
        ]));
        assert!(!creature_devour_face(&[
            devour("Creature", 1),
            devour("Artifact", 1)
        ]));
    }

    #[test]
    fn missing_or_granted_source_facts_are_refused() {
        use super::super::super::context::{EntryTakes, PrintedFace};
        let condition = condition("Source", "DevouredACreature");
        let mut lowering = Lowering::default();
        assert!(guard(&mut lowering, &condition).is_err());
        lowering.printed_face = Some(PrintedFace {
            name: "Probe".to_owned(),
            modal_spell: false,
            optional_cost: None,
            card_types: vec![CardType::Creature],
            reveals_top: false,
            entry: EntryTakes {
                creature_devour: true,
                ..EntryTakes::default()
            },
        });
        for origin in [
            AbilityOrigin::Granted,
            AbilityOrigin::Recipient,
            AbilityOrigin::Emblem,
        ] {
            lowering.origin = origin;
            assert!(guard(&mut lowering, &condition).is_err());
        }
    }

    #[test]
    fn record_guard_reads_source_slot_and_compares_positive() {
        let program = program();
        assert_eq!(
            program
                .parameters
                .iter()
                .map(|p| p.value_type)
                .collect::<Vec<_>>(),
            [ValueType::Object, ValueType::Player]
        );
        assert!(
            program
                .required_capabilities
                .contains(&Capability::StateQuery)
        );
        assert!(matches!(program.operations.as_slice(), [
            Operation::ConstInt { out: slot, value },
            Operation::ConstInt { out: zero, value: 0 },
            Operation::Query { out: amount, kind: QueryKind::ObjectStoredInteger, inputs },
            Operation::CompareInt { out: positive, left, right, comparison: IntegerComparison::GreaterThan },
            Operation::If { condition, then_operations, else_operations },
            Operation::Return,
        ] if *value == i64::from(vizier_content_magic::devour_count::SLOT)
            && inputs.as_slice() == [program.parameters[0], *slot, *zero]
            && left == amount && right == zero && condition == positive
            && then_operations.is_empty()
            && matches!(else_operations.as_slice(), [Operation::Fail { .. }])));
    }

    #[test]
    fn printed_hellkite_hatchling_preserves_guarded_keywords() {
        let card: crate::CardSource = serde_json::from_value(json!({
            "oracle_id":"17b1094f-be67-465c-a91e-4010113bb352", "name":"Hellkite Hatchling",
            "layout":"normal", "mana_cost":"{2}{R}{G}", "type_line":"Creature — Dragon",
            "oracle_text":"Devour 1 (As this creature enters, you may sacrifice any number of creatures. It enters with that many +1/+1 counters on it.)\nThis creature has flying and trample if it devoured a creature.",
            "power":"2", "toughness":"2", "keywords":["Devour"]
        })).unwrap();
        let rules = crate::default_ruleset().unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let (path, result) = compiler.compile_with_path(&card, &rules);
        assert_eq!(path, super::super::super::CompilePath::Node, "{result:?}");
        let definition = result.unwrap();
        let ability = definition
            .abilities
            .iter()
            .find(|a| matches!(&a.static_condition, Some(EffectCondition::Program(_))))
            .unwrap();
        assert_eq!(
            ability.static_condition,
            Some(EffectCondition::Program(Box::new(program())))
        );
        assert_eq!(
            ability.static_selector.as_ref().unwrap().object_relation,
            crate::StaticObjectRelation::Source
        );
        assert_eq!(
            ability.keywords,
            [
                crate::GrantedKeyword::Flying,
                crate::GrantedKeyword::Trample
            ]
        );
        crate::draft_evidence(std::slice::from_ref(&definition)).unwrap();
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&definition)).unwrap();
        let catalog = crate::build_catalog(vec![definition], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}
