//! Lock printed return/exile batches through the existing zone-move owners.
use super::{
    AdditionalCostDefinition, MagicEngine, ObjectReference, PlayerId, StackChoices, sacrifice,
};

pub(super) fn append(
    engine: &MagicEngine,
    player: PlayerId,
    subject: crate::game::in_flight::InFlightSubject,
    choices: &StackChoices,
    objects: &[ObjectReference],
    cost: &AdditionalCostDefinition,
    context: &mut sacrifice::PlanContext<'_>,
) -> Option<()> {
    let start = context.requests.len();
    if matches!(cost, AdditionalCostDefinition::CollectEvidence(_)) {
        // Prefix quotes may be below the threshold; final admission owns completeness.
        if objects.is_empty() {
            return Some(());
        }
        super::super::evidence::append(engine, player, subject, objects, context)?;
        super::super::lock::merge_from(context.requests, start);
        return Some(());
    }
    if let AdditionalCostDefinition::GraveyardCardsToLibraryBottom { count, source } = cost {
        let cards = (*count, *source);
        return engine.append_library_bottom_cost(player, subject, cards, objects, context);
    }
    if matches!(
        cost,
        AdditionalCostDefinition::ReturnPermanentsToHand { .. }
    ) {
        let moves = engine.plan_return_permanents_cost(
            player,
            subject,
            choices,
            objects,
            cost,
            context.preceding_zone_changes,
        )?;
        super::super::lock::append_batch(context.requests, context.locked_choices, moves);
    } else {
        for (index, request, last_known) in engine.plan_printed_graveyard_exile_cost(
            player,
            subject.object(),
            cost,
            objects,
            context.preceding_zone_changes,
        )? {
            context.requests.push(vec![request]);
            context.locked_choices.ordered_objects[index] = ObjectReference::LastKnown(last_known);
        }
        super::super::lock::merge_from(context.requests, start);
    }
    Some(())
}

/// Lock the exact departed incarnation selected for a single sacrifice cost.
pub(super) fn append_single_sacrifice(
    engine: &MagicEngine,
    player: PlayerId,
    subject: crate::game::in_flight::InFlightSubject,
    choices: &StackChoices,
    objects: &[ObjectReference],
    cost: &AdditionalCostDefinition,
    context: &mut sacrifice::PlanContext<'_>,
) -> Option<()> {
    let (request, last_known) = engine.plan_single_sacrifice_cost(
        player,
        subject,
        choices,
        objects,
        cost,
        context.preceding_zone_changes,
    )?;
    context.requests.push(vec![request]);
    context.locked_choices.ordered_objects[0] = ObjectReference::LastKnown(last_known);
    Some(())
}
