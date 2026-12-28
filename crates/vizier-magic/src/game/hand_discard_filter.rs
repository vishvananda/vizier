//! Magic vocabulary for the kernel's filtered region choice.
use super::{EngineFault, MagicEngine, evaluator::HandDiscardFilter};
use crate::state::{MagicEventKind, ObjectReference, RulesSource, ZoneKind};
use vizier_core::{ObjectId, PlayerId};

struct Rules<'a> {
    engine: &'a MagicEngine,
    filter: HandDiscardFilter,
}
impl vizier_engine::search_selection::SelectionRules<ObjectId> for Rules<'_> {
    type Error = EngineFault;
    fn eligible(&self, object: ObjectId) -> Result<bool, EngineFault> {
        use vizier_rules::RevealedHandSpellTypes;
        if self
            .engine
            .rules_query()
            .object(object)
            .is_none_or(crate::state::ObjectState::is_token)
        {
            return Ok(false);
        }
        if self.filter == HandDiscardFilter::ExcludedTypes(0) {
            return Ok(true);
        }
        let card_types = &self.engine.pack.catalog().registries.card_types;
        let current = self
            .engine
            .current_characteristics(object)
            .map_err(|_| EngineFault::Characteristics)?;
        let has_type = |name: &str| {
            card_types
                .id_for(name)
                .is_some_and(|id| current.type_line.card_types.contains(&id))
        };
        match self.filter {
            HandDiscardFilter::ExcludedTypes(mask)
                if mask == vizier_content_magic::PermanentType::Land.runtime_bit() =>
            {
                Ok(!has_type("Land"))
            }
            HandDiscardFilter::ExcludedTypes(_) => Err(EngineFault::InvalidResolutionEffect),
            HandDiscardFilter::SpellTypes(RevealedHandSpellTypes::Instant) => {
                Ok(has_type("Instant"))
            }
            HandDiscardFilter::SpellTypes(RevealedHandSpellTypes::Sorcery) => {
                Ok(has_type("Sorcery"))
            }
            HandDiscardFilter::SpellTypes(RevealedHandSpellTypes::InstantOrSorcery) => {
                Ok(has_type("Instant") || has_type("Sorcery"))
            }
        }
    }
}
pub(super) fn candidates(
    engine: &MagicEngine,
    player: PlayerId,
    filter: HandDiscardFilter,
) -> Result<Vec<ObjectId>, EngineFault> {
    vizier_engine::search_selection::candidates(
        &Rules { engine, filter },
        engine
            .objects_in(engine.location(ZoneKind::Hand, Some(player)))
            .iter()
            .copied(),
    )
}
pub(super) fn reveal(
    engine: &MagicEngine,
    source: ObjectId,
    player: PlayerId,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let query = engine.rules_query();
    let mut reveals = super::knowledge::objects_mutations(
        query,
        &RulesSource::Object(ObjectReference::Live(source)),
        &engine
            .active_game()
            .players
            .keys()
            .copied()
            .collect::<Vec<_>>(),
        engine.objects_in(engine.location(ZoneKind::Hand, Some(player))),
    )?;
    for event in &mut reveals {
        super::knowledge::record_observation(
            event,
            player,
            crate::state::CardObservation::Revealed,
        );
    }
    Ok(reveals)
}
