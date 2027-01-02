//! CR 716.2a. A level bar supplies a sorcery-speed activation and
//! grants ordinary abilities from the named level onward.

use super::bindings::{Bindings, Scope};
use super::context::{Lowered, Lowering, NodeCapability};
use super::frame::{self, NodeAbility, NodeActivated, NodeBody};
use super::group::{self, GroupKind, NodeGroup, PartRole};
use super::{activation, operation};
use crate::gather::Gather as _;
use oracle_ir_grammar::model::ir;
use vizier_rules::{ActionKind, IntegerComparison, ProgramKind};

pub(super) fn lower(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    levels: &[ir::ClassLevel],
) -> Lowered<NodeAbility> {
    if lowering.class_level.is_some() || levels.len() != 2 {
        return Err(lowering.refuse("Ability", ability, NodeCapability::Slot("two Class bars")));
    }
    let mut next = 2;
    let levels = lowering.each("levels", levels, |lowering, bar| {
        let level = next;
        next += 1;
        let activation = lowering.field("cost", |lowering| upgrade(lowering, &bar.cost, level));
        if bar.abilities.is_empty() {
            return Err(lowering.refuse(
                "Ability",
                ability,
                NodeCapability::Slot("empty Class bar"),
            ));
        }
        lowering.class_level = Some(level);
        let granted = lowering.each("abilities", &bar.abilities, |lowering, child| {
            let node = frame::lower_ability(lowering, child)?;
            // A rule with a condition of its own keeps it beside the level.
            let node = match node {
                NodeAbility::Group(group)
                    if group.kind == GroupKind::Conditional
                        && group.parts.iter().all(|part| {
                            part.role == PartRole::Printed
                                && matches!(part.ability, NodeAbility::Static(_))
                        }) =>
                {
                    return Ok(group
                        .parts
                        .into_iter()
                        .map(|mut part| {
                            part.role = PartRole::ClassLevel(level);
                            part
                        })
                        .collect::<Vec<_>>());
                }
                node @ (NodeAbility::Group(_)
                | NodeAbility::Spell(_)
                | NodeAbility::Activated(_)
                | NodeAbility::Triggered(_)
                | NodeAbility::Keyword(_)
                | NodeAbility::Prototype
                | NodeAbility::DeckRule(_)
                | NodeAbility::Enchant(_)
                | NodeAbility::Static(_)
                | NodeAbility::Replacement(_)) => node,
            };
            // A level bar prints each rule of the level on its own line,
            // so the rules of one sentence node stay separate abilities.
            let nodes = match node {
                NodeAbility::Group(group)
                    if matches!(group.kind, GroupKind::PlayerRules { .. }) =>
                {
                    group.parts.into_iter().map(|part| part.ability).gather()
                }
                node @ (NodeAbility::Group(_)
                | NodeAbility::Spell(_)
                | NodeAbility::Activated(_)
                | NodeAbility::Triggered(_)
                | NodeAbility::Keyword(_)
                | NodeAbility::Prototype
                | NodeAbility::DeckRule(_)
                | NodeAbility::Enchant(_)
                | NodeAbility::Static(_)
                | NodeAbility::Replacement(_)) => vec![node],
            };
            nodes
                .into_iter()
                .map(|node| {
                    let activated = matches!(
                        &node,
                        NodeAbility::Activated(activated)
                            if activated.keyword.is_none() && !activated.equip
                    );
                    if !activated
                        && !matches!(&node, NodeAbility::Triggered(_) | NodeAbility::Static(_))
                    {
                        return Err(lowering.refuse(
                            "Ability",
                            child,
                            NodeCapability::Engine("Class level with another kind of ability"),
                        ));
                    }
                    Ok(group::part(node, PartRole::ClassLevel(level)))
                })
                .collect::<Lowered<Vec<_>>>()
        });
        lowering.class_level = None;
        Ok(std::iter::once(group::part(activation?, PartRole::Printed))
            .chain(granted?.into_iter().flatten()))
    })?;
    Ok(NodeAbility::Group(Box::new(NodeGroup {
        kind: GroupKind::Class,
        keyword: "",
        listed: false,
        parts: levels.into_iter().flatten().gather(),
        declaration: None,
        catalog: None,
    })))
}

