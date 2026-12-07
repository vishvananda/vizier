use vizier_core::{ObjectId, PlayerId};

use crate::game::command::rejected;
use crate::game::in_flight::InFlightSubject;
use crate::game::{CommandRejection, EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::ModeId;

pub(in crate::game) fn spell_menu(
    engine: &MagicEngine,
    object: ObjectId,
) -> Option<(PlayerId, &vizier_content_magic::ModeChoiceDefinition)> {
    let spell = engine.rules_query().stack_spell(object)?;
    let definition = engine.spell_ability(object)?;
    if !definition.chooses_modes_on_resolution() || !spell.choices.modes.is_empty() {
        return None;
    }
    Some((spell.controller, definition.mode_choice.as_deref()?))
}

pub(in crate::game) fn spell_contract(
    engine: &MagicEngine,
    object: ObjectId,
    decision_player: PlayerId,
) -> Result<(u32, u32, Vec<ModeId>), EngineFault> {
    if let Some((player, choice)) = spell_menu(engine, object) {
        if player != decision_player {
            return Err(EngineFault::InvalidInFlightModes);
        }
        return Ok((
            u32::from(choice.minimum),
            u32::from(choice.maximum),
            choice
                .modes
                .iter()
                .map(|mode| ModeId(mode.ordinal))
                .collect(),
        ));
    }
    let Some((player, choice)) = crate::game::entry_characteristics::choice(engine, object) else {
        return Err(EngineFault::InvalidInFlightModes);
    };
    if player != decision_player {
        return Err(EngineFault::InvalidInFlightModes);
    }
    Ok((
        1,
        1,
        (1..=choice.options.len())
            .map(|ordinal| ModeId(u32::try_from(ordinal).expect("bounded mode ordinal")))
            .collect(),
    ))
}

pub(super) fn choose(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    subject: InFlightSubject,
    selections: &[ModeId],
) -> Option<MagicOutcome> {
    if let InFlightSubject::ResolutionAbility(object) = subject {
        return crate::game::triggers::choose_activated_resolution_mode(
            engine, meta, object, selections,
        );
    }
    let InFlightSubject::ResolutionSpell(object) = subject else {
        return None;
    };
    let [selected] = selections else {
        return Some(rejected(CommandRejection::IllegalModeDecision));
    };
    let is_program_mode = spell_menu(engine, object).is_some();
    let suspended = engine.in_flight.take();
    let outcome = if is_program_mode {
        crate::game::resolution_evaluation::begin_after_spell_mode(engine, meta, object, *selected)
    } else if crate::game::mutate::is_mutating(engine.rules_query(), object) {
        crate::game::mutate::finish(engine, meta, object, *selected)
    } else {
        crate::game::entry_characteristics::finish(engine, meta, object, *selected)
    };
    if (is_program_mode && outcome.refused())
        || (!is_program_mode
            && !crate::game::entry_values::retain_origin(engine, suspended.as_ref())
            && !outcome.accepted_boundary())
    {
        engine.in_flight = suspended;
    }
    Some(outcome)
}
