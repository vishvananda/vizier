use vizier_content_magic::{BasicLandType, EntryValueKind};
use vizier_core::{DecisionId, ObjectId, PlayerId};

use super::command::{faulted, rejected};
use super::in_flight::{InFlightAction, InFlightStage, InFlightSubject};
use super::{
    CommandRejection, EngineFault, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
    PendingBasicLandTypeDecision, PendingModeDecision, PendingTargetDecision,
};
use crate::cardpack::EntryValueChoice;
use crate::state::{
    CHOSEN_BASIC_LAND_TYPE_DESIGNATION, CHOSEN_CARD_TYPE_DESIGNATION, CHOSEN_COLOR_DESIGNATION,
    CHOSEN_PLAYER_DESIGNATION, Color, CopyState, DesignationOccurrenceId, DesignationState,
    Duration, MagicState, ModeId, ObjectRole, RuleTag, RulesSource, TypedValue,
};

#[path = "entry_creature_type.rs"]
pub(super) mod creature_type;

#[path = "entry_card_type.rs"]
pub(super) mod card_type;

#[path = "entry_values_validation.rs"]
mod validation;
pub(super) use validation::{validate, validate_answers};

pub(super) fn chosen_player(state: &MagicState, source: ObjectId) -> Option<PlayerId> {
    crate::state::chosen_player(state, source, 0)
}

pub(super) fn declarations(
    engine: &MagicEngine,
    object: ObjectId,
    copy: Option<&CopyState>,
) -> Option<(PlayerId, Vec<EntryValueChoice>)> {
    if let Some(declarations) =
        super::resolution_evaluation::entry_value_declarations(engine, object)
    {
        return copy.is_none().then_some(declarations);
    }
    let ObjectRole::Spell(spell) = &engine.state.objects().get(object)?.role else {
        return None;
    };
    if super::face_down_cast::is_face_down(engine, object) {
        return Some((spell.controller, Vec::new()));
    }
    let abilities = copy.map_or_else(
        || {
            engine.card_definition(object).map(|definition| {
                engine
                    .pack
                    .abilities(definition)
                    .iter()
                    .map(|ability| ability.id)
                    .collect()
            })
        },
        |copy| Some(copy.copiable.abilities.clone()),
    )?;
    let choices = engine.pack.entry_value_choices(&abilities);
    (choices.len() <= 16).then_some((spell.controller, choices))
}

pub(super) fn opponents(engine: &MagicEngine, player: PlayerId) -> Vec<PlayerId> {
    engine
        .participating_players()
        .into_iter()
        .filter(|candidate| super::query::players_are_opponents(&engine.state, player, *candidate))
        .collect()
}

pub(super) fn pending_declarations(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    progress: &super::in_flight::EntryValueProgress,
) -> Option<(PlayerId, Vec<EntryValueChoice>)> {
    if let InFlightSubject::PlayLand(object) = cursor.subject {
        return Some((
            cursor.decision_player,
            super::land_entry_values::choices(
                engine,
                object,
                cursor.cast_face,
                cursor.decision_player,
            )?,
        ));
    }
    declarations(engine, cursor.subject.object(), progress.copy.as_ref())
}

pub(super) fn current_kind(
    engine: &MagicEngine,
    in_flight: &InFlightAction,
) -> Option<EntryValueKind> {
    current_choice(engine, in_flight).map(EntryValueChoice::kind)
}

fn current_choice(engine: &MagicEngine, in_flight: &InFlightAction) -> Option<EntryValueChoice> {
    let InFlightStage::EntryValues(progress) = &in_flight.stage else {
        return None;
    };
    let (_, choices) = pending_declarations(engine, in_flight, progress)?;
    choices.get(progress.chosen.len()).copied()
}

fn basic_land_type_exclusion(
    choice: EntryValueChoice,
    previous: Option<&TypedValue>,
) -> Result<Option<BasicLandType>, ()> {
    match choice {
        EntryValueChoice::Value(EntryValueKind::BasicLandType) => Ok(None),
        EntryValueChoice::Value(_) => Err(()),
        EntryValueChoice::DifferentBasicLandType => {
            let Some(TypedValue::BasicLandType(land_type)) = previous else {
                return Err(());
            };
            Ok(Some(*land_type))
        }
    }
}

pub(super) fn is_pending(engine: &MagicEngine) -> bool {
    engine
        .in_flight
        .as_ref()
        .is_some_and(|value| matches!(value.stage, InFlightStage::EntryValues(_)))
}

pub(super) fn handles(engine: &MagicEngine, command: &MagicCommand) -> bool {
    is_pending(engine)
        && matches!(
            command,
            MagicCommand::ChooseModes { .. }
                | MagicCommand::ChooseTargets { .. }
                | MagicCommand::ChooseBasicLandType { .. }
                | MagicCommand::DecisionCancellation { .. }
        )
}

