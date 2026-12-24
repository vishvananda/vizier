//! Keyword phasing is simultaneous and precedes untap queries (CR 702.26).

use vizier_content_magic::GrantedKeyword;
use vizier_core::PlayerId;

use super::{EngineFault, MagicEngine, query::RulesQuery};
use crate::state::{MagicEventKind, MagicState, ObjectRole, ZoneKind};

pub(super) fn untap_mutations(
    engine: &MagicEngine,
    state: &MagicState,
    player: PlayerId,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let query = RulesQuery::new(state, &engine.pack, &engine.characteristic_rules);
    let mut targets = Vec::new();
    // Select before applying either direction: a permanent phasing in cannot
    // phase out again during this same untap step. Phased-out permanents use
    // the existing return marker, including indirectly phased attachments.
    if query
        .pack
        .catalog()
        .registries
        .keywords
        .id_for(GrantedKeyword::Phasing.oracle_name())
        .is_some()
    {
        for object in query.battlefield_ability_sources(query.location(ZoneKind::Battlefield, None))
        {
            if matches!(query.object(*object).map(|object| &object.role),
                Some(ObjectRole::Permanent(permanent)) if !permanent.phased_out)
                && query.controller(*object) == Some(player)
                && query.object_has_keyword(*object, GrantedKeyword::Phasing)?
            {
                targets.push(*object);
            }
        }
    }
    let mut mutations = super::phasing::next_turn_phase_in_mutations(state, player)?;
    super::phasing_prohibition::withhold_phase_ins(query, &mut mutations)?;
    if !targets.is_empty() {
        mutations.extend(super::phasing::phase_out_until_next_turn_for_state(
            engine, state, &targets, player,
        )?);
    }
    Ok(mutations)
}

#[cfg(test)]
#[path = "phasing_keyword_tests.rs"]
pub(super) mod tests;
