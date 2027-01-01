//! A guard on the one contribution of a static ability. The host selector
//! holds a test of the recipient; any other guard is a condition of the
//! contribution.
use oracle_ir_grammar::model::ir;
use vizier_content_magic::StaticObjectFilter;
use vizier_rules::Program;

use super::super::context::{Lowered, Lowering, NodeCapability};
use super::super::emit::Emitter;
use super::super::static_ability::{
    NodeStatic, NodeStaticContribution, contributions, selected_contribution,
};
use super::{Guard, TYPE, refuse_early_layer};
use crate::gather::Gather as _;
use crate::{
    EffectCondition, EffectRecipient, EffectSpec, GrantedKeyword, PermanentType,
    StaticPermanentEffect,
};

/// "This creature has indestructible as long as it has defender": the keyword
/// that the source gives itself holds while the source has `required` after
/// the other changes of layer 6 (rule 613.8a). The recipient selector states
/// that. `None` for any other static.
pub(super) fn own_keywords_while(
    node: &NodeStatic,
    required: GrantedKeyword,
) -> Option<NodeStatic> {
    let [EffectSpec::StaticSelectedPermanentEffects { selector, effects }] =
        node.effects.as_slice()
    else {
        return None;
    };
    if node.contribution.is_some()
        || node.grant.is_some()
        || !node.additional_costs.is_empty()
        || node.event_body.is_some()
        || selector.object_relation != crate::StaticObjectRelation::Source
        || selector.object_filter.is_some()
    {
        return None;
    }
    let keywords: Vec<GrantedKeyword> = effects
        .iter()
        .map(|effect| {
            if let StaticPermanentEffect::GrantKeyword(keyword) = effect
                && *keyword != required
            {
                Some(*keyword)
            } else {
                None
            }
        })
        .gather::<Option<_>>()?;
    let mut selector = selector.clone();
    selector.object_filter = Some(StaticObjectFilter::HasKeyword(required));
    let mut selected = selected_contribution(selector, node.program.clone(), keywords, false);
    selected.zones.clone_from(&node.zones);
    Some(selected)
}

/// A nonbasic land change as a contribution, which holds a condition: the
/// catalog holds none on the bare effect. `None` for any other static.
pub(super) fn nonbasic_land_change(node: &NodeStatic) -> Option<NodeStatic> {
    let [
        EffectSpec::StaticBasicLandType {
            selector,
            nonbasic_only: true,
            ..
        },
    ] = node.effects.as_slice()
    else {
        return None;
    };
    if node.contribution.is_some() {
        return None;
    }
    let mut selected =
        selected_contribution(selector.clone(), node.program.clone(), Vec::new(), false);
    selected.zones.clone_from(&node.zones);
    Some(selected)
}