pub(super) fn start(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    controller: PlayerId,
    copy: Option<CopyState>,
    designations: Vec<DesignationState>,
    copy_sources: Vec<ObjectId>,
) -> MagicOutcome {
    let Some((player, choices)) = declarations(engine, object, copy.as_ref()) else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    if player != controller || engine.in_flight.is_some() {
        return faulted(EngineFault::InvalidInFlightCursor);
    }
    if choices.is_empty() {
        return engine.commit_permanent_entry(meta, object, controller, designations, copy);
    }
    let in_flight = match InFlightAction::for_entry_values(
        &engine.state,
        meta,
        object,
        controller,
        super::in_flight::EntryValueProgress {
            chosen: Vec::new(),
            copy,
            designations,
            copy_sources,
        },
    ) {
        Ok(value) => value,
        Err(error) => return faulted(error),
    };
    advance(engine, meta, in_flight, Vec::new(), &choices)
}

pub(super) fn resume(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    command: MagicCommand,
) -> MagicOutcome {
    let (key, _) = match engine.stored_resume(meta, &command) {
        Ok(found) => found,
        Err(outcome) => return *outcome,
    };
    if let Err(code) = engine.validate_meta(meta) {
        return rejected(code);
    }
    let Some(in_flight) = engine.in_flight.as_ref() else {
        return rejected(CommandRejection::NoPendingDecision);
    };
    let InFlightStage::EntryValues(progress) = &in_flight.stage else {
        return rejected(CommandRejection::IllegalTargetDecision);
    };
    let Some((_, choices)) = pending_declarations(engine, in_flight, progress) else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    let Some(choice) = choices.get(progress.chosen.len()).copied() else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    let kind = choice.kind();
    let answer = match (&command, kind) {
        (
            MagicCommand::ChooseTargets {
                decision_id,
                decision_revision,
                groups,
            },
            EntryValueKind::Opponent,
        ) => super::player_choice::selected_player(groups)
            .filter(|player| opponents(engine, in_flight.decision_player).contains(player))
            .map(|player| (*decision_id, *decision_revision, TypedValue::Player(player))),
        (
            MagicCommand::ChooseModes {
                decision_id,
                decision_revision,
                modes,
            },
            EntryValueKind::Color
            | EntryValueKind::ColorExceptWhite
            | EntryValueKind::ColorExceptBlue
            | EntryValueKind::ColorExceptBlack
            | EntryValueKind::ColorExceptRed
            | EntryValueKind::ColorExceptGreen,
        ) => {
            if let [mode] = modes.as_slice() {
                mode.0
                    .checked_sub(1)
                    .filter(|index| kind.excluded_color_index() != Some(*index as usize))
                    .and_then(|index| Color::ALL.get(index as usize))
                    .copied()
                    .map(|color| (*decision_id, *decision_revision, TypedValue::Color(color)))
            } else {
                None
            }
        }
        (
            MagicCommand::ChooseModes {
                decision_id,
                decision_revision,
                modes,
            },
            EntryValueKind::CreatureType,
        ) => creature_type::answer(engine, modes)
            .map(|value| (*decision_id, *decision_revision, value)),
        (
            MagicCommand::ChooseModes {
                decision_id,
                decision_revision,
                modes,
            },
            EntryValueKind::CardType,
        ) => {
            card_type::answer(engine, modes).map(|value| (*decision_id, *decision_revision, value))
        }
        (
            MagicCommand::ChooseBasicLandType {
                decision_id,
                decision_revision,
                land_type,
            },
            EntryValueKind::BasicLandType,
        ) => basic_land_type_exclusion(choice, progress.chosen.last().and_then(Option::as_ref))
            .ok()
            .filter(|excluded| *excluded != Some(*land_type))
            .map(|_| {
                (
                    *decision_id,
                    *decision_revision,
                    TypedValue::BasicLandType(*land_type),
                )
            }),
        _ => None,
    };
    let Some((decision, revision, answer)) = answer else {
        return rejected(CommandRejection::IllegalTargetDecision);
    };
    if !in_flight.matches_resume_meta(meta)
        || in_flight.decision_player != meta.player
        || decision != in_flight.decision
        || revision != in_flight.decision_revision
        || in_flight.validate_fence_in(engine).is_err()
        || validate(engine, in_flight).is_err()
    {
        return rejected(CommandRejection::IllegalTargetDecision);
    }
    let mut chosen = progress.chosen.clone();
    chosen.push(Some(answer));
    let suspended = engine
        .in_flight
        .take()
        .expect("validated entry continuation");
    let outcome = advance(engine, meta, suspended.clone(), chosen, &choices);
    if matches!(
        outcome,
        MagicOutcome::Rejected(_) | MagicOutcome::Faulted(_)
    ) && !is_pending(engine)
    {
        engine.in_flight = Some(suspended);
    }
    engine.record_resumed_outcome(key, meta, command, outcome)
}

