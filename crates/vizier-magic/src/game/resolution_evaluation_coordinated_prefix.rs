//! Replay public group answers without staging the final tap/destruction plan.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeSet;

use super::coordinated_land_selection::{self, receipts};
use crate::game::in_flight::{ObjectGroupChoiceSpec, ObjectGroupSelection};
use crate::game::{EngineFault, MagicEngine};
use crate::state::{
    CoordinatedLandSelectionPhase, EvaluationRequest, EvaluationValue, MagicState,
    ProgramEvaluation,
};
use vizier_core::{ObjectId, PlayerId};

pub(in crate::game) fn rebuild(
    engine: &MagicEngine,
    object: ObjectId,
    chooser: PlayerId,
    prior: &[ObjectGroupSelection],
) -> Result<(ProgramEvaluation, Vec<PlayerId>), EngineFault> {
    if prior.len() > 64 {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    let mut evaluation = super::request_prefix::rebuild_coordinated_group(engine, object)?;
    let before_batch = receipts::before_batch(engine, object)?;
    let mut players = Vec::with_capacity(prior.len());
    for (index, selection) in prior.iter().enumerate() {
        let (player, expected) = next(
            engine,
            object,
            &mut evaluation,
            before_batch.as_ref(),
            &prior[..index],
        )?;
        if !expected.same_selection_domain(&selection.choice)
            || !valid_answer(&expected, &selection.objects)
        {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        players.push(player);
        super::coordinated_land_selection::apply_answer(&mut evaluation, &selection.objects)?;
    }
    if next(
        engine,
        object,
        &mut evaluation,
        before_batch.as_ref(),
        prior,
    )?
    .0 != chooser
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    super::request::validate(engine, &evaluation)?;
    Ok((evaluation, players))
}

/// The live request retains its participant list across concession. A root
/// rebuilt from the current position sees only the remaining participants.
pub(super) fn equivalent_after_departure(
    engine: &MagicEngine,
    rebuilt: &ProgramEvaluation,
    retained: &ProgramEvaluation,
) -> bool {
    if !matches!(
        rebuilt.requests.front(),
        Some(EvaluationRequest::CoordinatedLandSelection(_))
    ) {
        return false;
    }
    let mut normalized = retained.clone();
    let Some(EvaluationRequest::CoordinatedLandSelection(request)) =
        normalized.requests.front_mut()
    else {
        return false;
    };
    let query = engine.rules_query();
    let previous = request.players.clone();
    request
        .players
        .retain(|player| query.player_is_playing(*player));
    if request.players == previous {
        return false;
    }
    let position = match &mut request.phase {
        CoordinatedLandSelectionPhase::Tap { player }
        | CoordinatedLandSelectionPhase::ChoosePlains { player, .. } => player,
    };
    let Some(earlier) = previous.get(..*position as usize) else {
        return false;
    };
    let Ok(position_in_active_players) = u32::try_from(
        earlier
            .iter()
            .filter(|player| query.player_is_playing(**player))
            .count(),
    ) else {
        return false;
    };
    *position = position_in_active_players;
    for value in normalized
        .continuation
        .registers
        .values
        .iter_mut()
        .flatten()
    {
        if let EvaluationValue::PlayerSet(players) = value
            && *players == previous
        {
            players.clone_from(&request.players);
        }
    }
    &normalized == rebuilt
}

pub(super) fn rebuild_surviving_taps(
    engine: &MagicEngine,
    object: ObjectId,
    mut answers: std::collections::BTreeMap<PlayerId, Vec<ObjectId>>,
) -> Result<(ProgramEvaluation, Vec<ObjectGroupSelection>), EngineFault> {
    let mut evaluation = super::request_prefix::rebuild_coordinated_group(engine, object)?;
    let before_batch = receipts::before_batch(engine, object)?;
    let query = engine
        .query_environment()
        .query(before_batch.as_ref().unwrap_or(&engine.state));
    let mut groups = Vec::new();
    loop {
        let Some(EvaluationRequest::CoordinatedLandSelection(request)) =
            evaluation.requests.front_mut()
        else {
            return Err(EngineFault::InvalidInFlightCursor);
        };
        let Some((player, choice)) = coordinated_land_selection::next_tap_choice(query, request)?
        else {
            if answers.values().any(|selected| !selected.is_empty())
                || !receipts::applied(engine, object, &request.tapped)?
            {
                return Err(EngineFault::InvalidInFlightChoices);
            }
            return Ok((evaluation, groups));
        };
        let objects = answers
            .remove(&player)
            .ok_or(EngineFault::InvalidInFlightChoices)?;
        if !valid_answer(&choice, &objects) {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        coordinated_land_selection::apply_answer(&mut evaluation, &objects)?;
        groups.push(ObjectGroupSelection { choice, objects });
    }
}

fn next(
    engine: &MagicEngine,
    object: ObjectId,
    evaluation: &mut ProgramEvaluation,
    before_batch: Option<&MagicState>,
    prior: &[ObjectGroupSelection],
) -> Result<(PlayerId, ObjectGroupChoiceSpec), EngineFault> {
    let Some(EvaluationRequest::CoordinatedLandSelection(request)) =
        evaluation.requests.front_mut()
    else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    let query = engine
        .query_environment()
        .query(before_batch.unwrap_or(&engine.state));
    if let Some(choice) = coordinated_land_selection::next_tap_choice(query, request)? {
        return Ok(choice);
    }
    if receipts::applied(engine, object, &request.tapped)? == request.tapped.is_empty() {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    let land = coordinated_land_selection::named_land_type(engine, object)?;
    if let Some(choice) =
        coordinated_land_selection::next_land_choice(engine.rules_query(), request, land)?
    {
        return Ok(choice);
    }
    coordinated_land_selection::replacement_choice(engine, request, prior, land)?
        .ok_or(EngineFault::InvalidInFlightChoices)
}

fn valid_answer(choice: &ObjectGroupChoiceSpec, objects: &[ObjectId]) -> bool {
    objects.len() >= usize::try_from(choice.minimum).unwrap_or(usize::MAX)
        && objects.len() <= usize::try_from(choice.maximum).unwrap_or(usize::MAX)
        && objects.iter().collect::<BTreeSet<_>>().len() == objects.len()
        && objects
            .iter()
            .all(|object| choice.candidates.contains(object))
}
