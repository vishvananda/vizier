//! Reuse identical printed inputs within one immutable source-index build.
use vizier_content_magic::{CardDefId, DefinitionCatalog, FaceDefId};
use vizier_core::ObjectId;

use super::{
    CharacteristicError, CharacteristicRules, MagicState, base_static_contribution_scopes,
};
use crate::state::{
    CardSubstrate, ComponentArrangement, ObjectRole, ObjectState, fast_hash::FastMap,
};

use super::Scopes;

#[derive(PartialEq, Eq, Hash)]
struct PrintedSourceKey {
    definition: CardDefId,
    face: FaceDefId,
    permanent: bool,
    region: Option<crate::state::RegionId>,
}

impl PrintedSourceKey {
    fn for_object(object: &ObjectState) -> Option<Self> {
        let permanent = match object.role {
            ObjectRole::Permanent(_) => true,
            ObjectRole::ZoneCard => false,
            ObjectRole::Spell(_)
            | ObjectRole::StackAbility(_)
            | ObjectRole::InherentAbility(_)
            | ObjectRole::Emblem { .. } => return None,
        };
        let card = object.representation.card_like()?;
        // Two cards of one definition can have gained different abilities.
        if crate::state::perpetual::granted_abilities(&object.designations)
            .next()
            .is_some()
        {
            return None;
        }
        if card.copy.is_some() || card.face.face_down.is_some() {
            return None;
        }
        let definition = match &card.substrate {
            CardSubstrate::Components {
                arrangement: ComponentArrangement::Mutated { .. },
                ..
            }
            | CardSubstrate::Token { .. }
            | CardSubstrate::Opaque { .. } => return None,
            CardSubstrate::Components { definition, .. }
            | CardSubstrate::Virtual { definition, .. } => *definition,
        };
        // Permanent/zone-card base values have no chosen-X operand. Keying
        // non-permanents by their RegionId uniquely identifies their zone
        // without repeated region-arena lookups on every library card.
        Some(Self {
            definition,
            face: card.face.face,
            permanent,
            region: (!permanent).then_some(object.location.region),
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct CachedPrintedSource {
    pub(super) scopes: Scopes,
    pub(super) supplies_from_a_zone: bool,
    pub(super) keyword_changes: (bool, bool, bool),
}

#[derive(Default)]
pub(super) struct PrintedSourceCache {
    entries: FastMap<PrintedSourceKey, CachedPrintedSource>,
}

impl PrintedSourceCache {
    pub(super) fn entry(
        &mut self,
        state: &MagicState,
        catalog: &DefinitionCatalog,
        rules: &CharacteristicRules,
        id: ObjectId,
        object: &ObjectState,
    ) -> Result<CachedPrintedSource, CharacteristicError> {
        let key = PrintedSourceKey::for_object(object);
        if let Some(value) = key.as_ref().and_then(|key| self.entries.get(key)) {
            if crate::state::verifying_memos() {
                assert_eq!(
                    value.scopes,
                    base_static_contribution_scopes(state, catalog, rules, id)?
                );
                assert_eq!(
                    value.supplies_from_a_zone,
                    super::targets::supplies_from_a_zone(state, catalog, id)
                );
                assert_eq!(
                    value.keyword_changes,
                    super::targets::printed_keyword_changes(state, catalog, id)
                );
            }
            return Ok(*value);
        }
        let value = CachedPrintedSource {
            scopes: base_static_contribution_scopes(state, catalog, rules, id)?,
            supplies_from_a_zone: super::targets::supplies_from_a_zone(state, catalog, id),
            keyword_changes: super::targets::printed_keyword_changes(state, catalog, id),
        };
        if let Some(key) = key {
            self.entries.insert(key, value);
        }
        Ok(value)
    }

    #[cfg(test)]
    pub(super) fn scopes(
        &mut self,
        state: &MagicState,
        catalog: &DefinitionCatalog,
        rules: &CharacteristicRules,
        id: ObjectId,
        object: &ObjectState,
    ) -> Result<Scopes, CharacteristicError> {
        Ok(self.entry(state, catalog, rules, id, object)?.scopes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{CopyState, ObjectReference, Representation, ZoneKind};
    use crate::{CardPack, MagicEngine, PuzzleCard, PuzzleSetup};
    use vizier_core::{MatchId, PlayerId};

    #[test]
    fn shared_printed_inputs_keep_zone_and_copy_semantics() {
        let pack = CardPack::from_json_lines(
            r#"{"oracle_id":"00000000-0000-4000-8000-000000000991","name":"Cache Blessing","layout":"normal","mana_cost":"{W}{W}","type_line":"Enchantment","oracle_text":"White creatures get +1/+1."}"#,
        ).unwrap();
        let definition = pack.id_for_name("Cache Blessing").unwrap();
        let mut engine = MagicEngine::new_puzzle(
            MatchId([73; 16]),
            [74; 32],
            pack,
            &PuzzleSetup {
                life: [20, 20],
                cards: [ZoneKind::Battlefield, ZoneKind::Battlefield, ZoneKind::Hand]
                    .into_iter()
                    .map(|zone| PuzzleCard {
                        definition,
                        owner: PlayerId(1),
                        zone,
                        tapped: false,
                        plus_one_counters: 0,
                        attached_to: None,
                    })
                    .collect(),
            },
        )
        .unwrap();
        let mut cache = PrintedSourceCache::default();
        let ids = engine
            .state
            .active_objects()
            .map(|(id, _)| id)
            .collect::<Vec<_>>();
        for id in &ids {
            let object = engine.state.objects().get(*id).unwrap();
            let expected = base_static_contribution_scopes(
                &engine.state,
                engine.pack.catalog(),
                &engine.characteristic_rules,
                *id,
            )
            .unwrap();
            assert_eq!(
                cache
                    .scopes(
                        &engine.state,
                        engine.pack.catalog(),
                        &engine.characteristic_rules,
                        *id,
                        object
                    )
                    .unwrap(),
                expected
            );
        }
        assert_eq!(
            cache.entries.len(),
            2,
            "battlefield and hand have different static scopes"
        );
        let id = *ids
            .iter()
            .find(|id| {
                matches!(
                    engine.state.objects().get(**id).unwrap().role,
                    ObjectRole::Permanent(_)
                )
            })
            .unwrap();
        let mut copiable = crate::state::derive_copiable_values(
            &engine.state,
            engine.pack.catalog(),
            &engine.characteristic_rules,
            id,
        )
        .unwrap();
        copiable.abilities.clear();
        let timestamp = engine.state.next_timestamp;
        let Representation::CardLike(card) = &mut engine
            .state
            .objects_mut()
            .get_mut(id)
            .unwrap()
            .representation
        else {
            panic!("card");
        };
        card.copy = Some(Box::new(CopyState {
            copiable,
            copied_from: ObjectReference::Live(id),
            creator: None,
            established_at: timestamp,
            beneath: Vec::new(),
            other_face: None,
            other_face_nonmodal: false,
        }));
        let object = engine.state.objects().get(id).unwrap();
        let copied = cache
            .scopes(
                &engine.state,
                engine.pack.catalog(),
                &engine.characteristic_rules,
                id,
                object,
            )
            .unwrap();
        assert!(
            !copied.0,
            "copy values cannot inherit the printed source's abilities"
        );
    }
}