fn upgrade(lowering: &mut Lowering, cost: &ir::Cost, level: u32) -> Lowered<NodeAbility> {
    if !matches!(cost.parts.as_slice(), [ir::CostPart::Mana(symbols)] if !symbols.is_empty()) {
        return Err(lowering.refuse("Cost", cost, NodeCapability::Slot("Class level mana cost")));
    }
    let mut activation = activation::lower_cost(lowering, cost)?;
    activation.timing = crate::ActivationTiming::Sorcery;
    activation.conditions.push(crate::ActivationCondition {
        value: crate::ActivationConditionValue::SourceClassLevel,
        comparison: IntegerComparison::Equal,
        operand: i64::from(level - 1),
    });
    let mut scope = Scope {
        bindings: Bindings::with_source(),
        ..Scope::default()
    };
    let source = scope.source().expect("Class activation binds its source");
    let value = scope.emitter.constant(i64::from(level));
    operation::apply(
        &mut scope,
        ActionKind::AdvanceClassLevel,
        vec![source, value],
        1,
    );
    Ok(NodeAbility::Activated(NodeActivated {
        activation,
        body: NodeBody::from_program(scope.emitter.finish(ProgramKind::Resolution)),
        mana_ability: false,
        keyword: None,
        equip: false,
    }))
}

#[cfg(test)]
mod tests {
    use crate::oracle_node::CompilePath;
    use crate::{ActivationConditionValue, ActivationTiming, TriggerEventKind};
    use vizier_rules::{ActionKind, IntegerComparison, Operation};

    #[test]
    fn class_bars_check_the_prior_level_and_gate_only_their_children() {
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let text = "You have no maximum hand size.\n{2}{U}: Level 2\nWhen this Class becomes level 2, draw two cards.\n{4}{U}: Level 3\nYou have no maximum hand size.";
        let source = |text: &str| {
            serde_json::from_value(serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-00000000a716",
            "name":"Classroom", "layout":"class", "mana_cost":"{U}", "type_line":"Enchantment — Class",
            "oracle_text":text,
        })).unwrap()
        };
        let (path, card) = compiler.compile_with_path(&source(text), &rules);
        assert_eq!(path, CompilePath::Node, "{card:?}");
        let card = card.unwrap();
        assert_eq!(
            card.abilities
                .iter()
                .map(|a| a.class_level)
                .collect::<Vec<_>>(),
            [None, None, Some(2), None, Some(3)]
        );
        for (pos, level) in [(1, 2), (3, 3)] {
            let ability = &card.abilities[pos];
            assert!(ability.spec.effects.is_empty());
            let activation = ability.spec.activation.as_ref().unwrap();
            assert_eq!(activation.timing, ActivationTiming::Sorcery);
            assert_eq!(activation.conditions.len(), 1);
            let condition = &activation.conditions[0];
            assert_eq!(condition.value, ActivationConditionValue::SourceClassLevel);
            assert_eq!(condition.comparison, IntegerComparison::Equal);
            assert_eq!(condition.operand, level - 1);
            assert!(ability.program.operations.iter().any(|op| matches!(
                op,
                Operation::ApplyAction {
                    kind: ActionKind::AdvanceClassLevel,
                    ..
                }
            )));
        }
        assert_eq!(
            card.abilities[2].spec.trigger.as_ref().unwrap().event,
            TriggerEventKind::ClassLevel(2)
        );
        for (row, ability) in text.lines().zip(&card.abilities) {
            assert_eq!(row, ability.source);
        }
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        for bad in [
            text.replace("Level 2", "Level 3"),
            text.replace("becomes level 2", "becomes level 3"),
        ] {
            let (path, result) = compiler.compile_with_path(&source(&bad), &rules);
            assert!(path != CompilePath::Node || result.is_err(), "{bad}");
        }
    }
}
