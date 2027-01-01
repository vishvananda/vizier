//! A static rule that gives spells a cascade, a storm, a replicate, a
//! demonstrate, a ripple or a rebound links the triggered ability of that
//! keyword to itself (rules 611.3, 702.40b, 702.60a, 702.85c, 702.88a and
//! 702.144a). The engine collects one instance for each grant as a spell is
//! cast; it reads a rebound as the spell resolves.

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
                SpellChange::GrantAbility(SpellAbility::Replicate) => ir::Mechanic::Replicate,
                SpellChange::GrantAbility(SpellAbility::Demonstrate) => ir::Mechanic::Demonstrate,
                SpellChange::GrantAbility(SpellAbility::Ripple) => ir::Mechanic::Ripple,
                SpellChange::GrantAbility(SpellAbility::Rebound) => ir::Mechanic::Rebound,
                SpellChange::GrantAbility(SpellAbility::Casualty(_)) => ir::Mechanic::Casualty,
                SpellChange::GrantAbility(
                    SpellAbility::Convoke
                    | SpellAbility::Improvise
                    | SpellAbility::Undaunted
                    | SpellAbility::Affinity(_)
                    | SpellAbility::Delve
                    | SpellAbility::Prowl(_)
                    | SpellAbility::Freerunning(_)
                    | SpellAbility::Emerge,
                )
                | SpellChange::CantBeCountered
                | SpellChange::CantBeCounteredBySpells { .. }
                | SpellChange::ReduceGeneric(_)
                | SpellChange::IncreaseGeneric(_)
                | SpellChange::ReduceGenericRead
                | SpellChange::EntersWithCountersRead { .. }
                | SpellChange::EntersWithCounters { .. }
                | SpellChange::AsThoughFlash
                | SpellChange::OfferLifeByManaValue
                | SpellChange::EntersTapped
                | SpellChange::KeywordCost { .. }
                | SpellChange::ResolvesInstead(_) => continue,
            };
            if !keywords.contains(&keyword) {
                keywords.push(keyword);
            }
        }
    }
    keywords
}

/// The bounded standing cascade grant is admitted only with the turn guard.
/// Decoding also validates the read-only operand program and its register.
pub(super) fn counted_cascade(program: &Program) -> bool {
    use vizier_content_magic::{RuleOperand, StaticRestriction};
    use vizier_rules::{CastOrigin, ProhibitedPlayers, SpellFrequency, StandingSpan};

    matches!(
        crate::decode_static_restriction(program),
        Ok(StaticRestriction::SpellRule {
            rule,
            changes,
            predicate: Some(predicate),
            words,
            bound: Some(RuleOperand::Counted { .. }),
        }) if rule.players == ProhibitedPlayers::Controller
            && rule.frequency == SpellFrequency::Every
            && rule.origin == Some(CastOrigin::Hand)
            && rule.span == StandingSpan::Static
            && words.is_empty()
            && vizier_content_magic::counted_cascade_predicate_is_supported(&predicate, &changes)
    )
}

/// The power of the casualty that the rule of `program` gives, when it gives
/// one power.
fn casualty_power(program: &Program) -> Option<u16> {
    let mut powers = program
        .operations
        .iter()
        .filter_map(|operation| {
            if let Operation::ChangeSpell { changes, .. } = operation {
                Some(changes)
            } else {
                None
            }
        })
        .flatten()
        .filter_map(|change| {
            if let SpellChange::GrantAbility(SpellAbility::Casualty(power)) = change {
                Some(*power)
            } else {
                None
            }
        });
    let power = powers.next()?;
    powers.all(|other| other == power).then_some(power)
}

/// The cost of the replicate that the static ability states.
fn replicate_cost(printed: &ir::Ability) -> Option<&ir::Cost> {
    let ir::Ability::Static { changes, .. } = printed else {
        return None;
    };
    changes.iter().find_map(|change| {
        if let ir::Change::GrantAbility(ability) = change
            && let ir::Ability::Mechanic {
                mechanic: ir::Mechanic::Replicate,
                cost,
                ..
            } = ability.as_ref()
        {
            return cost.as_ref();
        }
        let ir::Change::PlayerRule(ir::PlayerRule::SpellsHaveAbilities { abilities, .. }) = change
        else {
            return None;
        };
        let ir::Operand::List(items) = abilities.as_ref() else {
            return None;
        };
        items.iter().find_map(|item| {
            if let ir::Operand::Term { form, operands, .. } = item
                && form == "Replicate"
                && let [ir::Operand::Cost(cost)] = operands.as_slice()
            {
                Some(cost)
            } else {
                None
            }
        })
    })
}

/// The count of the ripple that the static ability states.
fn ripple_count(printed: &ir::Ability) -> Option<ir::Expr> {
    let ir::Ability::Static { changes, .. } = printed else {
        return None;
    };
    changes.iter().find_map(|change| {
        if let ir::Change::GrantAbility(ability) = change
            && let ir::Ability::Mechanic {
                mechanic: ir::Mechanic::Ripple,
                amount,
                ..
            } = ability.as_ref()
        {
            return amount.clone();
        }
        let ir::Change::PlayerRule(ir::PlayerRule::SpellsHaveAbilities { abilities, .. }) = change
        else {
            return None;
        };
        let ir::Operand::List(items) = abilities.as_ref() else {
            return None;
        };
        items.iter().find_map(|item| {
            if let ir::Operand::Term { form, operands, .. } = item
                && form == "Ripple"
            {
                if let [ir::Operand::Integer(count)] = operands.as_slice() {
                    Some(ir::Expr::Constant(*count))
                } else if let [ir::Operand::Number(count)] = operands.as_slice() {
                    Some(count.clone())
                } else {
                    None
                }
            } else {
                None
            }
        })
    })
}

pub(super) fn link_rule(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    rule: Program,
) -> Lowered<NodeAbility> {
    // This computed rule is meaningful only with the enclosing guard;
    // the conditional owner checks its exact active-controller form.
    if counted_cascade(&rule) && !lowering.guards.conditional {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Engine("counted spell grant without an active-controller guard"),
        ));
    }
    link(
        lowering,
        ability,
        Ok(super::library_access::restriction(rule)),
    )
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
    let cost = if matches!(mechanic, ir::Mechanic::Replicate) {
        let Some(cost) = replicate_cost(printed) else {
            return Err(lowering.refuse(
                TYPE,
                printed,
                NodeCapability::Engine("cost of a replicate that a rule gives"),
            ));
        };
        Some(cost.clone())
    } else {
        None
    };
    let amount = if matches!(mechanic, ir::Mechanic::Ripple) {
        let Some(count) = ripple_count(printed) else {
            return Err(lowering.refuse(
                TYPE,
                printed,
                NodeCapability::Engine("count of a ripple that a rule gives"),
            ));
        };
        Some(count)
    } else {
        None
    };
    if matches!(mechanic, ir::Mechanic::Casualty) {
        let child = casualty_power(&node.program)
            .map(super::mechanic_trigger::granted_casualty)
            .and_then(next_spell::linked_part);
        let Some(child) = child else {
            return Err(lowering.refuse(
                TYPE,
                printed,
                NodeCapability::Engine("power of a casualty that a rule gives"),
            ));
        };
        return Ok(group::printed_parts(vec![
            group::part(lowered, PartRole::Printed),
            child,
        ]));
    }
    let granted = ir::Ability::Mechanic {
        mechanic,
        cost,
        amount,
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
