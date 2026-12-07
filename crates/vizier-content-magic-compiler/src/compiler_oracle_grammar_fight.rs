//! Bind fight participants to the source and the exact announced target slots.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use crate::{TargetSpecControllerRelation, TargetSpecPredicate, compiler_fight};

use super::{
    Lowered, actions::controller_action, is_source_entry, single_operation, single_target,
    target_domain,
};

pub(super) fn entry(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    if !is_source_entry(event) {
        return None;
    }
    let target = single_target(announcement)?;
    if !target_domain(
        target,
        &ir::ObjectKind::Permanent,
        ir::EventZone::Battlefield,
    ) {
        return None;
    }
    let (body, optional) = match body.instructions.as_slice() {
        [
            ir::Instruction::Optional {
                decider: ir::PlayerRef::AbilityController,
                body,
            },
        ] => (body, true),
        _ => (body, false),
    };
    let ir::KeywordAction::Fight {
        first: ir::ObjectRef::Source | ir::ObjectRef::EventSubject,
        second:
            ir::ObjectRef::Target {
                slot: ir::TargetSlot(0),
                index: 0,
            },
    } = controller_action(single_operation(body)?)?
    else {
        return None;
    };
    Some(compiler_fight::entry(
        entry_target(&target.filter)?,
        optional,
    ))
}

pub(super) fn entry_target(filter: &ir::ObjectFilter) -> Option<TargetSpecPredicate> {
    use ir::{ObjectFilter, ObjectRef, PlayerRef, PlayerSet};
    let qualifier = match filter {
        ObjectFilter::CardType(CardType::Creature) => return Some(super::creature_target()),
        ObjectFilter::AllOf(filters) => match filters.as_slice() {
            [ObjectFilter::CardType(CardType::Creature), qualifier]
            | [qualifier, ObjectFilter::CardType(CardType::Creature)] => qualifier,
            _ => return None,
        },
        _ => return None,
    };
    let (controller, exclude_source) = match qualifier {
        ObjectFilter::Not(excluded)
            if matches!(
                excluded.as_ref(),
                ObjectFilter::SameObject(ObjectRef::Source)
            ) =>
        {
            (TargetSpecControllerRelation::Any, true)
        }
        ObjectFilter::ControlledBy(PlayerSet::OthersThan(PlayerRef::AbilityController)) => {
            (TargetSpecControllerRelation::NotSourceController, false)
        }
        _ => return None,
    };
    Some(compiler_fight::fight_creature(controller, exclude_source))
}

pub(super) fn spell(announcement: &ir::Announcement, operation: &ir::Operation) -> Option<Lowered> {
    use ir::{
        Count, DistinctProperty, Expr, ObjectFilter, ObjectRef, SelectionConstraint, TargetSlot,
    };

    if let Some(targets) = controlled_pair(announcement, operation) {
        return Some(compiler_fight::controlled_spell(targets));
    }
    let [target] = announcement.targets.as_slice() else {
        return None;
    };
    if announcement.modes.is_some()
        || target.slot.0 != 0
        || target.chooser.is_some()
        || target.distribute.is_some()
        || target.players.is_some()
        || !matches!(
            target.constraints.as_slice(),
            [SelectionConstraint::NoCommonProperty(
                DistinctProperty::CreatureTypes
            )]
        )
        || !matches!(target.count, Count::Exactly(Expr::Constant(2)))
        || !matches!(target.filter, ObjectFilter::CardType(CardType::Creature))
        || !target_domain(
            target,
            &ir::ObjectKind::Permanent,
            ir::EventZone::Battlefield,
        )
        || !matches!(
            controller_action(operation)?,
            ir::KeywordAction::Fight {
                first: ObjectRef::Target {
                    slot: TargetSlot(0),
                    index: 0
                },
                second: ObjectRef::Target {
                    slot: TargetSlot(0),
                    index: 1
                },
            }
        )
    {
        return None;
    }
    Some(compiler_fight::disjoint_spell())
}

