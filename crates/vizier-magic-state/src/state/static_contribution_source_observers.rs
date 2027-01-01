//! Prove that permanent keywords, triggers and state-based actions are absent.
use super::{
    CharacteristicError, CharacteristicRules, DefinitionCatalog, GameInstanceId, MagicState,
    ObjectId, ObjectRole,
};
use crate::state::{CardSubstrate, ComponentArrangement, RegionId};
use vizier_content_magic::{
    AbilityDefinition, AbilityKind, AbilityTrait, AbilityZone, NumberExpr, StaticOperation,
};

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

/// Permanents that may carry triggers, keywords, continuous programs,
/// replacements, restrictions, or non-pure-P/T static abilities. Plain lands,
/// creatures, enchantments, and artifacts whose static abilities are strictly
/// unconditional Layer-7 power/toughness modifiers (such as Crusade) are
/// excluded so observer/trigger/restriction fast paths stay active.
pub(super) fn non_pt_observer_candidate(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    id: ObjectId,
) -> bool {
    let Some(object) = state.objects().get(id) else {
        return true;
    };
    let ObjectRole::Permanent(_) = &object.role else {
        return false;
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
    card.copy.is_some()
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
            !observer_free_type(catalog, face)
                || !face.keywords.is_empty()
                || face.abilities.iter().any(|id| {
                    catalog
                        .ability(*id)
                        .is_none_or(|ability| !is_observer_free_ability(catalog, ability))
                })
        })
}

/// Permanents that may carry non-pure-P/T static abilities, keywords,
/// continuous programs, replacements, or restrictions, plus emblems with
/// continuous rules. Plain triggers alone need no static-rule lookup.
pub(super) fn static_rule_candidate(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    id: ObjectId,
) -> bool {
    let Some(object) = state.objects().get(id) else {
        return true;
    };
    // A command-zone rule can be the only live restriction after the
    // creating permanent has left. Index its template even when the guard
    // is false, since a later change to the battlefield can enable it.
    if let crate::state::Representation::Emblem { definition, .. } = &object.representation {
        return crate::state::emblem::ability_face(catalog, *definition).is_none_or(|face| {
            face.abilities.iter().any(|id| {
                catalog.ability(*id).is_none_or(|ability| {
                    ability.kind == AbilityKind::Static && !ability.programs.continuous.is_empty()
                })
            })
        });
    }
    let ObjectRole::Permanent(_) = &object.role else {
        return false;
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
    card.copy.is_some()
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
            !observer_free_type(catalog, face)
                || !face.keywords.is_empty()
                || face.abilities.iter().any(|id| {
                    catalog
                        .ability(*id)
                        .is_none_or(|ability| !is_static_free_ability(catalog, ability))
                })
        })
}

/// Permanents that may trigger state-based actions or reduce a creature's
/// toughness. Plain lands, undamaged/non-lethally-damaged creatures without
/// deathtouch, and plain enchantments/artifacts whose static abilities are
/// strictly unconditional non-negative Layer-7 power/toughness anthems (such
/// as Crusade) are excluded so state-based action checks can skip permanent
/// derivation when no other SBA candidates exist.
pub(super) fn sba_unsafe_candidate(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    id: ObjectId,
) -> bool {
    let Some(object) = state.objects().get(id) else {
        return true;
    };
    let ObjectRole::Permanent(permanent) = &object.role else {
        return false;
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
            !sba_safe_type(catalog, face, permanent.damage.marked.get())
                || !face.keywords.is_empty()
                || face.abilities.iter().any(|id| {
                    catalog
                        .ability(*id)
                        .is_none_or(|ability| !is_sba_safe_ability(catalog, ability))
                })
        })
}

fn is_observer_free_ability(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    is_pure_pt_or_plain_activated_ability(catalog, ability, false, false)
}

fn is_static_free_ability(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    is_pure_pt_or_plain_activated_ability(catalog, ability, false, true)
}

fn is_sba_safe_ability(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    is_pure_pt_or_plain_activated_ability(catalog, ability, true, true)
}

