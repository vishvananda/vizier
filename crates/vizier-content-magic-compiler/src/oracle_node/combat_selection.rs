//! Apply an untap restriction and a counter-removal ability to noted combat opponents.

use oracle_ir_grammar::model::ir;

use super::{
    context::{Lowered, Lowering, NodeCapability},
    frame::{self, NodeAbility, NodeBody, NodeTriggered},
    group::{self, GroupKind, NodeGroup, PartRole},
    trigger::NodeTrigger,
    vocabulary,
};
use oracle_ir::counter::CounterKind;
use oracle_ir_grammar::model::mtg_types::CardType;

use ir::{
    Change, Comparison, Duration, EffectEvaluation, EffectSubjects, EventSpec, Expr::Constant,
    Instruction::Effect, ObjectFilter, ObjectRef, ObjectSet, Operation, PlayerRef, PlayerSet,
};

pub(super) fn lower(
    lowering: &mut Lowering,
    observed: &Lowered<NodeTrigger>,
    ability: &ir::Ability,
) -> Option<Lowered<NodeAbility>> {
    let ir::Ability::Triggered {
        event,
        body,
        announcement,
        limits,
        intervening_if: None,
        resolution_exception: None,
    } = ability
    else {
        return None;
    };
    if !lowering.battlefield_only()
        || limits.total.is_some()
        || limits.per_turn.is_some()
        || announcement.modes.is_some()
        || !announcement.targets.is_empty()
    {
        return None;
    }
    let trigger = observed.as_ref().ok()?;
    let (kind, granted) = selected_grant(event, body)?;
    Some(lowering.field("body", |lowering| {
        let counter = vocabulary::counter_kind(lowering, kind)?;
        let activation = frame::lower_ability(lowering, granted)?;
        if !matches!(activation, NodeAbility::Activated(_)) {
            return Err(lowering.refuse(
                "Ability",
                granted,
                NodeCapability::Slot("granted activation"),
            ));
        }
        let printed = NodeAbility::Triggered(Box::new(NodeTriggered {
            condition: None,
            trigger: trigger.clone(),
            zones: None,
            body: NodeBody::from_program(vizier_content_magic::combat_counter_untap_program(
                counter,
            )),
        }));
        Ok(NodeAbility::Group(Box::new(NodeGroup {
            kind: GroupKind::Conditional,
            keyword: "",
            listed: false,
            declaration: None,
            catalog: None,
            parts: vec![
                group::part(
                    printed,
                    PartRole::TargetGrant {
                        only_if_absent: false,
                    },
                ),
                group::part(activation, PartRole::Internal),
            ],
        })))
    }))
}

/// The selector runs once before any counters are placed. The tap,
/// untap restriction and grant must all use that same selection.
pub(crate) fn selected_grant<'a>(
    event: &EventSpec,
    body: &'a ir::Program,
) -> Option<(&'a CounterKind, &'a ir::Ability)> {
    if !matches!(
        event,
        EventSpec::Turn {
            players: PlayerSet::All,
            point: ir::TurnPoint::CombatEnds
        }
    ) {
        return None;
    }
    let [
        Effect {
            operation: Operation::NoteObjects { objects },
            result: noted,
        },
        Effect {
            operation: Operation::PutCounters { placements },
            ..
        },
        Effect {
            operation:
                Operation::SetTapped {
                    objects: ObjectSet::Selected(tapped),
                    tapped: true,
                },
            ..
        },
        Effect {
            operation: restriction,
            ..
        },
        Effect {
            operation: grant, ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if noted.0 == u32::MAX || !combat_opponents(objects) || tapped.0 != noted.0 {
        return None;
    }
    let [placement] = placements.as_slice() else {
        return None;
    };
    let counter = vocabulary::resolved_counter(&placement.kind)?;
    if placement.selection.is_some()
        || !matches!(placement.amount, Constant(1))
        || !matches!(&placement.recipients, ir::Recipients::Objects(ObjectSet::Selected(group)) if group.0 == noted.0)
        || !counter_bound_untap(restriction, noted, counter)
    {
        return None;
    }
    Some((
        &placement.kind,
        remove_counter_ability(grant, noted, counter)?,
    ))
}

fn counter_bound_untap(
    operation: &Operation,
    noted: &ir::ResultId,
    counter: crate::CounterKind,
) -> bool {
    let Operation::CreateContinuousEffect {
        source: ObjectRef::Source,
        affected: EffectSubjects::Objects(ObjectSet::Selected(group)),
        changes,
        duration:
            Duration::WhileMatches {
                object: ObjectRef::Affected,
                filter:
                    ObjectFilter::Counters {
                        kind: Some(required),
                        comparison: Comparison::Greater,
                        value: Constant(0),
                    },
            },
        evaluation: EffectEvaluation::LiveObjects,
    } = operation
    else {
        return false;
    };
    group.0 == noted.0
        && vocabulary::resolved_counter(required) == Some(counter)
        && matches!(changes.as_slice(), [Change::Rule(ir::RuleChange::UntapStep {
            players: PlayerSet::One(PlayerRef::ControllerOf(object)),
            behavior: ir::UntapBehavior::Skip,
        })] if matches!(object.as_ref(), ObjectRef::Affected))
}

fn remove_counter_ability<'a>(
    operation: &'a Operation,
    noted: &ir::ResultId,
    counter: crate::CounterKind,
) -> Option<&'a ir::Ability> {
    let Operation::CreateContinuousEffect {
        source: ObjectRef::Source,
        affected: EffectSubjects::Objects(ObjectSet::Selected(group)),
        changes,
        duration: Duration::Indefinite,
        evaluation: EffectEvaluation::Snapshot,
    } = operation
    else {
        return None;
    };
    let [Change::GrantAbility(ability)] = changes.as_slice() else {
        return None;
    };
    let ir::Ability::Activated {
        cost: _,
        limits: _,
        announcement,
        body,
        origin: ir::ActivationOrigin::Ordinary,
    } = ability.as_ref()
    else {
        return None;
    };
    if group.0 != noted.0 || announcement.modes.is_some() || !announcement.targets.is_empty() {
        return None;
    }
    let [
        Effect {
            operation: Operation::RemoveCounters { removals },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let [
        ir::CounterRemoval {
            player: PlayerRef::AbilityController,
            recipients: ir::Recipients::Objects(ObjectSet::One(ObjectRef::Source)),
            kind: Some(removed),
            amount: ir::CounterAmount::Count(ir::Count::Exactly(Constant(1))),
            selection: None,
        },
    ] = removals.as_slice()
    else {
        return None;
    };
    (vocabulary::resolved_counter(removed) == Some(counter)).then_some(ability.as_ref())
}

pub(crate) fn combat_opponents(objects: &ObjectSet) -> bool {
    use ObjectFilter::{BlockedByObject, BlockingObject};

    let Some(ObjectFilter::AllOf(filters)) = objects.battlefield_filter() else {
        return false;
    };
    let ([
        ObjectFilter::CardType(CardType::Creature),
        ObjectFilter::AnyOf(roles),
    ]
    | [
        ObjectFilter::AnyOf(roles),
        ObjectFilter::CardType(CardType::Creature),
    ]) = filters.as_slice()
    else {
        return false;
    };
    matches!(
        roles.as_slice(),
        [
            BlockedByObject(ObjectRef::Source),
            BlockingObject(ObjectRef::Source)
        ] | [
            BlockingObject(ObjectRef::Source),
            BlockedByObject(ObjectRef::Source)
        ]
    )
}