pub(super) fn fixed_modifier_then_fight(
    announcement: &ir::Announcement,
    instructions: &[ir::Instruction],
    source: super::Source<'_>,
) -> Option<Lowered> {
    use ir::{
        Change::Pump, Duration, EffectEvaluation, EffectSubjects, Expr::Constant,
        Instruction::Effect, ObjectRef, Operation,
    };
    let [
        Effect {
            operation:
                Operation::CreateContinuousEffect {
                    source: ObjectRef::Source,
                    affected: EffectSubjects::Objects(affected),
                    changes,
                    duration: Duration::EndOfTurn,
                    evaluation: EffectEvaluation::Snapshot,
                },
            ..
        },
        Effect {
            operation: fight, ..
        },
    ] = instructions
    else {
        return None;
    };
    let [
        Pump {
            power: Constant(power),
            toughness: Constant(toughness),
        },
    ] = changes.as_slice()
    else {
        return None;
    };
    if !super::first_target(affected) {
        return None;
    }
    Some(compiler_fight::modified_spell(
        controlled_pair(announcement, fight)?,
        *power,
        *toughness,
        source
            .clause
            .is_some_and(|clause| clause.contains("Then it fights target")),
    ))
}

pub(super) fn controlled_pair(
    announcement: &ir::Announcement,
    operation: &ir::Operation,
) -> Option<[TargetSpecPredicate; 2]> {
    use ir::{Count, Expr, KeywordAction, ObjectRef, TargetSlot};
    let [first, second] = announcement.targets.as_slice() else {
        return None;
    };
    let expected = |target: &ir::TargetSpec, slot| {
        target.slot.0 == slot
            && matches!(target.count, Count::Exactly(Expr::Constant(1)))
            && target.chooser.is_none()
            && target.distribute.is_none()
            && target.players.is_none()
            && target.constraints.is_empty()
            && target_domain(
                target,
                &ir::ObjectKind::Permanent,
                ir::EventZone::Battlefield,
            )
    };
    if announcement.modes.is_some()
        || !expected(first, 0)
        || !expected(second, 1)
        || !matches!(
            controller_action(operation)?,
            KeywordAction::Fight {
                first: ObjectRef::Target {
                    slot: TargetSlot(0),
                    index: 0
                },
                second: ObjectRef::Target {
                    slot: TargetSlot(1),
                    index: 0
                },
            }
        )
        || controlled_creature(&first.filter)? != TargetSpecControllerRelation::SourceController
    {
        return None;
    }
    let opposing = controlled_creature(&second.filter)?;
    matches!(
        opposing,
        TargetSpecControllerRelation::NotSourceController
            | TargetSpecControllerRelation::OpponentOfSourceController
    )
    .then(|| {
        [
            compiler_fight::fight_creature(TargetSpecControllerRelation::SourceController, false),
            compiler_fight::fight_creature(opposing, false),
        ]
    })
}

fn controlled_creature(filter: &ir::ObjectFilter) -> Option<TargetSpecControllerRelation> {
    use ir::{ObjectFilter, PlayerRef::AbilityController, PlayerSet};

    let ObjectFilter::AllOf(filters) = filter else {
        return None;
    };
    let ([
        ObjectFilter::CardType(CardType::Creature),
        ObjectFilter::ControlledBy(players),
    ]
    | [
        ObjectFilter::ControlledBy(players),
        ObjectFilter::CardType(CardType::Creature),
    ]) = filters.as_slice()
    else {
        return None;
    };
    match players {
        PlayerSet::One(AbilityController) => Some(TargetSpecControllerRelation::SourceController),
        PlayerSet::OthersThan(AbilityController) => {
            Some(TargetSpecControllerRelation::NotSourceController)
        }
        PlayerSet::OpponentsOf(AbilityController) => {
            Some(TargetSpecControllerRelation::OpponentOfSourceController)
        }
        _ => None,
    }
}
