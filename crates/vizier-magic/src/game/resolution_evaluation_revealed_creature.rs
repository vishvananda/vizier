//! Reveal and select through the existing region-selection continuation.
use super::in_flight::{InFlightStage, ObjectGroupChoiceSpec};
use super::{EngineFault, MagicEngine, ObjectGroupChoiceKind, command::BoundaryPlan};
use crate::state::{
    CauseRef, ConditionalZoneMoveFollowup, ConditionalZoneMovePlan, ObjectReference,
    ProgramEvaluation, RegionCardMoveInstruction, RulesSource, TargetRef, ZoneKind,
};
use vizier_core::ObjectId;

pub(super) fn validate(
    engine: &MagicEngine,
    request: RegionCardMoveInstruction,
) -> Result<(), EngineFault> {
    let Some((count, _)) = request.revealed_top else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    if count == 0
        || count > vizier_rules::MAXIMUM_BOUNDED_ITEMS
        || request.card_types != vizier_content_magic::PermanentType::Creature.runtime_bit()
        || request.source != engine.location(ZoneKind::Library, Some(request.player))
        || request.destination != engine.location(ZoneKind::Battlefield, None)
        || !engine.active_game().players.contains_key(&request.player)
    {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    Ok(())
}
fn revealed(engine: &MagicEngine, request: RegionCardMoveInstruction) -> Vec<ObjectId> {
    engine
        .objects_in(request.source)
        .iter()
        .rev()
        .take(usize::from(request.revealed_top.expect("revealed entry").0))
        .copied()
        .collect()
}
pub(super) fn choice(
    engine: &MagicEngine,
    object: ObjectId,
    request: RegionCardMoveInstruction,
) -> Result<ObjectGroupChoiceSpec, EngineFault> {
    validate(engine, request)?;
    let creature = engine
        .pack
        .catalog()
        .registries
        .card_types
        .id_for("Creature")
        .ok_or(EngineFault::AbilityDefinition)?;
    let mut candidates = revealed(engine, request)
        .into_iter()
        .filter(|card| {
            engine
                .rules_query()
                .current_characteristics(*card)
                .is_ok_and(|c| c.type_line.card_types.contains(&creature))
        })
        .collect::<Vec<_>>();
    candidates.sort_unstable();
    let required = u32::from(!candidates.is_empty());
    Ok(ObjectGroupChoiceSpec {
        source: Some(object),
        kind: ObjectGroupChoiceKind::LibrarySelection,
        minimum: required,
        maximum: required,
        ordered: false,
        candidates,
    })
}
pub(super) fn step(
    view: &MagicEngine,
    object: ObjectId,
    evaluation: &mut ProgramEvaluation,
    cause: CauseRef,
    request: RegionCardMoveInstruction,
) -> Result<super::resolution_evaluation::Step, EngineFault> {
    let choice = choice(view, object, request)?;
    let mut prefix = super::resolution_evaluation::resolution_prefix(view, object);
    prefix.before.extend(super::knowledge::objects_mutations(
        view.rules_query(),
        &RulesSource::Object(ObjectReference::Live(object)),
        &view.participating_players(),
        &revealed(view, request),
    )?);
    let decision = if choice.maximum == 0 {
        evaluation.requests.pop_front();
        prefix
            .post_zone_change_library_edits
            .push(crate::state::LibraryEdit::shuffle(request.player));
        None
    } else {
        Some((
            request.player,
            InFlightStage::ObjectGroupChoice {
                source: choice.source,
                kind: choice.kind,
                minimum: choice.minimum,
                maximum: choice.maximum,
                ordered: choice.ordered,
                candidates: choice.candidates,
            },
        ))
    };
    let (state, initial, events) =
        super::resolution_evaluation::stage_prepared(view, object, cause, prefix)?;
    Ok(super::resolution_evaluation::Step {
        state,
        initial,
        events,
        decision,
        pending: None,
        complete: false,
        work_required: None,
    })
}
pub(super) fn apply(
    engine: &MagicEngine,
    evaluation: &mut ProgramEvaluation,
    selected: &[ObjectId],
    request: RegionCardMoveInstruction,
) -> Result<BoundaryPlan, EngineFault> {
    validate(engine, request)?;
    let object = engine
        .in_flight
        .as_ref()
        .ok_or(EngineFault::InvalidInFlightCursor)?
        .subject
        .object();
    let expected = choice(engine, object, request)?;
    if selected.len() != expected.minimum as usize
        || selected.iter().any(|id| !expected.candidates.contains(id))
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    let mut conditional = Vec::new();
    for card in selected {
        if let Some(movement) = super::zone_move::plan(
            engine.rules_query(),
            &TargetRef::Object(*card),
            request.destination,
            request.player,
        )? {
            let count = i64::from(request.revealed_top.expect("revealed entry").1);
            let counters = std::collections::BTreeMap::from([(
                super::source_counter::kind_id_from_runtime_tag(
                    vizier_content_magic::CounterKind::PlusOnePlusOne.runtime_tag(),
                )
                .ok_or(EngineFault::InvalidResolutionEffect)?,
                crate::state::GameInt::new(count),
            )]);
            let effect = engine
                .state
                .effects()
                .next_ids(1)
                .map_err(|_| EngineFault::EffectIdentity)?[0];
            let keyword = engine
                .pack
                .catalog()
                .registries
                .keywords
                .id_for("Hexproof")
                .ok_or(EngineFault::AbilityDefinition)?;
            conditional.push(ConditionalZoneMovePlan::Single {
                request: movement.with_counters(counters),
                then: vec![ConditionalZoneMoveFollowup::ApplyMovedObjectEffects {
                    continuous_effect: None,
                    replacement_effect: None,
                    ability: None,
                    source: ObjectReference::Live(object),
                    controller: request.player,
                    program: evaluation.program,
                    counter_change: None,
                    unearth: None,
                    haste_effect: None,
                    schedule_effect: None,
                    suspect: false,
                    keyword_until_next_turn: Some((effect, keyword)),
                }],
            });
        }
    }
    evaluation.requests.pop_front();
    Ok(BoundaryPlan {
        conditional_zone_moves: conditional,
        post_zone_change_library_edits: vec![crate::state::LibraryEdit::shuffle(request.player)],
        ..Default::default()
    })
}

/// The reveal pins a public top-library window until the creature choice ends.
pub(super) fn visible_library_objects(
    engine: &MagicEngine,
    viewer: vizier_core::PlayerId,
) -> Option<(vizier_core::PlayerId, Vec<ObjectId>)> {
    let cursor = engine.in_flight.as_ref()?;
    let crate::state::EvaluationRequest::RegionCardMove(request) =
        cursor.evaluation.as_ref()?.requests.front()?
    else {
        return None;
    };
    if request.revealed_top.is_none()
        || !engine.participating_players().contains(&viewer)
        || engine.validate_in_flight().is_err()
    {
        return None;
    }
    Some((request.player, revealed(engine, *request)))
}
