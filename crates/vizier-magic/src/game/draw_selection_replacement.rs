use crate::game::in_flight::suspend_object_group_choice;
use std::collections::BTreeSet;

use vizier_core::{ObjectId, PlayerId};
use vizier_rules::ProposalKind;

use super::command::{BoundaryPlan, faulted, rejected};
use super::in_flight::{InFlightAction, InFlightStage, InFlightSubject, ObjectGroupChoiceSpec};
use super::{
    CommandRejection, EngineFault, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
    ObjectGroupChoiceKind,
};
use crate::state::{
    EffectId, EffectKind, LIBRARY_SELECTION_DRAW_REPLACEMENT_CLASS, MagicEventKind,
    RegionRandomSelectionEvent, RegionReorderEvent, ReplacementEffect, TypedValue, ZoneKind,
    duration_active,
};

pub(super) enum Plan {
    Complete(Box<BoundaryPlan>),
    Choice {
        effect: EffectId,
        player: PlayerId,
        spec: ObjectGroupChoiceSpec,
    },
}

pub(super) fn plan(engine: &MagicEngine, mut plan: BoundaryPlan) -> Result<Plan, EngineFault> {
    let Some((effect, player, count)) = next_replacement(engine, &plan) else {
        return Ok(Plan::Complete(Box::new(plan)));
    };
    let spec = choice_spec(engine, player, count);
    let selected = if spec.candidates.len() <= 1 {
        spec.candidates.first().copied()
    } else {
        let matching = engine
            .in_flight
            .as_ref()
            .into_iter()
            .flat_map(|cursor| &cursor.object_group_selections)
            .filter(|selection| selection.choice == spec)
            .collect::<Vec<_>>();
        match matching.as_slice() {
            [] => {
                return Ok(Plan::Choice {
                    effect,
                    player,
                    spec,
                });
            }
            [selection] => selection.objects.first().copied(),
            _ => return Err(EngineFault::InvalidInFlightChoices),
        }
    };
    apply_replacement(engine, &mut plan, effect, &spec.candidates, selected)?;
    super::skip_replacement::draw_proposals::note_taken(engine, &mut plan, player);
    Ok(Plan::Complete(Box::new(plan)))
}

pub(super) fn current_choice(
    engine: &MagicEngine,
    effect: EffectId,
) -> Option<(PlayerId, ObjectGroupChoiceSpec)> {
    let (player, count) = replacement(engine, effect)?;
    let spec = choice_spec(engine, player, count);
    (spec.candidates.len() > 1).then_some((player, spec))
}

pub(super) fn pending_choice(engine: &MagicEngine) -> Option<(PlayerId, ObjectGroupChoiceSpec)> {
    let cursor = engine.in_flight.as_ref()?;
    let InFlightStage::ObjectGroupChoice {
        source,
        kind: ObjectGroupChoiceKind::LibrarySelection,
        minimum,
        maximum,
        ordered,
        candidates,
    } = &cursor.stage
    else {
        return None;
    };
    if cursor.address != engine.rules_query().address() || cursor.validate_fence_in(engine).is_err()
    {
        return None;
    }
    let effect = super::resolution_evaluation::replacement_effect(engine, cursor)?;
    let (player, spec) = current_choice(engine, effect)?;
    (*source == spec.source
        && spec.kind == ObjectGroupChoiceKind::LibrarySelection
        && *minimum == spec.minimum
        && *maximum == spec.maximum
        && *ordered == spec.ordered
        && *candidates == spec.candidates
        && player == cursor.decision_player)
        .then_some((player, spec))
}

pub(super) fn inspected_library_objects(
    engine: &MagicEngine,
    viewer: PlayerId,
) -> Option<(PlayerId, Vec<ObjectId>)> {
    let (player, spec) = pending_choice(engine)?;
    (engine.decision_authority(player) == Some(viewer)).then_some((player, spec.candidates))
}

pub(super) fn suspend(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    effect: EffectId,
    player: PlayerId,
    spec: ObjectGroupChoiceSpec,
) -> MagicOutcome {
    suspend_object_group_choice(
        engine,
        meta,
        player,
        InFlightSubject::SpecialAction(effect),
        spec,
    )
}

pub(super) fn resume(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    command: MagicCommand,
) -> MagicOutcome {
    let MagicCommand::ChooseObjectGroup {
        decision_id,
        decision_revision,
        ref objects,
    } = command
    else {
        return faulted(EngineFault::DecisionRouting);
    };
    let (key, stored) = match engine.stored_resume(meta, &command) {
        Ok(found) => found,
        Err(outcome) => return *outcome,
    };
    let stored = stored.clone();
    if let Err(code) = engine.validate_meta(meta) {
        return rejected(code);
    }
    let Some(cursor) = engine.in_flight.as_ref() else {
        return rejected(CommandRejection::NoPendingDecision);
    };
    let Some(effect) = super::resolution_evaluation::replacement_effect(engine, cursor) else {
        return rejected(CommandRejection::IllegalObjectDecision);
    };
    let Some((player, expected)) = current_choice(engine, effect) else {
        return rejected(CommandRejection::IllegalObjectDecision);
    };
    let stage_matches = matches!(
        &cursor.stage,
        InFlightStage::ObjectGroupChoice {
            source,
            kind,
            minimum,
            maximum,
            ordered,
            candidates,
        } if *source == expected.source
            && *kind == expected.kind
            && *minimum == expected.minimum
            && *maximum == expected.maximum
            && *ordered == expected.ordered
            && *candidates == expected.candidates
    );
    if !stage_matches
        || player != meta.player
        || !cursor.matches_resume_meta(meta)
        || cursor.decision_player != meta.player
        || cursor.decision != decision_id
        || cursor.decision_revision != decision_revision
        || cursor.validate_fence_in(engine).is_err()
        || super::resolution_evaluation::validate(engine, cursor).is_err()
    {
        return rejected(CommandRejection::IllegalObjectDecision);
    }
    let mut cursor = engine
        .in_flight
        .take()
        .expect("validated library selection");
    if let Err(error) = cursor.select_object_group(objects.clone()) {
        engine.in_flight = Some(cursor);
        return faulted(error);
    }
    engine.in_flight = Some(cursor);
    let outcome = super::resolution_evaluation::resume_draw(engine, stored.meta)
        .unwrap_or_else(|| engine.execute(stored.meta, &stored.command));
    engine.record_resumed_outcome(key, meta, command, outcome)
}

