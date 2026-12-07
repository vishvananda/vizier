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
    super::blitz::append_entry(engine, spell, permanent, mutations)?;
    super::dash::append_entry(engine, spell, permanent, mutations)?;
    super::flash_cleanup::append_entry(engine, spell, permanent, mutations)?;
    super::kicked_entry::append_keywords(engine, spell, permanent, abilities, mutations)?;
    if let Some(event) = super::warp::entry_schedule(engine, spell, permanent)? {
        mutations.push(event);
    }
    for effect in effects {
        let ProgramEffect::LifeChange { player, amount } = effect else {
            return Err(EngineFault::ProgramEvaluation);
        };
        super::trigger_effect::push_life_change(engine.rules_query(), mutations, player, amount)?;
    }
    Ok(())
}
