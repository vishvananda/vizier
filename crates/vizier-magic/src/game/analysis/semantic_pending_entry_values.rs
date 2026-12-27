//! Public ordered entry-choice continuation export.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{CommandOrigin, Context, InFlightStage, InFlightSubject, MagicEngine, SimulationError};
use crate::game::in_flight::{EntryValueProgress, InFlightAction};
use crate::state::{ObjectReference, TypedValue};
use crate::{SemanticEntryValue, SemanticPendingEntryValues};
use vizier_core::ObjectId;
pub(in crate::game::analysis) fn pending_entry_values(
    engine: &MagicEngine,
    context: &Context,
) -> Result<Option<SemanticPendingEntryValues>, SimulationError> {
    let Some(cursor) = engine.in_flight.as_ref() else {
        return Ok(None);
    };
    let InFlightStage::EntryValues(progress) = &cursor.stage else {
        return Ok(None);
    };
    let effect_entry = crate::game::resolution_evaluation::entry_integer_pending(engine);
    // The question names a card that only its chooser may know yet.
    if crate::game::resolution_evaluation::entry_question_hidden_from(engine, context.view.viewer) {
        return Ok(None);
    }
    let object = match cursor.subject {
        InFlightSubject::ResolutionSpell(object) | InFlightSubject::PlayLand(object) => object,
        InFlightSubject::ResolutionAbility(object) | InFlightSubject::ReturnEntry(object)
            if effect_entry =>
        {
            object
        }
        InFlightSubject::Cast(_)
        | InFlightSubject::CastBack(_)
        | InFlightSubject::ActivatedAbility(_)
        | InFlightSubject::ResolutionAbility(_)
        | InFlightSubject::ReturnEntry(_)
        | InFlightSubject::SpecialAction(_)
        | InFlightSubject::TurnUntap(_)
        | InFlightSubject::CombatDamage
        | InFlightSubject::CombatDamageAssignment
        | InFlightSubject::CombatDeclaration
        | InFlightSubject::TurnBoundary
        | InFlightSubject::TriggerPlacement(_)
        | InFlightSubject::OpeningHand => return Ok(None),
    };
    let spell_copy = spell_copy(engine, cursor, progress);
    if engine.boundary_work.is_some()
        || (cursor.meta.origin != CommandOrigin::Player && !effect_entry)
        || (cursor.evaluation.is_some()
            && !effect_entry
            && !crate::game::resolution_evaluation::public_discover_cast(engine, cursor)
            && crate::game::resolution_evaluation::draw_cast::instruction(engine).is_none())
        || cursor.boundary_damage.is_some()
        || !cursor.activated_mana_abilities.is_empty()
        || !cursor.activated_special_mana.is_empty()
        || !cursor.object_group_selections.is_empty()
        || !cursor.discard_placement_selections.is_empty()
        || !cursor.rule_replacement_selections.is_empty()
        // The root reads the values of a copied spell from the spell itself.
        || (progress.copy.is_some()
            && spell_copy.is_none()
            && progress.copy.as_ref() != crate::game::entry_values::carried_copy(engine, object))
        || (!progress.designations.is_empty() && !effect_entry)
        || (!progress.chosen.is_empty()
            && engine.decision_authority(cursor.decision_player) != Some(context.view.viewer))
    {
        return Ok(None);
    }
    // The first answer of a land play may name the object that it copies.
    let copied = match (cursor.subject, progress.chosen.first()) {
        (
            InFlightSubject::PlayLand(_),
            Some(Some(TypedValue::Object(ObjectReference::Live(source)))),
        ) => Some(*source),
        _ => None,
    };
    let Ok(chosen) = progress
        .chosen
        .iter()
        .enumerate()
        .map(|(position, value)| {
            encode_choice(value.as_ref().filter(|_| position > 0 || copied.is_none()))
        })
        .collect()
    else {
        return Ok(None);
    };
    let history = if effect_entry {
        crate::game::resolution_evaluation::public_entry_history(engine, cursor)
            .map_err(|_| SimulationError::IncompleteKnowledge)?
    } else {
        crate::game::resolution_evaluation::entry_integer::EntryHistory::default()
    };
    let prior_choices = history
        .values
        .iter()
        .map(|value| encode_choice(value.as_ref()))
        .collect::<Result<Vec<_>, _>>()?;
    let land_play = matches!(cursor.subject, InFlightSubject::PlayLand(_));
    Ok(Some(SemanticPendingEntryValues {
        effect_entry,
        entry_integers: history.integers,
        prior_choices,
        land_play,
        land_face: land_play.then_some(cursor.cast_face).flatten(),
        land_copy: copied
            .or(spell_copy)
            .map(|source| context.bound_object(source))
            .transpose()?,
        spell: context.bound_object(object)?,
        command_player: cursor.meta.player,
        decision_player: cursor.decision_player,
        chosen,
    }))
}

/// The object that the copy of a resolving spell copies, while the entry asks
/// a question of that copy. Its controller chose the object, so the root
/// derives the copy from it again.
fn spell_copy(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    progress: &EntryValueProgress,
) -> Option<ObjectId> {
    let InFlightSubject::ResolutionSpell(object) = cursor.subject else {
        return None;
    };
    let copy = progress.copy.as_ref()?;
    let ObjectReference::Live(source) = copy.copied_from else {
        return None;
    };
    if source == object || !progress.copy_sources.is_empty() {
        return None;
    }
    let derived =
        crate::game::copy_entry::prepared_copy(engine, object, cursor.decision_player, &[source])?;
    (derived == *copy).then_some(source)
}

fn encode_choice(
    value: Option<&TypedValue>,
) -> Result<Option<SemanticEntryValue>, SimulationError> {
    value
        .map(|value| {
            SemanticEntryValue::from_typed(value).ok_or(SimulationError::IncompleteKnowledge)
        })
        .transpose()
}