pub(super) fn clear_completed_cursor(engine: &mut MagicEngine) -> Option<InFlightAction> {
    if engine.in_flight.as_ref().is_some_and(|cursor| {
        matches!(
            cursor.stage,
            InFlightStage::ObjectGroupChoice {
                kind: ObjectGroupChoiceKind::LibrarySelection,
                ..
            }
        )
    }) {
        engine.in_flight.take()
    } else {
        None
    }
}

fn next_replacement(
    engine: &MagicEngine,
    plan: &BoundaryPlan,
) -> Option<(EffectId, PlayerId, i64)> {
    plan.draws
        .iter()
        .filter(|draw| draw.count > 0)
        .find_map(|draw| {
            engine.state.active_effects().find_map(|(effect, _)| {
                replacement(engine, effect)
                    .filter(|(player, _)| *player == draw.player)
                    .map(|(player, count)| (effect, player, count))
            })
        })
}

fn replacement(engine: &MagicEngine, effect: EffectId) -> Option<(PlayerId, i64)> {
    let value = engine.state.effects().get(effect)?;
    let EffectKind::Replacement(ReplacementEffect {
        proposal_kind: ProposalKind::Draw,
        predicate: None,
        priority: LIBRARY_SELECTION_DRAW_REPLACEMENT_CLASS,
        remaining: Some(remaining),
    }) = &value.kind
    else {
        return None;
    };
    if *remaining <= vizier_core::CheckedI64::ZERO
        || !duration_active(&engine.state, &value.duration)
        || !engine
            .pack
            .catalog()
            .program(value.program)
            .is_some_and(vizier_content_magic::is_library_selection_draw_replacement)
    {
        return None;
    }
    let [TypedValue::Integer(count)] = value.captured.as_slice() else {
        return None;
    };
    let player = value.controller?;
    (count.get() > 0).then_some((player, count.get()))
}

fn choice_spec(engine: &MagicEngine, player: PlayerId, count: i64) -> ObjectGroupChoiceSpec {
    let library = engine.location(ZoneKind::Library, Some(player));
    let requested = usize::try_from(count).unwrap_or(usize::MAX);
    let candidates = engine
        .objects_in(library)
        .iter()
        .rev()
        .take(requested)
        .copied()
        .collect();
    ObjectGroupChoiceSpec {
        source: None,
        kind: ObjectGroupChoiceKind::LibrarySelection,
        minimum: 1,
        maximum: 1,
        ordered: false,
        candidates,
    }
}

fn apply_replacement(
    engine: &MagicEngine,
    plan: &mut BoundaryPlan,
    effect: EffectId,
    candidates: &[ObjectId],
    selected: Option<ObjectId>,
) -> Result<(), EngineFault> {
    let before_effect = engine
        .state
        .effects()
        .get(effect)
        .cloned()
        .ok_or(EngineFault::InvalidInFlightChoices)?;
    let controller = before_effect.controller.ok_or(EngineFault::DrawPlayer)?;
    let mut events = vec![MagicEventKind::EffectRemoved {
        effect,
        before: Box::new(before_effect),
    }];
    let Some(selected) = selected else {
        plan.before.splice(0..0, events);
        return Ok(());
    };
    if !candidates.contains(&selected) {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    let unchosen = candidates
        .iter()
        .copied()
        .filter(|candidate| *candidate != selected)
        .collect::<Vec<_>>();
    let randomized = if unchosen.len() > 1 {
        let rng_before = engine.state.rng;
        let (randomized, rng_after, draws) =
            super::random_discard::select(unchosen.clone(), unchosen.len(), rng_before)?;
        let library = engine.location(ZoneKind::Library, Some(controller));
        events.push(MagicEventKind::RegionRandomSelection(Box::new(
            RegionRandomSelectionEvent {
                game: engine.state.active_game_id(),
                region: library.region,
                candidates: unchosen,
                selected: randomized.clone(),
                rng_before,
                rng_after,
                draws,
            },
        )));
        randomized
    } else {
        unchosen
    };
    if candidates.len() > 1 {
        let library = engine.location(ZoneKind::Library, Some(controller));
        let region = engine
            .active_game()
            .regions
            .get(library.region)
            .ok_or(EngineFault::DrawPlayer)?;
        let affected = candidates.iter().copied().collect::<BTreeSet<_>>();
        let mut after = randomized;
        after.extend(
            region
                .loose_objects
                .iter()
                .copied()
                .filter(|object| !affected.contains(object)),
        );
        after.push(selected);
        events.push(MagicEventKind::RegionReordered(RegionReorderEvent {
            game: engine.state.active_game_id(),
            region: library.region,
            before: region.loose_objects.to_vec(),
            after,
            affected: candidates.to_vec(),
            before_identity_epoch: region.identity_epoch,
            after_identity_epoch: region
                .identity_epoch
                .checked_add(1)
                .ok_or(EngineFault::ProgramEvaluation)?,
        }));
    }
    plan.before.splice(0..0, events);
    Ok(())
}
