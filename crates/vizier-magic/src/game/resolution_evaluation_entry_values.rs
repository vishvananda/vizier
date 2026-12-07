//! Apply ordered as-enters choices to permanents introduced by resolving effects.
use crate::cardpack::EntryValueChoice;
use crate::game::in_flight::{EntryValueProgress, InFlightAction, InFlightStage};
use crate::game::{EngineFault, MagicEngine, MagicOutcome};
use crate::state::{DesignationState, EntryIntegerInstruction, EvaluationRequest, TypedValue};
use vizier_content_magic::EntryValueKind;
use vizier_core::{ObjectId, PlayerId};

pub(super) struct Choice {
    object: ObjectId,
    player: PlayerId,
    pub(super) declarations: Vec<EntryValueChoice>,
    designations: Vec<DesignationState>,
    tribute: bool,
}

pub(super) fn choice(view: &MagicEngine, request: &EntryIntegerInstruction) -> Option<Choice> {
    let mut found = None;
    super::inspect(&request.mutations, &mut |operand| {
        let object = operand.object();
        if found.is_some()
            || request
                .values
                .iter()
                .any(|(answered, _)| *answered == object)
        {
            return Ok(());
        }
        if let Some((player, abilities)) = operand.entry(view) {
            let tribute = crate::game::tribute::amount(&view.pack, &abilities).is_some();
            let declarations = if tribute {
                vec![EntryValueChoice::Value(EntryValueKind::Opponent)]
            } else {
                view.pack.entry_value_choices(&abilities)
            };
            let needs_answer = declarations
                .iter()
                .any(|choice| choice.kind() != EntryValueKind::Opponent)
                || !declarations.is_empty()
                    && !crate::game::entry_values::opponents(view, player).is_empty();
            if needs_answer {
                found = Some(Choice {
                    object,
                    player,
                    declarations,
                    designations: operand.read_designations().to_vec(),
                    tribute,
                });
            }
        }
        Ok(())
    })
    .ok()?;
    found
}

pub(in crate::game) fn declarations(
    view: &MagicEngine,
    object: ObjectId,
) -> Option<(PlayerId, Vec<EntryValueChoice>)> {
    if let Some(cursor) = &view.in_flight
        && cursor.subject.object() == object
        && let Some(EvaluationRequest::EntryInteger(request)) =
            cursor.evaluation.as_ref().and_then(|e| e.requests.front())
        && let Some(choice) = choice(view, request)
    {
        return Some((choice.player, choice.declarations));
    }
    let ability = view.rules_query().resolution_ability(object)?;
    let pair = crate::game::meld::printed_pair(view.rules_query(), ability.definition)?;
    let abilities = view
        .pack
        .abilities(pair.result)
        .iter()
        .map(|ability| ability.id)
        .collect::<Vec<_>>();
    Some((
        ability.controller,
        view.pack.entry_value_choices(&abilities),
    ))
}

pub(super) fn stage(
    view: &MagicEngine,
    request: &EntryIntegerInstruction,
) -> Option<(PlayerId, InFlightStage)> {
    let Choice {
        player,
        declarations,
        designations,
        ..
    } = choice(view, request)?;
    let chosen = declarations
        .iter()
        .take_while(|choice| {
            choice.kind() == EntryValueKind::Opponent
                && crate::game::entry_values::opponents(view, player).is_empty()
        })
        .map(|_| None)
        .collect::<Vec<_>>();
    Some((
        player,
        InFlightStage::EntryValues(Box::new(EntryValueProgress {
            chosen,
            copy: None,
            designations,
            copy_sources: Vec::new(),
        })),
    ))
}

pub(super) fn answer(
    view: &MagicEngine,
    request: &mut EntryIntegerInstruction,
    chosen: &[Option<TypedValue>],
) -> Result<(), EngineFault> {
    let Choice {
        object,
        player,
        declarations,
        mut designations,
        tribute,
    } = choice(view, request).ok_or(EngineFault::InvalidInFlightCursor)?;
    crate::game::entry_values::validate_answers(view, player, &declarations, chosen)?;
    if chosen.len() != declarations.len() {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    if tribute {
        let [Some(TypedValue::Player(opponent))] = chosen else {
            return Err(EngineFault::InvalidInFlightChoices);
        };
        let mut designation = crate::game::entry_stored_integer::designation(
            view,
            vizier_content_magic::tribute::OPPONENT_SLOT,
            0.into(),
        );
        designation.kind = crate::state::CHOSEN_PLAYER_DESIGNATION;
        designation.value = TypedValue::Player(*opponent);
        designations.push(designation);
    } else {
        designations = crate::game::entry_values::stored_values(
            view,
            &declarations,
            chosen.to_vec(),
            designations,
        )?;
    }
    super::visit(&mut request.mutations, &mut |mut operand| {
        if operand.object() == object {
            operand.designations().clone_from(&designations);
        }
        Ok(())
    })?;
    request.values.push((object, chosen.to_vec()));
    Ok(())
}

pub(in crate::game) fn finish(
    view: &mut MagicEngine,
    cursor: &InFlightAction,
    chosen: &[Option<TypedValue>],
) -> MagicOutcome {
    let Some(mut evaluation) = cursor.evaluation.clone() else {
        return crate::game::command::faulted(EngineFault::InvalidInFlightCursor);
    };
    let Some(EvaluationRequest::EntryInteger(request)) = evaluation.requests.front_mut() else {
        return crate::game::command::faulted(EngineFault::InvalidInFlightCursor);
    };
    if let Err(error) = answer(view, request, chosen) {
        return crate::game::command::faulted(error);
    }
    if crate::game::tribute::is_spell_request(view, cursor.subject.object(), request) {
        return crate::game::tribute::advance_spell(view, cursor, evaluation);
    }
    view.in_flight = Some(cursor.clone());
    super::super::run(view, cursor.meta, cursor.subject.object(), evaluation, None)
}

pub(super) fn validate(
    view: &MagicEngine,
    cursor: &InFlightAction,
    request: &EntryIntegerInstruction,
) -> Result<(), EngineFault> {
    let Choice {
        player,
        declarations,
        designations,
        ..
    } = choice(view, request).ok_or(EngineFault::InvalidInFlightCursor)?;
    let InFlightStage::EntryValues(progress) = &cursor.stage else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    if cursor.decision_player != player
        || progress.copy.is_some()
        || progress.designations != designations
        || progress.chosen.len() >= declarations.len()
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    crate::game::entry_values::validate_answers(view, player, &declarations, &progress.chosen)
}

pub(in crate::game) fn prepared_stage(
    view: &MagicEngine,
    evaluation: &crate::state::ProgramEvaluation,
) -> Result<InFlightStage, EngineFault> {
    let Some(EvaluationRequest::EntryInteger(request)) = evaluation.requests.front() else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    stage(view, request)
        .map(|(_, stage)| stage)
        .ok_or(EngineFault::InvalidInFlightCursor)
}