fn is_pure_pt_or_plain_activated_ability(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    require_non_negative_toughness: bool,
    allow_pure_triggered: bool,
) -> bool {
    if ability.kind == AbilityKind::Activated
        && ability.programs.continuous.is_empty()
        && ability.static_contributions.is_empty()
        && ability.trigger_rule.is_none()
    {
        return true;
    }
    if allow_pure_triggered
        && ability.kind == AbilityKind::Triggered
        && ability.programs.continuous.is_empty()
        && ability.programs.replacement.is_none()
        && ability.static_contributions.is_empty()
        && ability.trigger_rule.is_none()
    {
        return true;
    }
    ability.kind == AbilityKind::Static
        && ability.active_zones.zones.as_slice() == [AbilityZone::Battlefield]
        && ability.trigger.is_none()
        && ability.trigger_rule.is_none()
        && ability.activation.is_none()
        && ability.additional_costs.is_empty()
        && ability.target_count_cost_increase.is_none()
        && ability
            .traits
            .iter()
            .all(|trait_kind| *trait_kind == AbilityTrait::StaticAbility)
        && ability.link.is_none()
        && ability.programs.condition.is_none()
        && ability.programs.cost.is_none()
        && ability.programs.replacement.is_none()
        && ability.programs.event_body.is_none()
        && !ability.static_contributions.is_empty()
        && ability
            .programs
            .resolution
            .into_iter()
            .chain(ability.programs.continuous.iter().copied())
            .all(|program| {
                ability
                    .static_contributions
                    .iter()
                    .any(|contribution| contribution.program == program)
            })
        && ability.static_contributions.iter().all(|contribution| {
            contribution.condition.is_none()
                && contribution.value.is_none()
                && contribution.selector.tapped.is_none()
                && contribution.selector.source_tapped.is_none()
                && !contribution.selector.attacking
                && !contribution.selector.blocking
                && contribution.selector.predicate.is_none()
                && contribution.selector.spell_grant_filter().is_none()
                && catalog
                    .static_operations(contribution.program)
                    .is_ok_and(|operations| {
                        !operations.is_empty()
                            && operations.iter().all(|operation| {
                                matches!(
                                    operation,
                                    StaticOperation::ModifyPowerToughness {
                                        toughness,
                                        keyword: None,
                                        ..
                                    } if !require_non_negative_toughness || *toughness >= 0
                                )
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

fn sba_safe_type(
    catalog: &DefinitionCatalog,
    face: &vizier_content_magic::FaceDefinition,
    marked: i64,
) -> bool {
    let line = &face.type_line;
    let reg = &catalog.registries;
    let [kind] = line.card_types.as_slice() else {
        return false;
    };
    let Some(ty) = reg.card_types.get(*kind) else {
        return false;
    };
    let subtypes_ok = match ty.external_id.as_str() {
        "Land" => line.subtypes.iter().all(|id| {
            reg.subtypes
                .get(*id)
                .is_some_and(|ty| !matches!(ty.external_id.as_str(), "Aura" | "Saga"))
        }),
        "Creature" => {
            matches!(face.toughness, Some(NumberExpr::Constant(n)) if n > 0 && n > marked)
                && line.subtypes.iter().all(|id| {
                    reg.subtypes
                        .get(*id)
                        .is_some_and(|ty| !matches!(ty.external_id.as_str(), "Aura" | "Saga"))
                })
        }
        "Enchantment" | "Artifact" => line.subtypes.is_empty(),
        _ => false,
    };
    subtypes_ok
        && line.supertypes.iter().all(|id| {
            reg.supertypes
                .get(*id)
                .is_some_and(|ty| ty.external_id == "Basic")
        })
}

/// Ordinary lands, creatures, plain enchantments, and plain artifacts that
/// carry no intrinsic subtype/supertype observers (e.g. Aura, Saga, Class,
/// Vehicle, Equipment). State-based actions still require `has_stable_battlefield`.
fn observer_free_type(
    catalog: &DefinitionCatalog,
    face: &vizier_content_magic::FaceDefinition,
) -> bool {
    let line = &face.type_line;
    let reg = &catalog.registries;
    let [kind] = line.card_types.as_slice() else {
        return false;
    };
    let Some(ty) = reg.card_types.get(*kind) else {
        return false;
    };
    let subtypes_ok = match ty.external_id.as_str() {
        "Land" | "Creature" => line.subtypes.iter().all(|id| {
            reg.subtypes
                .get(*id)
                .is_some_and(|ty| !matches!(ty.external_id.as_str(), "Aura" | "Saga"))
        }),
        "Enchantment" | "Artifact" => line.subtypes.is_empty(),
        _ => false,
    };
    subtypes_ok
        && line.supertypes.iter().all(|id| {
            reg.supertypes
                .get(*id)
                .is_some_and(|ty| ty.external_id == "Basic")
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
        if let Some(flags) = runtime.indexes.static_sources.flags_cache.get()
            && flags.mutation == runtime.objects.static_mutation()
        {
            return flags.stable;
        }
        self.with_static_source_index(
            game,
            catalog,
            rules,
            super::StaticContributionSourceIndex::is_stable,
        )
        .unwrap_or(false)
    }

    /// Proves that no permanent or zone source can trigger, restrict, replace,
    /// grant/remove keywords or abilities, modify control, or modify land mana
    /// production. Pure unconditional Layer-7 power/toughness anthems (such as
    /// Crusade) are admitted; state-based action checks must still use
    /// `has_stable_battlefield`.
    pub fn has_observer_free_battlefield(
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
        if let Some(flags) = runtime.indexes.static_sources.flags_cache.get()
            && flags.mutation == runtime.objects.static_mutation()
        {
            return !flags.has_variant_deck && flags.observer_free;
        }
        if runtime
            .state
            .regions
            .values()
            .iter()
            .any(crate::state::variant_deck::is_variant_deck)
        {
            return false;
        }
        self.with_static_source_index(
            game,
            catalog,
            rules,
            super::StaticContributionSourceIndex::is_observer_free,
        )
        .unwrap_or(false)
    }

    /// Proves that no permanent or zone source can restrict, replace,
    /// grant/remove keywords or abilities, modify control, or modify land mana
    /// production. Pure triggered abilities (such as Dingus Egg), pure
    /// unconditional Layer-7 P/T anthems (such as Crusade), and pure Layer-7c
    /// P/T effects (such as Giant Growth) are admitted.
    #[inline]
    pub fn has_static_free_battlefield(
        &self,
        game: GameInstanceId,
        catalog: &DefinitionCatalog,
        rules: &CharacteristicRules,
    ) -> bool {
        if !self.relations().is_empty()
            || (!self.effects().is_empty()
                && super::anthems::summarize_pure_layer7_pt_effects(self, game, rules).is_none())
        {
            return false;
        }
        let Some(runtime) = self.instances.runtime(game) else {
            return false;
        };
        if let Some(flags) = runtime.indexes.static_sources.flags_cache.get()
            && flags.mutation == runtime.objects.static_mutation()
        {
            return !flags.has_variant_deck && flags.static_free;
        }
        if runtime
            .state
            .regions
            .values()
            .iter()
            .any(crate::state::variant_deck::is_variant_deck)
        {
            return false;
        }
        self.with_static_source_index(
            game,
            catalog,
            rules,
            super::StaticContributionSourceIndex::is_static_free,
        )
        .unwrap_or(false)
    }

    /// Proves that `has_static_free_battlefield()` holds and no battlefield
    /// permanent carries printed keywords, copies, or face-down states, so
    /// combat eligibility/blocking needs no evasion, menace, defender, haste,
    /// vigilance, or static combat restriction scans.
    #[inline]
    pub fn has_vanilla_combat_battlefield(
        &self,
        game: GameInstanceId,
        catalog: &DefinitionCatalog,
        rules: &CharacteristicRules,
    ) -> bool {
        if !self.relations().is_empty()
            || (!self.effects().is_empty()
                && super::anthems::summarize_pure_layer7_pt_effects(self, game, rules).is_none())
        {
            return false;
        }
        let Some(runtime) = self.instances.runtime(game) else {
            return false;
        };
        if let Some(flags) = runtime.indexes.static_sources.flags_cache.get()
            && flags.mutation == runtime.objects.static_mutation()
        {
            return !flags.has_variant_deck && flags.vanilla_combat;
        }
        if runtime
            .state
            .regions
            .values()
            .iter()
            .any(crate::state::variant_deck::is_variant_deck)
        {
            return false;
        }
        self.with_static_source_index(
            game,
            catalog,
            rules,
            super::StaticContributionSourceIndex::is_vanilla_combat,
        )
        .unwrap_or(false)
    }

    /// Proves that `has_static_free_battlefield()` holds and no battlefield
    /// permanent carries any printed activated ability, copy, face-down state,
    /// or split/multi-face layout.
    #[inline]
    pub fn has_no_activated_permanents(
        &self,
        game: GameInstanceId,
        catalog: &DefinitionCatalog,
        rules: &CharacteristicRules,
    ) -> bool {
        if !self.relations().is_empty()
            || (!self.effects().is_empty()
                && super::anthems::summarize_pure_layer7_pt_effects(self, game, rules).is_none())
        {
            return false;
        }
        let Some(runtime) = self.instances.runtime(game) else {
            return false;
        };
        if let Some(flags) = runtime.indexes.static_sources.flags_cache.get()
            && flags.mutation == runtime.objects.static_mutation()
        {
            return !flags.has_variant_deck && flags.no_activated_permanents;
        }
        if runtime
            .state
            .regions
            .values()
            .iter()
            .any(crate::state::variant_deck::is_variant_deck)
        {
            return false;
        }
        self.with_static_source_index(game, catalog, rules, |index| {
            index.is_no_activated_permanents()
        })
        .unwrap_or(false)
    }

    /// Returns the bitmask of trigger event categories present on the
    /// battlefield when `has_static_free_battlefield()` holds, or `None` when
    /// static/granted/copy/effect observers require a full scan.
    #[inline]
    pub fn battlefield_trigger_mask(
        &self,
        game: GameInstanceId,
        catalog: &DefinitionCatalog,
        rules: &CharacteristicRules,
    ) -> Option<u32> {
        if !self.relations().is_empty()
            || (!self.effects().is_empty()
                && super::anthems::summarize_pure_layer7_pt_effects(self, game, rules).is_none())
        {
            return None;
        }
        let runtime = self.instances.runtime(game)?;
        if let Some(flags) = runtime.indexes.static_sources.flags_cache.get()
            && flags.mutation == runtime.objects.static_mutation()
        {
            return (!flags.has_variant_deck && flags.static_free).then_some(flags.trigger_mask);
        }
        if runtime
            .state
            .regions
            .values()
            .iter()
            .any(crate::state::variant_deck::is_variant_deck)
        {
            return None;
        }
        self.with_static_source_index(game, catalog, rules, |index| {
            index.is_static_free().then_some(index.trigger_mask)
        })
        .ok()
        .flatten()
    }

    /// Reads the cached pure Layer-7 P/T anthem list on a static-free
    /// battlefield without allocating. Returns `None` if non-Layer-7-P/T
    /// effects, relations, variant decks, or non-summary static sources exist.
    #[inline]
    pub fn with_layer7_anthems<T>(
        &self,
        game: GameInstanceId,
        catalog: &DefinitionCatalog,
        rules: &CharacteristicRules,
        read: impl FnOnce(&[super::Layer7Anthem]) -> T,
    ) -> Option<T> {
        if !self.relations().is_empty()
            || (!self.effects().is_empty()
                && super::anthems::summarize_pure_layer7_pt_effects(self, game, rules).is_none())
        {
            return None;
        }
        let runtime = self.instances.runtime(game)?;
        if let Some(flags) = runtime.indexes.static_sources.flags_cache.get()
            && flags.mutation == runtime.objects.static_mutation()
        {
            if flags.has_variant_deck {
                return None;
            }
            if flags.layer7_anthems_empty {
                return Some(read(&[]));
            }
        } else if runtime
            .state
            .regions
            .values()
            .iter()
            .any(crate::state::variant_deck::is_variant_deck)
        {
            return None;
        }
        self.with_static_source_index(game, catalog, rules, |index| {
            index
                .layer7_anthems
                .as_ref()
                .map(|slice| read(slice.as_slice()))
        })
        .ok()
        .flatten()
    }

    /// Returns a lightweight 16-byte shared handle to the cached pure Layer-7
    /// P/T anthems on a static-free battlefield, avoiding large `SmallVec`
    /// copies when empty or shared.
    #[inline]
    pub fn layer7_anthems_slice(
        &self,
        game: GameInstanceId,
        catalog: &DefinitionCatalog,
        rules: &CharacteristicRules,
    ) -> Option<super::Layer7AnthemSlice> {
        if !self.relations().is_empty()
            || (!self.effects().is_empty()
                && super::anthems::summarize_pure_layer7_pt_effects(self, game, rules).is_none())
        {
            return None;
        }
        let runtime = self.instances.runtime(game)?;
        if let Some(flags) = runtime.indexes.static_sources.flags_cache.get()
            && flags.mutation == runtime.objects.static_mutation()
        {
            if flags.has_variant_deck {
                return None;
            }
            if flags.layer7_anthems_empty {
                return Some(super::Layer7AnthemSlice::Empty);
            }
        } else if runtime
            .state
            .regions
            .values()
            .iter()
            .any(crate::state::variant_deck::is_variant_deck)
        {
            return None;
        }
        self.with_static_source_index(game, catalog, rules, |index| index.layer7_anthems.clone())
            .ok()
            .flatten()
    }

    /// Proves in O(1) via `flags_cache` that no non-battlefield, non-library
    /// region in `game` contains a card with a non-battlefield triggered
    /// ability (nor containers or non-plain/non-card objects).
    #[inline]
    pub fn has_no_non_battlefield_triggers(
        &self,
        game: GameInstanceId,
        catalog: &DefinitionCatalog,
        rules: &CharacteristicRules,
    ) -> bool {
        let Some(runtime) = self.instances.runtime(game) else {
            return false;
        };
        if runtime.state.regions.values().iter().any(|region| {
            !matches!(
                region.kind,
                crate::state::ZoneKind::Battlefield | crate::state::ZoneKind::Library
            ) && !region.containers.is_empty()
        }) {
            return false;
        }
        if let Some(flags) = runtime.indexes.static_sources.flags_cache.get()
            && flags.mutation == runtime.objects.static_mutation()
        {
            return flags.no_non_battlefield_triggers;
        }
        self.with_static_source_index(game, catalog, rules, |index| {
            index.is_no_non_battlefield_triggers()
        })
        .unwrap_or(false)
    }

    /// Proves in O(1) via `flags_cache` that the battlefield is static-free
    /// with no effects/relations and carries at most one simple untargeted,
    /// unconditional `ZoneChange` triggered ability on plain single-face
    /// permanents.
    #[inline]
    pub fn has_simple_zone_change_triggers_only(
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
        if let Some(flags) = runtime.indexes.static_sources.flags_cache.get()
            && flags.mutation == runtime.objects.static_mutation()
        {
            return !flags.has_variant_deck
                && flags.static_free
                && flags.simple_zone_change_triggers_only;
        }
        if runtime
            .state
            .regions
            .values()
            .iter()
            .any(crate::state::variant_deck::is_variant_deck)
        {
            return false;
        }
        self.with_static_source_index(game, catalog, rules, |index| {
            index.is_static_free() && index.simple_zone_change_triggers_only
        })
        .unwrap_or(false)
    }

    /// Returns the exact set of battlefield permanents that can fail a
    /// state-based action check when the rest of the battlefield is static-free
    /// and has no toughness-reducing anthems. Returns `None` when a full
    /// battlefield scan is required.
    pub fn sba_unsafe_permanent_candidates(
        &self,
        game: GameInstanceId,
        catalog: &DefinitionCatalog,
        rules: &CharacteristicRules,
    ) -> Option<Vec<ObjectId>> {
        if !self.relations().is_empty() {
            return None;
        }
        let pt_effects = super::anthems::summarize_pure_layer7_pt_effects(self, game, rules)?;
        let runtime = self.instances.runtime(game)?;
        if runtime
            .state
            .regions
            .values()
            .iter()
            .any(crate::state::variant_deck::is_variant_deck)
        {
            return None;
        }
        let mut candidates = self
            .with_static_source_index(game, catalog, rules, |index| {
                (index.is_static_free()
                    && index.base_power_toughness.all.is_empty()
                    && index
                        .layer7_anthems
                        .as_ref()
                        .is_some_and(|anthems| anthems.as_slice().iter().all(|a| a.dt >= 0)))
                .then(|| index.sba_unsafe_sources.clone())
            })
            .ok()
            .flatten()?;
        for eff in &pt_effects {
            if eff.dt < 0 && !candidates.contains(&eff.target) {
                candidates.push(eff.target);
            }
        }
        Some(candidates)
    }

    /// Proves that no permanent on the battlefield can fail a state-based
    /// action check (zero/negative toughness, lethal or deathtouch damage,
    /// legend/world/aura/saga/counter/planeswalker/battle rules). Admits
    /// unconditional non-negative Layer-7 power/toughness anthems and effects.
    pub fn has_sba_safe_battlefield(
        &self,
        game: GameInstanceId,
        catalog: &DefinitionCatalog,
        rules: &CharacteristicRules,
    ) -> bool {
        if !self.relations().is_empty() {
            return false;
        }
        if !self.effects().is_empty()
            && !super::anthems::summarize_pure_layer7_pt_effects(self, game, rules)
                .is_some_and(|effects| effects.iter().all(|e| e.dt >= 0))
        {
            return false;
        }
        let Some(runtime) = self.instances.runtime(game) else {
            return false;
        };
        if let Some(flags) = runtime.indexes.static_sources.flags_cache.get()
            && flags.mutation == runtime.objects.static_mutation()
        {
            return !flags.has_variant_deck && flags.sba_safe;
        }
        if runtime
            .state
            .regions
            .values()
            .iter()
            .any(crate::state::variant_deck::is_variant_deck)
        {
            return false;
        }
        self.with_static_source_index(
            game,
            catalog,
            rules,
            super::StaticContributionSourceIndex::is_sba_safe,
        )
        .unwrap_or(false)
    }

    /// Permanents that may carry non-pure-P/T static abilities, triggers,
    /// replacements, or restrictions. Returns `None` when retained effects or
    /// attachments can grant abilities outside printed faces.
    pub fn non_pt_observer_candidates(
        &self,
        game: GameInstanceId,
        catalog: &DefinitionCatalog,
        rules: &CharacteristicRules,
    ) -> Option<Vec<ObjectId>> {
        if !self.effects().is_empty() || !self.relations().is_empty() {
            return None;
        }
        self.with_static_source_index(game, catalog, rules, |index| {
            index.non_pt_observer_sources.clone()
        })
        .ok()
    }

    /// Check against current characteristics independently of the selector.
    pub(super) fn validate_observer_sources(
        &self,
        game: GameInstanceId,
        catalog: &DefinitionCatalog,
        rules: &CharacteristicRules,
    ) -> Result<bool, CharacteristicError> {
        let stable = self.has_stable_battlefield(game, catalog, rules);
        let observer_free = self.has_observer_free_battlefield(game, catalog, rules);
        let static_free = self.has_static_free_battlefield(game, catalog, rules);
        let sba_safe = self.has_sba_safe_battlefield(game, catalog, rules);
        if (observer_free || sba_safe) && !static_free {
            return Ok(false);
        }
        if stable || observer_free || static_free || sba_safe {
            for (id, object) in self.objects_in_game(game) {
                if let ObjectRole::Permanent(permanent) = &object.role {
                    let current =
                        crate::state::derive_characteristics_shared(self, catalog, rules, id)?;
                    if !current.keywords.is_empty() {
                        return Ok(false);
                    }
                    if stable
                        && current.abilities.iter().any(|id| {
                            catalog.ability(*id).is_none_or(|ability| {
                                ability.kind != AbilityKind::Activated
                                    || !ability.programs.continuous.is_empty()
                            })
                        })
                    {
                        return Ok(false);
                    }
                    if sba_safe {
                        if !permanent.damage.deathtouch_sources.is_empty() {
                            return Ok(false);
                        }
                        if current.abilities.iter().any(|id| {
                            catalog
                                .ability(*id)
                                .is_none_or(|ability| !is_sba_safe_ability(catalog, ability))
                        }) {
                            return Ok(false);
                        }
                        if let Some(toughness) = current.toughness
                            && (toughness.get() <= 0
                                || toughness.get() <= permanent.damage.marked.get())
                        {
                            return Ok(false);
                        }
                    }
                    if static_free {
                        if current.abilities.iter().any(|id| {
                            catalog
                                .ability(*id)
                                .is_none_or(|ability| !is_static_free_ability(catalog, ability))
                        }) {
                            return Ok(false);
                        }
                        let (controller, since) =
                            crate::state::derive_controller_since(self, catalog, rules, id)?;
                        if controller != Some(permanent.base_controller)
                            || since != Some(permanent.controlled_since)
                        {
                            return Ok(false);
                        }
                    }
                    if observer_free
                        && current.abilities.iter().any(|id| {
                            catalog
                                .ability(*id)
                                .is_none_or(|ability| !is_observer_free_ability(catalog, ability))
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
