//! A static rule that gives spells a cascade or a storm links the triggered
//! ability of that keyword to itself (rules 611.3, 702.40b and 702.85c). The
//! engine collects one instance for each grant as a spell is cast.

#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{Operation, Program, SpellAbility, SpellChange};

use super::context::{Lowered, Lowering, NodeCapability};
use super::frame::NodeAbility;
use super::group::{self, PartRole};
use super::next_spell;

const TYPE: &str = "Ability";

/// The keywords whose triggers the rule of `program` gives to spells.
fn keywords(program: &Program) -> Vec<ir::Mechanic> {
    let mut keywords = Vec::new();
    for operation in &program.operations {
        let Operation::ChangeSpell { changes, .. } = operation else {
            continue;
        };
        for change in changes {
            let keyword = match change {
                SpellChange::GrantAbility(SpellAbility::Cascade) => ir::Mechanic::Cascade,
                SpellChange::GrantAbility(SpellAbility::Storm) => ir::Mechanic::Storm,
                SpellChange::GrantAbility(
                    SpellAbility::Convoke
                    | SpellAbility::Improvise
                    | SpellAbility::Undaunted
                    | SpellAbility::Affinity(_)
                    | SpellAbility::Delve,
                )
                | SpellChange::CantBeCountered
                | SpellChange::ReduceGeneric(_)
                | SpellChange::IncreaseGeneric(_)
                | SpellChange::ReduceGenericRead
                | SpellChange::EntersWithCounters { .. }
                | SpellChange::AsThoughFlash
                | SpellChange::EntersTapped
                | SpellChange::KeywordCost { .. } => continue,
            };
            if !keywords.contains(&keyword) {
                keywords.push(keyword);
            }
        }
    }
    keywords
}

/// `lowered` with the triggered ability that its spell rule gives, when it
/// gives one. `printed` is the static ability that states the rule.
pub(super) fn link(
    lowering: &mut Lowering,
    printed: &ir::Ability,
    lowered: Lowered<NodeAbility>,
) -> Lowered<NodeAbility> {
    let lowered = lowered?;
    let NodeAbility::Static(node) = &lowered else {
        // Only a rule that stands alone can hold the link.
        if let NodeAbility::Group(group) = &lowered
            && group.parts.iter().any(|part| {
                matches!(&part.ability, NodeAbility::Static(node) if !keywords(&node.program).is_empty())
            })
        {
            return Err(lowering.refuse(
                TYPE,
                printed,
                NodeCapability::Engine("trigger given to spells beside another rule"),
            ));
        }
        return Ok(lowered);
    };
    let mechanic = match keywords(&node.program).as_slice() {
        [] => return Ok(lowered),
        [mechanic] => *mechanic,
        [_, _, ..] => {
            return Err(lowering.refuse(
                TYPE,
                printed,
                NodeCapability::Engine("rule that gives spells two kinds of trigger"),
            ));
        }
    };
    let granted = ir::Ability::Mechanic {
        mechanic,
        cost: None,
        amount: None,
        filter: None,
    };
    let child = lowering.field("changes", |lowering| {
        next_spell::linked_trigger(lowering, &granted)
    })?;
    Ok(group::printed_parts(vec![
        group::part(lowered, PartRole::Printed),
        child,
    ]))
}
