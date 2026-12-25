//! Playing the exact land named by an instruction while its spell resolves.
use super::{
    InstructionContext, finish_with_play, finish_without_cast, instruction_context, opening_events,
};
use crate::game::{
    CommandRejection, EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome,
    command::{InitialMutation, faulted, initial_mutations, rejected},
    entry_operations::{self, LandPlay},
    in_flight::{InFlightAction, InFlightStage, InFlightSubject},
    land_play_permission::{can_play_during_resolution, entry_events},
    resolution_evaluation::exile_play::faces,
    resolve::InstantResolutionEffects,
};
use crate::state::{
    CauseRef, DesignationState, GiftPromise, ModeId, ObjectReference, RulesSource, StackChoices,
};
use vizier_content_magic::{CardDefId, FaceDefId};
use vizier_core::{ObjectId, PlayerId, StateRevision};

pub(in crate::game) fn face_context(
    engine: &MagicEngine,
    subject: InFlightSubject,
    player: PlayerId,
    modes: &[ModeId],
) -> Option<InstructionContext> {
    let InFlightSubject::Cast(card) = subject else {
        return None;
    };
    let context = instruction_context(engine, card)?;
    (context.player == player && faces::public_mode_ids(modes)).then_some(context)
}

pub(in crate::game) fn expected_modes(
    engine: &MagicEngine,
    cursor: &InFlightAction,
) -> Option<Vec<ModeId>> {
    let InFlightStage::Modes { modes, gift, .. } = &cursor.stage else {
        return None;
    };
    let context = face_context(engine, cursor.subject, cursor.decision_player, modes)?;
    let card = cursor.subject.object();
    let legal = engine
        .card_definition(card)
        .is_some_and(|definition| faces::public_land_forms(&engine.pack, definition))
        && can_play_during_resolution(engine, context.player, card, None);
    Some(
        if legal
            && *gift == GiftPromise::Unannounced
            && cursor.cast_face.is_none()
            && cursor.cast_choices == StackChoices::default()
        {
            faces::LAND_FACE_MODES.to_vec()
        } else {
            Vec::new()
        },
    )
}

pub(super) fn choose(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    context: InstructionContext,
    card: ObjectId,
    definition: CardDefId,
) -> MagicOutcome {
    if !can_play_during_resolution(engine, context.player, card, None) {
        return finish_without_cast(
            engine,
            meta,
            context.instruction_source,
            context.controller,
            context.player,
        );
    }
    if !faces::public_land_forms(&engine.pack, definition) {
        return play(engine, meta, context, card, None, None);
    }
    let cursor = match InFlightAction::for_subject_modes_with_player(
        &engine.state,
        meta,
        InFlightSubject::Cast(card),
        context.player,
        1,
        1,
        faces::LAND_FACE_MODES.to_vec(),
    ) {
        Ok(cursor) => cursor,
        Err(error) => return faulted(error),
    };
    engine.in_flight = Some(cursor);
    engine.pending_mode_decision().map_or_else(
        || faulted(EngineFault::DecisionRouting),
        MagicOutcome::SuspendedModes,
    )
}

pub(in crate::game) fn finish_face(
    engine: &mut MagicEngine,
    choices: &[ModeId],
) -> Option<MagicOutcome> {
    let cursor = engine.in_flight.as_ref()?;
    let InFlightStage::Modes { modes, .. } = &cursor.stage else {
        return None;
    };
    let context = face_context(engine, cursor.subject, cursor.decision_player, modes)?;
    let [selection] = choices else {
        return Some(rejected(CommandRejection::IllegalModeDecision));
    };
    if !expected_modes(engine, cursor).is_some_and(|modes| modes.contains(selection)) {
        return Some(rejected(CommandRejection::IllegalModeDecision));
    }
    let card = cursor.subject.object();
    let face = if *selection == faces::LAND_FACE_MODES[1] {
        Some(
            engine
                .card_definition(card)
                .and_then(|card| engine.pack.modal_back_face(card))?,
        )
    } else {
        None
    };
    let before = engine.in_flight.take()?;
    let outcome = play(
        engine,
        before.meta,
        context,
        card,
        face,
        Some(before.decision_revision),
    );
    if outcome.refused() {
        engine.in_flight = Some(before);
    }
    Some(outcome)
}