pub(super) fn apply(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    contribution: &mut NodeStaticContribution,
    program: &mut Program,
    guard: Guard,
) -> Lowered<()> {
    if matches!(
        guard,
        Guard::Condition(_)
            | Guard::AttachedSubtype(_)
            | Guard::AttachedSupertype(_)
            | Guard::AttachedBlocking
            | Guard::AttachedTapped(_)
    ) && contribution.keyword_only
        && contribution.selector.object_relation == crate::StaticObjectRelation::AttachedToSource
        && !contribution.keywords.is_empty()
    {
        let mut emitter = super::super::emit::Emitter::default();
        for keyword in &contribution.keywords {
            let tag = emitter.constant(keyword.runtime_tag());
            emitter.push(vizier_rules::Operation::EmitContribution {
                kind: vizier_rules::ContributionKind::GrantKeyword,
                inputs: vec![tag],
            });
        }
        *program = emitter.finish(vizier_rules::ProgramKind::ContinuousContribution);
    }
    match guard {
        Guard::AttachedSubtype(subtype)
            if contribution.selector.object_relation
                == crate::StaticObjectRelation::AttachedToSource
                && contribution.selector.subtypes.is_empty() =>
        {
            contribution.selector.subtypes.push(subtype);
        }
        Guard::AttachedSupertype(supertype)
            if contribution.selector.object_relation
                == crate::StaticObjectRelation::AttachedToSource
                && contribution.selector.supertype.is_none() =>
        {
            contribution.selector.supertype = Some(supertype);
        }
        Guard::AttachedBlocking
            if contribution.selector.object_relation
                == crate::StaticObjectRelation::AttachedToSource
                && !contribution.selector.blocking =>
        {
            contribution.selector.blocking = true;
        }
        Guard::AttachedTapped(tapped)
            if contribution.selector.object_relation
                == crate::StaticObjectRelation::AttachedToSource
                && contribution.selector.tapped.is_none() =>
        {
            contribution.selector.tapped = Some(tapped);
        }
        Guard::AttachedSubtype(_)
        | Guard::AttachedSupertype(_)
        | Guard::AttachedBlocking
        | Guard::AttachedTapped(_) => {
            return Err(lowering.refuse(
                TYPE,
                ability,
                NodeCapability::Engine("condition that the host selector cannot hold"),
            ));
        }
        Guard::SourceState(fact) => {
            if contribution.selector.object_relation != crate::StaticObjectRelation::Source
                || contribution.selector.object_filter.is_some()
                || !fact.settled()
            {
                return Err(lowering.refuse(
                    TYPE,
                    ability,
                    NodeCapability::Engine("source state on a different or filtered recipient"),
                ));
            }
            contribution.selector.object_filter = Some(StaticObjectFilter::State(fact));
        }
        Guard::SourceTapped(tapped) => {
            if contribution.selector.object_relation == crate::StaticObjectRelation::Source {
                if contribution.selector.tapped.is_some() {
                    return Err(lowering.refuse(
                        TYPE,
                        ability,
                        NodeCapability::Engine("rule that the engine asks without a condition"),
                    ));
                }
                contribution.selector.tapped = Some(tapped);
            } else {
                if contribution.selector.source_tapped.is_some() {
                    return Err(lowering.refuse(
                        TYPE,
                        ability,
                        NodeCapability::Engine("rule that the engine asks without a condition"),
                    ));
                }
                contribution.selector.source_tapped = Some(tapped);
            }
        }
        Guard::SourcePaired | Guard::SourceOnBattlefield => {
            unreachable!("selector guard handled above")
        }
        Guard::All(_) => unreachable!("conjunction handled above"),
        // Layer 6 asks for the keyword after its other effects, which the
        // recipient selector states.
        Guard::SourceKeyword(keyword, _)
            if grants_itself_another_keyword(contribution, keyword) =>
        {
            contribution.selector.object_filter = Some(StaticObjectFilter::HasKeyword(keyword));
            // The typed selector of a creature states the keyword beside a
            // zero change of power and toughness. This one states it alone.
            let mut emitter = Emitter::default();
            contributions(&mut emitter, None, &contribution.keywords);
            *program = emitter.finish(vizier_rules::ProgramKind::ContinuousContribution);
        }
        Guard::SourceKeyword(_, None) => {
            return Err(lowering.refuse(
                TYPE,
                ability,
                NodeCapability::Engine("a static guard cannot read this while layers apply"),
            ));
        }
        Guard::Declared(condition) | Guard::SourceKeyword(_, Some(condition)) => {
            let declared = crate::decode_static_operations(program).is_ok_and(|operations| {
                operations
                    .iter()
                    .all(vizier_content_magic::asked_only_at_declaration)
            });
            if !declared || contribution.condition.is_some() {
                return Err(lowering.refuse(
                    TYPE,
                    ability,
                    NodeCapability::Engine("a static guard cannot read this while layers apply"),
                ));
            }
            contribution.condition = Some(EffectCondition::Program(Box::new(condition)));
        }
        Guard::SourceAttacking => {
            if contribution.selector.object_relation != crate::StaticObjectRelation::Source {
                return Err(lowering.refuse(
                    TYPE,
                    ability,
                    NodeCapability::Engine("rule that the engine asks without a condition"),
                ));
            }
            contribution.selector.attacking = true;
        }
        Guard::Condition(condition) => {
            refuse_early_layer(lowering, ability, &condition, program)?;
            if contribution.selector.attached_to_source() {
                for operation in &program.operations {
                    let vizier_rules::Operation::EmitRestriction { kind, inputs } = operation
                    else {
                        continue;
                    };
                    // A threshold below every power is the plain "can't
                    // block", which each condition can hold.
                    let supported = if *kind
                        == vizier_rules::RestrictionKind::CantBlockAttackerPowerAtLeast
                        && !below_every_power(program, inputs)
                    {
                        matches!(
                            condition,
                            EffectCondition::SourceControllerGraveyardCardCountAtLeast(_)
                                | EffectCondition::AttachedObjectHasColor(_)
                        )
                    } else if *kind
                        == vizier_rules::RestrictionKind::CantBeBlockedByBlockerPowerAtLeast
                    {
                        unblockable_under(&condition, below_every_power(program, inputs))
                    } else {
                        true
                    };
                    if !supported {
                        return Err(lowering.refuse(
                            TYPE,
                            ability,
                            NodeCapability::Engine("conditional attached blocking restriction"),
                        ));
                    }
                }
            }
            if contribution.condition.is_some() {
                return Err(lowering.refuse(
                    TYPE,
                    ability,
                    NodeCapability::Engine("two conditions on one contribution"),
                ));
            }
            // For a host that can also be a noncreature, the live
            // condition owns the type check. Keep the attachment
            // selector independent of the host's current card types.
            if lowering
                .host
                .is_some_and(super::super::context::Host::admits_noncreature)
                && condition
                    == EffectCondition::AttachedObjectHasPermanentType(PermanentType::Creature)
                && contribution.selector.object_relation
                    == crate::StaticObjectRelation::AttachedToSource
                && contribution.selector.permanent_types == [PermanentType::Creature]
            {
                contribution.selector.permanent_types.clear();
            }
            contribution.condition = Some(condition);
        }
    }
    Ok(())
}

