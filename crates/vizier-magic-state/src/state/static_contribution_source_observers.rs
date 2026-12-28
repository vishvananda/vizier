//! Prove that permanent keywords, triggers and state-based actions are absent.
use super::{
    CharacteristicError, CharacteristicRules, DefinitionCatalog, GameInstanceId, MagicState,
    ObjectId, ObjectRole,
};
use crate::state::{CardSubstrate, ComponentArrangement, RegionId};
use vizier_content_magic::{AbilityKind, NumberExpr};

/// Only plain, single-face cards with at most activated abilities can be
/// excluded. Keep copies, merged objects, tokens, face-down objects and
/// local grants in the candidate set even if they currently do nothing.
/// Membership follows object writes, including changes to a copy's values.
pub(super) fn candidate(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    id: ObjectId,
) -> bool {
    let Some(object) = state.objects().get(id) else {
        return true;
    };
    candidate_for_object(state, catalog, rules, object, Some(object.location.region))
}

/// `command` is the shared command region of the game. Only a card in that
/// region can be a face-up scheme, plane or conspiracy, so every other card
/// outside the battlefield costs one comparison.
pub(super) fn candidate_for_object(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: &crate::state::ObjectState,
    command: Option<RegionId>,
) -> bool {
    let ObjectRole::Permanent(permanent) = &object.role else {
        // A face-up scheme, plane or conspiracy states rules from the command
        // zone. A conspiracy belongs to no variant deck.
        return command == Some(object.location.region)
            && crate::state::variant_deck::is_face_up(state, catalog, object);
    };
    let Some(card) = object.representation.card_like() else {
        return true;
    };
    let CardSubstrate::Components {
        definition,
        arrangement: ComponentArrangement::Single { .. },
        ..
    } = &card.substrate
    else {
        return true;
    };
    !permanent.damage.deathtouch_sources.is_empty()
        || card.copy.is_some()
        || card.face.face_down.is_some()
        || card.face.cast_method.is_some()
        || object
            .designations
            .iter()
            .any(|d| !rules.history_only(d.kind))
        || !object.counters.is_empty()
        || object.keyword_counter_stamps.is_some()
        || catalog
            .card(*definition)
            .is_none_or(|card| card.faces.len() != 1)
        || catalog.face(card.face.face).is_none_or(|face| {
            !stable_type(catalog, face, permanent.damage.marked.get())
                || !face.keywords.is_empty()
                || face.abilities.iter().any(|id| {
                    catalog.ability(*id).is_none_or(|ability| {
                        ability.kind != AbilityKind::Activated
                            || !ability.programs.continuous.is_empty()
                    })
                })
        })
}

/// Only ordinary lands and creatures with positive constant toughness
/// above the marked damage. No counters or other modifiers can be present.
/// Reject special supertypes (including World and Legendary) and subtypes
/// with state-based actions even if an unusual face pairs them with a land.
fn stable_type(
    catalog: &DefinitionCatalog,
    face: &vizier_content_magic::FaceDefinition,
    marked: i64,
) -> bool {
    let line = &face.type_line;
    let reg = &catalog.registries;
    let [kind] = line.card_types.as_slice() else {
        return false;
    };
    let stable = reg.card_types.get(*kind).is_some_and(|ty| {
        ty.external_id == "Land"
            || (ty.external_id == "Creature"
                && matches!(face.toughness, Some(NumberExpr::Constant(n)) if n > 0 && n > marked))
    });
    stable
        && line.supertypes.iter().all(|id| {
            reg.supertypes
                .get(*id)
                .is_some_and(|ty| ty.external_id == "Basic")
        })
        && line.subtypes.iter().all(|id| {
            reg.subtypes
                .get(*id)
                .is_some_and(|ty| !matches!(ty.external_id.as_str(), "Aura" | "Saga"))
        })
}

impl MagicState {
    /// Printed candidates alone cannot rule out grants. Retained effects,
    /// attachments and static contributions (including those outside the
    /// battlefield) all require the ordinary characteristic query.
    #[inline]
    pub fn has_stable_battlefield(
        &self,
        game: GameInstanceId,
        catalog: &DefinitionCatalog,
        rules: &CharacteristicRules,
    ) -> bool {
        if !self.effects().is_empty() || !self.relations().is_empty() {
            return false;
        }
        let Some(runtime) = self.instances.runtime(game) else {
            return false;
        };
        // A face-up scheme observes and is subject to state-based actions from
        // the command zone, so a game with a scheme deck is never stable. The
        // work is linear in the zones.
        if runtime
            .state
            .regions
            .values()
            .iter()
            .any(crate::state::variant_deck::is_variant_deck)
        {
            return false;
        }
        if let Some((mutation, stable)) = runtime.indexes.static_sources.stable_cache.get()
            && mutation == runtime.objects.mutation()
        {
            return stable;
        }
        self.has_stable_battlefield_slow(game, catalog, rules)
    }

    #[cold]
    #[inline(never)]
    fn has_stable_battlefield_slow(
        &self,
        game: GameInstanceId,
        catalog: &DefinitionCatalog,
        rules: &CharacteristicRules,
    ) -> bool {
        self.with_static_source_index(game, catalog, rules, |index| {
            index.observer_sources.is_empty()
                && index.sources.all.is_empty()
                && index.keyword_grant_sources.all.is_empty()
        })
        .unwrap_or(false)
    }

    /// Check against current characteristics independently of the selector.
    pub(super) fn validate_observer_sources(
        &self,
        game: GameInstanceId,
        catalog: &DefinitionCatalog,
        rules: &CharacteristicRules,
    ) -> Result<bool, CharacteristicError> {
        if self.has_stable_battlefield(game, catalog, rules) {
            for (id, object) in self.objects_in_game(game) {
                if matches!(object.role, ObjectRole::Permanent(_)) {
                    let current =
                        crate::state::derive_characteristics_shared(self, catalog, rules, id)?;
                    if !current.keywords.is_empty()
                        || current.abilities.iter().any(|id| {
                            catalog.ability(*id).is_none_or(|ability| {
                                ability.kind != AbilityKind::Activated
                                    || !ability.programs.continuous.is_empty()
                            })
                        })
                    {
                        return Ok(false);
                    }
                }
            }
        }
        Ok(true)
    }
}