pub(in crate::game) fn entry_context(
    engine: &MagicEngine,
    cursor: &InFlightAction,
) -> Option<InstructionContext> {
    let InFlightSubject::PlayLand(card) = cursor.subject else {
        return None;
    };
    let context = instruction_context(engine, card)?;
    (matches!(cursor.stage, InFlightStage::EntryValues(_))
        && cursor.evaluation.is_none()
        && context.player == cursor.decision_player
        && can_play_during_resolution(engine, context.player, card, cursor.cast_face))
    .then_some(context)
}

fn play(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    context: InstructionContext,
    card: ObjectId,
    face: Option<FaceDefId>,
    previous_revision: Option<StateRevision>,
) -> MagicOutcome {
    let Some(choices) =
        crate::game::land_entry_values::choices(engine, card, face, context.player, &[])
    else {
        return faulted(EngineFault::AbilityDefinition);
    };
    if choices.is_empty() {
        return finish(engine, meta, context, card, face, Vec::new(), None);
    }
    let mut cursor = match InFlightAction::for_land_entry_values(
        &engine.state,
        meta,
        context.player,
        card,
        face,
    ) {
        Ok(cursor) => cursor,
        Err(error) => return faulted(error),
    };
    if let Some(previous) = previous_revision {
        let Some(revision) = previous.0.checked_add(1) else {
            return faulted(EngineFault::DecisionRevisionOverflow);
        };
        cursor.decision_revision = StateRevision(revision);
        cursor.refresh_hash();
    }
    engine.in_flight = Some(cursor.clone());
    crate::game::entry_values::advance(engine, meta, cursor, Vec::new(), &choices)
}

pub(in crate::game) fn finish(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    context: InstructionContext,
    card: ObjectId,
    face: Option<FaceDefId>,
    designations: Vec<DesignationState>,
    copy: Option<&crate::state::CopyState>,
) -> MagicOutcome {
    let play = LandPlay {
        card,
        player: context.player,
        face,
        designations: &designations,
        copy,
    };
    match finish_after_operations(engine, meta, context, &play) {
        Ok(Some(outcome)) => return outcome,
        Ok(None) => {}
        Err(error) => return faulted(error),
    }
    let events = match entry_events(engine, context.player, card, face, designations, copy) {
        Ok(Some(events)) => events,
        Ok(None) => return faulted(EngineFault::ZoneChange),
        Err(error) => return faulted(error),
    };
    finish_with_play(
        engine,
        meta,
        context.instruction_source,
        context.controller,
        context.player,
        events,
    )
}

/// Finish with a land that runs an operation before it enters. `None` when it
/// has none.
fn finish_after_operations(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    context: InstructionContext,
    play: &LandPlay<'_>,
) -> Result<Option<MagicOutcome>, EngineFault> {
    let source = context.instruction_source;
    let opening = opening_events(engine, source, context.controller, context.player)?;
    let Some(land) = entry_operations::land_entry(
        engine,
        CauseRef::Command(meta.command_id),
        source,
        play,
        &[InitialMutation::Events(opening.clone())],
    )?
    else {
        return Ok(None);
    };
    let finish = engine.instant_finish_plan(
        source,
        InstantResolutionEffects {
            mutations: opening,
            ..InstantResolutionEffects::default()
        },
        land.entry,
    )?;
    let mut initial = initial_mutations(finish);
    // The operations follow what starts the resolution.
    initial.mutations.splice(1..1, land.operations);
    Ok(Some(engine.commit_prepared_initial(
        meta,
        RulesSource::Object(ObjectReference::Live(source)),
        initial,
        Some(engine.priority_starter()),
    )))
}

impl MagicEngine {
    /// The active instruction that authorizes this exact restored land play.
    #[doc(hidden)]
    #[must_use]
    pub fn controlled_land_play_instruction_source(&self, card: ObjectId) -> Option<ObjectId> {
        let cursor = self.in_flight.as_ref()?;
        if cursor.subject == InFlightSubject::PlayLand(card) {
            return entry_context(self, cursor).map(|context| context.instruction_source);
        }
        let InFlightStage::Modes { modes, .. } = &cursor.stage else {
            return None;
        };
        if cursor.subject != InFlightSubject::Cast(card)
            || expected_modes(self, cursor).as_deref() != Some(modes)
        {
            return None;
        }
        face_context(self, cursor.subject, cursor.decision_player, modes)
            .map(|context| context.instruction_source)
    }
}