/// Whether the engine can ask this condition beside "can't be blocked by
/// power N or greater" on an attached creature. A color and the turn hold
/// only the plain "can't be blocked": `every` says that N is below each power.
fn unblockable_under(condition: &EffectCondition, every: bool) -> bool {
    matches!(condition, EffectCondition::Program(_))
        || every
            && matches!(
                condition,
                EffectCondition::AttachedObjectHasColor(_)
                    | EffectCondition::SourceControllerIsActivePlayer
            )
        || matches!(condition, EffectCondition::ObjectSetNonEmpty(selector)
            if !selector.required_subtypes.is_empty()
                && selector.controller == Some(EffectRecipient::AbilityController))
}

/// Whether the one operand of a power threshold is the smallest number. One
/// pass over the program.
fn below_every_power(program: &Program, inputs: &[vizier_rules::Register]) -> bool {
    let [threshold] = inputs else {
        return false;
    };
    program.operations.iter().any(|operation| {
        matches!(
            operation,
            vizier_rules::Operation::ConstInt {
                out,
                value: i64::MIN,
            } if out == threshold
        )
    })
}

/// Whether the source gives itself keywords other than `required`, and
/// nothing else.
fn grants_itself_another_keyword(
    contribution: &NodeStaticContribution,
    required: GrantedKeyword,
) -> bool {
    contribution.selector.object_relation == crate::StaticObjectRelation::Source
        && contribution.selector.permanent_types == [PermanentType::Creature]
        && contribution.selector.object_filter.is_none()
        && contribution.keyword_only
        && matches!(contribution.keywords.as_slice(), [granted] if *granted != required)
}
