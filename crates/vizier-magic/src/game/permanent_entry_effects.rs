//! Append resolution-time entry effects to the same atomic boundary as entry.
use super::{EngineFault, MagicEngine, evaluator::ProgramEffect};
use crate::state::MagicEventKind;
use vizier_core::ObjectId;

pub(super) fn append(
    engine: &MagicEngine,
    spell: ObjectId,
    permanent: ObjectId,
    abilities: &[vizier_content_magic::AbilityDefId],
    effects: Vec<ProgramEffect>,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    if let Some(crate::state::ObjectRole::Spell(spell_state)) =
        engine.state.objects().get(spell).map(|object| &object.role)
    {
        if spell_state.cast_via == crate::state::CastMethod::Alternative(super::blitz::BLITZ_CAST) {
            super::blitz::append_entry(engine, spell, permanent, mutations)?;
        }
        if spell_state.cast_via == crate::state::CastMethod::Alternative(super::dash::DASH_CAST) {
            super::dash::append_entry(engine, spell, permanent, mutations)?;
        }
        if spell_state.choices.cast_outside_sorcery_timing.is_outside()
            && spell_state.cast_via != crate::state::CastMethod::Copy
        {
            super::flash_cleanup::append_entry(engine, spell, permanent, mutations)?;
        }
        if spell_state.choices.times_kicked > 0 {
            super::kicked_entry::append_grants(engine, spell, permanent, abilities, mutations)?;
        }
        if spell_state.choices.warped == crate::state::WarpCost::Paid
            && let Some(event) = super::warp::entry_schedule(engine, spell, permanent)?
        {
            mutations.push(event);
        }
    }
    for effect in effects {
        let ProgramEffect::LifeChange { player, amount } = effect else {
            return Err(EngineFault::ProgramEvaluation);
        };
        super::trigger_effect::push_life_change(engine.rules_query(), mutations, player, amount)?;
    }
    Ok(())
}