pub(super) fn advance(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    mut in_flight: InFlightAction,
    mut chosen: Vec<Option<TypedValue>>,
    choices: &[EntryValueChoice],
) -> MagicOutcome {
    while choices.get(chosen.len()).map(|choice| choice.kind()) == Some(EntryValueKind::Opponent)
        && opponents(engine, in_flight.decision_player).is_empty()
    {
        chosen.push(None);
    }
    if chosen.len() == choices.len() {
        if in_flight.evaluation.as_ref().is_some_and(|evaluation| {
            matches!(
                evaluation.requests.front(),
                Some(crate::state::EvaluationRequest::EntryInteger(_))
            )
        }) {
            return super::resolution_evaluation::finish_entry_values(engine, &in_flight, &chosen);
        }
        let InFlightStage::EntryValues(progress) = &mut in_flight.stage else {
            unreachable!("entry continuation");
        };
        let designations = match stored_values(
            engine,
            choices,
            chosen,
            std::mem::take(&mut progress.designations),
        ) {
            Ok(value) => value,
            Err(error) => return faulted(error),
        };
        if let InFlightSubject::PlayLand(object) = in_flight.subject {
            if let Some(parent) = super::resolution_evaluation::exile_play::land_entry_parent(
                engine, &in_flight, object,
            ) {
                let origin = in_flight.meta;
                let face = in_flight.cast_face;
                engine.in_flight = Some(in_flight);
                return super::resolution_evaluation::exile_play::finish_land(
                    engine,
                    origin,
                    parent,
                    object,
                    face,
                    designations,
                );
            }
            if let Some(context) = super::controlled_play::land::entry_context(engine, &in_flight) {
                return super::controlled_play::land::finish(
                    engine,
                    in_flight.meta,
                    context,
                    object,
                    in_flight.cast_face,
                    designations,
                );
            }
            return super::land_entry_values::commit(
                engine,
                meta,
                object,
                in_flight.cast_face,
                designations,
            );
        }
        return engine.commit_permanent_entry(
            meta,
            in_flight.subject.object(),
            in_flight.decision_player,
            designations,
            progress.copy.take(),
        );
    }
    let InFlightStage::EntryValues(progress) = &in_flight.stage else {
        unreachable!("entry continuation");
    };
    if chosen != progress.chosen
        && let Err(error) = in_flight.advance_entry_values(chosen)
    {
        return faulted(error);
    }
    if let Err(error) = validate(engine, &in_flight) {
        return faulted(error);
    }
    let Some(outcome) = pending(engine, &in_flight) else {
        return faulted(EngineFault::DecisionRouting);
    };
    engine.in_flight = Some(in_flight);
    outcome
}

fn pending(engine: &MagicEngine, in_flight: &InFlightAction) -> Option<MagicOutcome> {
    let authority = engine.decision_authority(in_flight.decision_player)?;
    let choice = current_choice(engine, in_flight)?;
    let kind = choice.kind();
    Some(match kind {
        EntryValueKind::Opponent => MagicOutcome::Suspended(PendingTargetDecision {
            id: in_flight.decision,
            player: in_flight.decision_player,
            authority,
            spell: in_flight.subject.object(),
            expected_revision: in_flight.decision_revision,
            groups: vec![super::player_choice::pending_group(&opponents(
                engine,
                in_flight.decision_player,
            ))],
        }),
        EntryValueKind::Color
        | EntryValueKind::ColorExceptWhite
        | EntryValueKind::ColorExceptBlue
        | EntryValueKind::ColorExceptBlack
        | EntryValueKind::ColorExceptRed
        | EntryValueKind::ColorExceptGreen => MagicOutcome::SuspendedModes(PendingModeDecision {
            allow_repetition: false,
            id: in_flight.decision,
            player: in_flight.decision_player,
            authority,
            spell: in_flight.subject.object(),
            expected_revision: in_flight.decision_revision,
            minimum: 1,
            maximum: 1,
            modes: color_modes_for(kind),
        }),
        EntryValueKind::CreatureType => creature_type::pending(engine, in_flight, authority),
        EntryValueKind::CardType => card_type::pending(engine, in_flight, authority),
        EntryValueKind::BasicLandType => MagicOutcome::SuspendedBasicLandType(
            pending_basic_land_type(in_flight, authority, choice)?,
        ),
    })
}

pub(super) fn basic_land_type_decision(
    engine: &MagicEngine,
    in_flight: &InFlightAction,
) -> Option<PendingBasicLandTypeDecision> {
    let authority = engine.decision_authority(in_flight.decision_player)?;
    pending_basic_land_type(in_flight, authority, current_choice(engine, in_flight)?)
}

