//! Definition replacement is admission of a new authored root, not gameplay.
use super::{PositionDraft, PositionEditError, rebase};
use crate::state::{CardSubstrate, ComponentArrangement, ObjectRole, Representation};
use crate::{CardPack, DefinitionId, MagicEngine};
use std::collections::BTreeMap;
use std::sync::Arc;
use vizier_core::MatchId;

impl PositionDraft {
    /// Create an isolated root using an append-only pack and local replacements.
    /// Captured copies, LKI and historical programs retain their original values.
    ///
    /// # Errors
    /// Refuses stale requests, relinked content, announced work, compound faces
    /// and any state the normal native admission cannot validate.
    pub fn replace_definitions(
        &self,
        revision: u64,
        pack: CardPack,
        replacements: &[(DefinitionId, DefinitionId)],
        match_id: MatchId,
    ) -> Result<MagicEngine, PositionEditError> {
        if revision != self.revision {
            return Err(PositionEditError::StaleRevision);
        }
        if match_id == self.source_match || match_id == MatchId([0; 16]) {
            return Err(PositionEditError::InvalidFork);
        }
        let prior = &self.engine.pack;
        if !pack.catalog().extends_without_relinking(prior.catalog())
            || pack.ruleset().version() != prior.ruleset().version()
            || pack.ruleset().native_registry() != prior.ruleset().native_registry()
            || pack.ruleset().capabilities() != prior.ruleset().capabilities()
            || prior.ruleset().semantics().iter().any(|entry| {
                pack.ruleset().semantic(entry.namespace, &entry.external_id) != Some(entry)
            })
        {
            return Err(PositionEditError::DefinitionPackRelinked);
        }
        let mapping = replacements.iter().copied().collect::<BTreeMap<_, _>>();
        if mapping.len() != replacements.len() || mapping.len() > 256 {
            return Err(PositionEditError::Bounds);
        }
        for (&old, &new) in &mapping {
            let old = prior.get(old).ok_or(PositionEditError::MissingDefinition)?;
            let new = pack.get(new).ok_or(PositionEditError::MissingDefinition)?;
            if new.local_id.is_none() || old.faces.len() != 1 || new.faces.len() != 1 {
                return Err(PositionEditError::DefinitionShapeUnsupported);
            }
        }
        let flow = self.engine.active_flow();
        if !self
            .engine
            .active_game()
            .regions
            .get(flow.stack.region)
            .is_some_and(|r| r.loose_objects.is_empty())
            || !flow.pending_triggers.is_empty()
        {
            return Err(PositionEditError::DefinitionPendingWork);
        }
        // A lower merged/mutated component can be affected even when the top
        // card's definition is unchanged. Refuse before touching any component.
        for (_, object) in self.engine.state.objects().iter() {
            let Representation::CardLike(card) = &object.representation else {
                continue;
            };
            if card.components().iter().any(|id| {
                self.engine
                    .state
                    .components
                    .get(*id)
                    .is_some_and(|component| mapping.contains_key(&component.definition))
            }) && !matches!(
                card.substrate,
                CardSubstrate::Components {
                    arrangement: ComponentArrangement::Single { .. },
                    ..
                }
            ) {
                return Err(PositionEditError::DefinitionShapeUnsupported);
            }
        }
        let mut engine = self.engine.clone();
        let ids = engine
            .state
            .objects()
            .iter()
            .map(|(id, _)| id)
            .collect::<Vec<_>>();
        for id in ids {
            let objects = engine.state.objects_mut();
            let object = objects
                .get_mut(id)
                .ok_or(PositionEditError::MissingObject)?;
            let Representation::CardLike(card) = &mut object.representation else {
                continue;
            };
            let CardSubstrate::Components {
                definition,
                arrangement,
                ..
            } = &mut card.substrate
            else {
                continue;
            };
            let Some(&replacement) = mapping.get(definition) else {
                continue;
            };
            if !matches!(arrangement, ComponentArrangement::Single { .. })
                || !matches!(object.role, ObjectRole::ZoneCard | ObjectRole::Permanent(_))
            {
                return Err(PositionEditError::DefinitionShapeUnsupported);
            }
            *definition = replacement;
            card.face.face = pack
                .get(replacement)
                .ok_or(PositionEditError::MissingDefinition)?
                .default_face;
        }
        for (_, component) in Arc::make_mut(&mut engine.state.components).iter_mut() {
            if let Some(&replacement) = mapping.get(&component.definition) {
                component.definition = replacement;
            }
        }
        engine.state.header.match_id = match_id;
        engine.state.header.cardpack_hash = pack.canonical_hash();
        engine.state.header.ruleset_hash = pack.ruleset().hash();
        engine.state.rng = engine.state.rng.for_match_fork(match_id);
        rebase(&mut engine);
        // Rebuild all pack-derived caches through the normal restoration owner.
        let engine = MagicEngine::from_serialization_record(pack, engine.serialization_record())
            .map_err(|_| PositionEditError::InvalidPosition)?;
        super::SemanticSetup::new(engine)
            .and_then(super::SemanticSetup::finish_at_observed_boundary)
            .map_err(|_| PositionEditError::InvalidPosition)
    }
}
