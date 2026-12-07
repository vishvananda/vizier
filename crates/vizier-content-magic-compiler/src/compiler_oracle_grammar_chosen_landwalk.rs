//! Match a land type choice and the continuous contribution that reads it.

use oracle_ir_grammar::model::{
    ir::{
        self, Change, EffectSubjects, EventSpec, Instruction::Effect, Keyword, ObjectFilter,
        ObjectRef, ObjectSet, Operation, PlayerRef::AbilityController, PlayerSet, TurnPoint,
        ValueKind,
    },
    mtg_types::{CardType, SuperType},
};

use super::{Lowered, activation, first_target, single_operation, target_domain, unannounced};

pub(super) fn upkeep(
    event: &EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    if !unannounced(announcement)
        || !matches!(
            event,
            EventSpec::Turn {
                players: PlayerSet::One(AbilityController),
                point: TurnPoint::UpkeepBegins,
            }
        )
    {
        return None;
    }
    let [
        Effect {
            operation: choice, ..
        },
        Effect {
            operation: grant, ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let (objects, filter) = chosen_landwalk(choice, grant)?;
    (matches!(objects, ObjectSet::One(ObjectRef::Source)) && chosen_land_type(filter))
        .then(crate::compiler_triggers::ice::upkeep_chosen_landwalk)
}

pub(super) fn activation_with_return(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    let target = super::single_target(announcement)?;
    if !super::unrestricted_activation(limits)
        || !target_domain(
            target,
            &ir::ObjectKind::Permanent,
            ir::EventZone::Battlefield,
        )
        || !matches!(
            &target.filter,
            ObjectFilter::AllOf(filters) if matches!(filters.as_slice(),
                [ObjectFilter::CardType(CardType::Creature),
                 ObjectFilter::ControlledBy(PlayerSet::One(AbilityController))]
                | [ObjectFilter::ControlledBy(PlayerSet::One(AbilityController)),
                   ObjectFilter::CardType(CardType::Creature)])
        )
    {
        return None;
    }
    let [
        Effect {
            operation: choice, ..
        },
        Effect {
            operation: grant, ..
        },
        Effect {
            operation: delayed, ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let (objects, filter) = chosen_landwalk(choice, grant)?;
    if !first_target(objects)
        || !matches!(filter, ObjectFilter::AllOf(filters) if matches!(filters.as_slice(),
            [ObjectFilter::Chosen(ValueKind::LandType), ObjectFilter::Supertype(SuperType::Snow)]
            | [ObjectFilter::Supertype(SuperType::Snow), ObjectFilter::Chosen(ValueKind::LandType)]))
    {
        return None;
    }
    let delayed = super::delayed_events::next_end_step(delayed)?;
    let Operation::Move {
        objects,
        destination: ir::MovementDestination::OwnersHand(arrival),
        qualifiers,
    } = single_operation(delayed)?
    else {
        return None;
    };
    if !first_target(objects)
        || !arrival.counters.is_empty()
        || !arrival.states.is_empty()
        || !qualifiers.is_empty()
    {
        return None;
    }
    Some(
        crate::compiler_ice_combat::chosen_snow_landwalk_with_delayed_return(
            activation::fixed_activation(cost, limits)?,
            Vec::new(),
        ),
    )
}

fn chosen_landwalk<'a>(
    choice: &Operation,
    grant: &'a Operation,
) -> Option<(&'a ObjectSet, &'a ObjectFilter)> {
    let Operation::ChooseValue {
        choosers: PlayerSet::One(AbilityController),
        kind: ValueKind::LandType,
        terms,
    } = choice
    else {
        return None;
    };
    if terms.ordinary_count() != Some(1) || !terms.options.is_empty() {
        return None;
    }
    let Operation::CreateContinuousEffect {
        source: ObjectRef::Source,
        affected: EffectSubjects::Objects(objects),
        changes,
        duration: ir::Duration::EndOfTurn,
        evaluation: ir::EffectEvaluation::Snapshot,
    } = grant
    else {
        return None;
    };
    let [Change::GrantKeyword(Keyword::Landwalk(filter))] = changes.as_slice() else {
        return None;
    };
    Some((objects, filter))
}

fn chosen_land_type(filter: &ObjectFilter) -> bool {
    matches!(filter, ObjectFilter::Chosen(ValueKind::LandType))
}