fn pending_basic_land_type(
    in_flight: &InFlightAction,
    authority: PlayerId,
    choice: EntryValueChoice,
) -> Option<PendingBasicLandTypeDecision> {
    let InFlightStage::EntryValues(progress) = &in_flight.stage else {
        return None;
    };
    Some(PendingBasicLandTypeDecision {
        id: in_flight.decision,
        player: in_flight.decision_player,
        authority,
        source: in_flight.subject.object(),
        expected_revision: in_flight.decision_revision,
        excluded: basic_land_type_exclusion(
            choice,
            progress.chosen.last().and_then(Option::as_ref),
        )
        .ok()?,
    })
}

impl MagicEngine {
    /// Reconstructs the pending typed entry request for checkpoint consistency checks.
    #[must_use]
    pub fn pending_entry_value_decision(&self) -> Option<MagicOutcome> {
        pending(self, self.in_flight.as_ref()?)
    }

    /// Resolve the human-readable vocabulary of a currently offered card-type
    /// entry choice without exposing catalog ordinals as source-language terms.
    #[must_use]
    pub fn pending_card_type_modes(&self, decision: DecisionId) -> Option<Vec<(ModeId, String)>> {
        let cursor = self.in_flight.as_ref()?;
        (cursor.decision == decision
            && current_kind(self, cursor) == Some(EntryValueKind::CardType))
        .then(|| card_type::options(self))
    }
}

pub(super) fn color_modes_for(kind: EntryValueKind) -> Vec<ModeId> {
    color_modes()
        .into_iter()
        .filter(|mode| kind.excluded_color_index() != Some((mode.0 - 1) as usize))
        .collect()
}

pub(super) fn color_modes() -> Vec<ModeId> {
    (1..=5).map(ModeId).collect()
}

pub(super) fn stored_values(
    engine: &MagicEngine,
    choices: &[EntryValueChoice],
    chosen: Vec<Option<TypedValue>>,
    mut designations: Vec<DesignationState>,
) -> Result<Vec<DesignationState>, EngineFault> {
    let mut next_id = designations
        .iter()
        .map(|value| value.id.0.checked_add(1))
        .collect::<Option<Vec<_>>>()
        .ok_or(EngineFault::ProgramEvaluation)?
        .into_iter()
        .max()
        .unwrap_or(engine.state.next_transaction.0);
    let (
        mut opponent_slot,
        mut color_slot,
        mut land_type_slot,
        mut creature_type_slot,
        mut card_type_slot,
    ) = (0, 0, 0, 0, 0);
    for (choice, value) in choices.iter().zip(chosen) {
        let domain = choice.kind();
        let rule = if domain == EntryValueKind::BasicLandType {
            RuleTag(47)
        } else {
            RuleTag(48)
        };
        let (kind, slot) = match domain {
            EntryValueKind::Opponent => (CHOSEN_PLAYER_DESIGNATION, &mut opponent_slot),
            EntryValueKind::Color
            | EntryValueKind::ColorExceptWhite
            | EntryValueKind::ColorExceptBlue
            | EntryValueKind::ColorExceptBlack
            | EntryValueKind::ColorExceptRed
            | EntryValueKind::ColorExceptGreen => (CHOSEN_COLOR_DESIGNATION, &mut color_slot),
            EntryValueKind::CreatureType => (
                crate::state::CHOSEN_CREATURE_TYPE_DESIGNATION,
                &mut creature_type_slot,
            ),
            EntryValueKind::CardType => (CHOSEN_CARD_TYPE_DESIGNATION, &mut card_type_slot),
            EntryValueKind::BasicLandType => {
                (CHOSEN_BASIC_LAND_TYPE_DESIGNATION, &mut land_type_slot)
            }
        };
        if let Some(value) = value {
            designations.push(DesignationState {
                id: DesignationOccurrenceId(next_id),
                kind,
                slot: *slot,
                value,
                source: RulesSource::Rule(rule),
                created_at: engine.state.next_timestamp,
                duration: Duration::Permanent,
            });
            next_id = next_id
                .checked_add(1)
                .ok_or(EngineFault::ProgramEvaluation)?;
        }
        *slot += 1;
    }
    Ok(designations)
}

/// A second entry decision remains part of the command that started resolution.
pub(super) fn retain_origin(engine: &mut MagicEngine, previous: Option<&InFlightAction>) -> bool {
    if let Some(next) = engine.in_flight.as_mut()
        && matches!(next.stage, InFlightStage::EntryValues(_))
        && let Some(previous) = previous
    {
        next.meta = MagicCommandMeta {
            base_revision: next.meta.base_revision,
            ..previous.meta
        };
        next.refresh_hash();
        true
    } else {
        false
    }
}
