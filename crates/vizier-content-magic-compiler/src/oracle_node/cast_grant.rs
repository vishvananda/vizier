//! Rule 611.2. A single spell-cast trigger can gain control and then
//! grant a separate triggered ability to each creature it untaps.
use super::{
    bindings::{Resolution, Scope},
    context::{Lowered, Lowering, NodeCapability},
    frame::{self, NodeAbility, NodeBody, NodeTriggered},
    group::{self, GroupKind, PartRole},
    targets,
    trigger::NodeTrigger,
};
use crate::{compiler_continuous_captures as captures, compiler_continuous_effect as contribution};
use oracle_ir_grammar::model::ir;

fn changes(operation: &ir::Operation, each: bool) -> Option<&[ir::Change]> {
    let ir::Operation::CreateContinuousEffect {
        source: ir::ObjectRef::Source,
        affected: ir::EffectSubjects::Objects(objects),
        changes,
        duration: ir::Duration::EndOfTurn,
        evaluation: ir::EffectEvaluation::Snapshot,
    } = operation
    else {
        return None;
    };
    selected(objects, each).then_some(changes)
}

fn selected(objects: &ir::ObjectSet, each: bool) -> bool {
    if each {
        matches!(objects, ir::ObjectSet::Targets(ir::TargetSlot(0)))
    } else {
        matches!(
            objects,
            ir::ObjectSet::One(ir::ObjectRef::Target {
                slot: ir::TargetSlot(0),
                index: 0
            })
        )
    }
}

pub(super) fn lower(
    lowering: &mut Lowering,
    trigger: &NodeTrigger,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered<NodeAbility>> {
    use ir::{Change, Expr::Constant, Instruction::Effect, Operation};
    let [target] = announcement.targets.as_slice() else {
        return None;
    };
    let each = matches!(&target.count,ir::Count::PerPlayer {players: ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController),each}
             if matches!(each.as_ref(), ir::Count::UpTo(Constant(1))));
    if !each && !matches!(&target.count, ir::Count::Exactly(Constant(1))) {
        return None;
    }
    let [
        Effect {
            operation: gain, ..
        },
        Effect {
            operation:
                Operation::SetTapped {
                    objects,
                    tapped: false,
                },
            ..
        },
        Effect {
            operation: modify, ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !matches!(
        changes(gain, each)?,
        [Change::SetController(ir::PlayerRef::AbilityController)]
    ) || !selected(objects, each)
    {
        return None;
    }
    let (base, grants) = match changes(modify, each)? {
        [
            Change::SetBasePowerToughness {
                power: Some(Constant(p)),
                toughness: Some(Constant(t)),
            },
            grants @ ..,
        ] => (Some((*p, *t)), grants),
        grants => (None, grants),
    };
    let mut programs = vec![contribution::captured_controller_contribution(
        captures::target_controller_effect_captures(),
    )];
    if base.is_some() {
        programs.push(crate::compiler_annihilator_control::base_contribution());
    }
    let mut companion = None;
    let mut keywords = Vec::new();
    for grant in grants {
        if let Change::GrantKeyword(keyword) = grant {
            let keyword = super::granted_keyword(keyword)?;
            keywords.push(keyword);
            programs.push(contribution::constant_keyword_contribution_for_capture(
                keyword,
                captures::target_effect_captures()[0],
            ));
        } else if let Change::GrantAbility(ability) = grant
            && companion.is_none()
            && matches!(
                ability.as_ref(),
                ir::Ability::Mechanic {
                    mechanic: ir::Mechanic::Annihilator,
                    ..
                }
            )
        {
            companion = Some((programs.len(), ability.as_ref()));
        } else {
            return None;
        }
    }
    let (index, ability) = companion?;
    let mut scope = Scope {
        resolution: Resolution::Triggered,
        ..Scope::default()
    };
    let targets = match targets::lower_announcement(lowering, &mut scope, announcement, false) {
        Ok(targets) => targets,
        Err(error) => return Some(Err(error)),
    };
    let mut resolution = NodeBody::from_program(
        vizier_content_magic::annihilator_control_program::program(each, base),
    );
    resolution.targets = targets;
    resolution.continuous = programs;
    resolution.keywords = keywords;
    let printed = NodeAbility::Triggered(Box::new(NodeTriggered {
        condition: None,
        trigger: trigger.clone(),
        body: resolution,
        zones: Some(vec![crate::AbilityZone::Stack]),
    }));
    Some(with_companion(lowering, printed, index, ability))
}

fn with_companion(
    lowering: &mut Lowering,
    printed: NodeAbility,
    index: usize,
    ability: &ir::Ability,
) -> Lowered<NodeAbility> {
    let NodeAbility::Group(mut group) =
        lowering.field("body", |lowering| frame::lower_ability(lowering, ability))?
    else {
        return Err(lowering.refuse("Ability", ability, NodeCapability::Slot("granted trigger")));
    };
    let [companion] = group.parts.as_mut_slice() else {
        return Err(lowering.refuse(
            "Ability",
            ability,
            NodeCapability::Slot("one granted trigger"),
        ));
    };
    companion.role = PartRole::Internal;
    group.kind = GroupKind::Conditional;
    group.keyword = "";
    group.listed = false;
    group
        .parts
        .insert(0, group::part(printed, PartRole::IndependentGrant(index)));
    Ok(NodeAbility::Group(group))
}
