//! A grant under a condition (rules 611.3a and 613.1f): "As long as
//! [condition], [the recipient] has '[ability]'."
//!
//! Work: one pass over the guards of the condition.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;

use super::{Guard, TYPE, guard_program, guard_static};
use crate::EffectCondition;
use crate::oracle_node::context::{Lowered, Lowering, NodeCapability};
use crate::oracle_node::static_ability::NodeStatic;

/// Put the guard on the grant, and the same guard on the other changes of
/// the printed ability. A test of the recipient goes to the selector, and
/// any other condition goes to the grant.
pub(super) fn lower(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    mut node: NodeStatic,
    guard: &Guard,
) -> Lowered<NodeStatic> {
    let refuse = |lowering: &mut Lowering| {
        lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Engine("grant condition that its selector cannot hold"),
        )
    };
    let Some(mut grant) = node.grant.take() else {
        return Err(refuse(lowering));
    };
    if node.contribution.is_some() || !node.effects.is_empty() {
        node = guard_static(lowering, ability, node, guard.clone())?;
    }
    let own = grant.selector.object_relation == crate::StaticObjectRelation::Source;
    let attached = grant.selector.object_relation == crate::StaticObjectRelation::AttachedToSource;
    let held = match guard {
        Guard::Condition(condition) if grant.condition.is_none() => {
            grant.condition = Some(condition.clone());
            true
        }
        Guard::SourceState(fact)
            if own && grant.selector.object_filter.is_none() && fact.settled() =>
        {
            grant.selector.object_filter =
                Some(vizier_content_magic::StaticObjectFilter::State(*fact));
            true
        }
        Guard::SourceTapped(tapped) if own && grant.selector.tapped.is_none() => {
            grant.selector.tapped = Some(*tapped);
            true
        }
        // A grant to another object asks the source's state as a program.
        Guard::SourceTapped(tapped) if !own && grant.condition.is_none() => {
            let test = ir::Condition::ObjectMatches {
                object: ir::ObjectRef::Source,
                filter: ir::ObjectFilter::Tapped,
            };
            let test = if *tapped {
                test
            } else {
                ir::Condition::Not(Box::new(test))
            };
            lowering
                .trial(|lowering| guard_program(lowering, &test))
                .map(|program| {
                    grant.condition = Some(EffectCondition::Program(Box::new(program)));
                })
                .is_some()
        }
        Guard::SourceAttacking if own && !grant.selector.attacking => {
            grant.selector.attacking = true;
            true
        }
        Guard::AttachedTapped(tapped) if attached && grant.selector.tapped.is_none() => {
            grant.selector.tapped = Some(*tapped);
            true
        }
        Guard::AttachedSubtype(subtype) if attached && grant.selector.subtypes.is_empty() => {
            grant.selector.subtypes.push(subtype.clone());
            true
        }
        Guard::AttachedSupertype(supertype) if attached && grant.selector.supertype.is_none() => {
            grant.selector.supertype = Some(*supertype);
            true
        }
        Guard::AttachedBlocking if attached && !grant.selector.blocking => {
            grant.selector.blocking = true;
            true
        }
        Guard::Condition(_)
        | Guard::SourceTapped(_)
        | Guard::SourceAttacking
        | Guard::SourcePaired
        | Guard::SourceOnBattlefield
        | Guard::SourceState(_)
        | Guard::AttachedSubtype(_)
        | Guard::AttachedSupertype(_)
        | Guard::AttachedBlocking
        | Guard::AttachedTapped(_)
        | Guard::Declared(_)
        | Guard::SourceKeyword(..)
        | Guard::All(_) => false,
    };
    if !held {
        return Err(refuse(lowering));
    }
    node.grant = Some(grant);
    Ok(node)
}
