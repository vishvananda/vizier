use vizier_content_magic::{
    AbilityDefinition, AbilityKind, AbilityTrait, AbilityZone, DefinitionCatalog,
};
use vizier_core::{ObjectId, PlayerId};

use super::query::RulesQuery;
use super::turn::LiveStaticRestriction;
use super::{EngineFault, MagicEngine, ManaAbilityActivation};
use crate::state::{ObjectRole, ZoneKind};

#[path = "mana_tap_permission.rs"]
pub(super) mod tap_permission;

/// An empty choice list can mean a legal activation without a selection.
/// A failed query offers no activation and remains visible to checked costs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct ManaOffers {
    pub(super) activations: Vec<ManaAbilityActivation>,
    pub(super) fault: Option<EngineFault>,
}

pub(super) struct ManaPicks {
    pub(super) values: Vec<crate::state::ManaPick>,
    pub(super) amounts: Option<std::sync::Arc<[i64]>>,
}

impl MagicEngine {
    pub(super) fn structurally_available_mana_abilities(
        &self,
        player: PlayerId,
    ) -> Vec<ManaAbilityActivation> {
        self.memoized_structural_mana_abilities(player, false, true)
            .activations
    }

    pub(super) fn mana_abilities_with_sacrifice_costs(
        &self,
        player: PlayerId,
    ) -> Vec<ManaAbilityActivation> {
        self.memoized_structural_mana_abilities(player, true, true)
            .activations
    }

    pub(super) fn potential_counted_mana_abilities(
        &self,
        player: PlayerId,
        sacrifice_costs: bool,
    ) -> Vec<ManaAbilityActivation> {
        self.memoized_structural_mana_abilities(
            player,
            sacrifice_costs,
            !self.pack.has_counted_mana_conditions(),
        )
        .activations
    }

    pub(super) fn memoized_structural_mana_abilities(
        &self,
        player: PlayerId,
        sacrifice_costs: bool,
        check_count: bool,
    ) -> ManaOffers {
        if let Some(abilities) = super::payment_memo::structural_abilities(
            &self.state,
            player,
            sacrifice_costs,
            check_count,
        ) {
            if crate::state::verifying_memos() {
                crate::state::check_memo(
                    "structural mana abilities",
                    &abilities,
                    &self.structural_mana_abilities(player, sacrifice_costs, check_count),
                );
            }
            return abilities;
        }
        let abilities = self.structural_mana_abilities(player, sacrifice_costs, check_count);
        super::payment_memo::remember_structural_abilities(
            &self.state,
            player,
            sacrifice_costs,
            check_count,
            &abilities,
        );
        abilities
    }

    fn structural_mana_abilities(
        &self,
        player: PlayerId,
        sacrifice_costs: bool,
        check_count: bool,
    ) -> ManaOffers {
        let _span = crate::state::profile::span("mana_structural_uncached");
        let verifying = crate::state::verifying_memos();
        let observer_free = self.rules_query().has_static_free_battlefield();
        let stable = !verifying && observer_free;
        // One read for all sources. A stable battlefield has no such rule. If
        // the rules cannot be read, each activation is prohibited.
        let rules = if stable {
            super::turn::LiveStaticRestrictions::EMPTY
        } else {
            let Ok(rules) = self.live_static_restrictions() else {
                return ManaOffers::default();
            };
            rules
        };
        let permission = if self.state.effects().is_empty() {
            None
        } else {
            tap_permission::for_player(player, &rules)
        };
        let creature = self.pack.creature_type();
        let mut query = self.characteristic_query();
        let battlefield = self.objects_in(self.location(crate::state::ZoneKind::Battlefield, None));
        let mut found = ManaOffers::default();
        let result = &mut found.activations;
        for &source in battlefield {
            let Some(state) = self.state.objects().get(source) else {
                continue;
            };
            let ObjectRole::Permanent(permanent) = &state.role else {
                continue;
            };
            if permanent.phased_out {
                continue;
            }
            let mut other = false;
            if observer_free {
                if permanent.base_controller != player {
                    continue;
                }
                if !verifying
                    && state
                        .designations
                        .iter()
                        .all(|d| self.characteristic_rules.history_only(d.kind))
                    && let Some(card) = state.representation.card_like()
                    && card.copy.is_none()
                    && card.face.face_down.is_none()
                {
                    let top = card.top_component();
                    if let crate::state::CardSubstrate::Components { definition, .. }
                    | crate::state::CardSubstrate::Virtual { definition, .. } = &top.substrate
                        && let Some(face_info) = self.pack.face_spell_info(top.face.face)
                        && face_info.card == *definition
                        && !face_info.is_split
                    {
                        if !face_info.has_mana_ability {
                            continue;
                        }
                        if !sacrifice_costs
                            && let Some(simple) = face_info.simple_tap_mana
                            && !simple.is_creature
                        {
                            if !permanent.tapped {
                                result.push(ManaAbilityActivation {
                                    source,
                                    ability_ordinal: simple.ordinal,
                                    mana_kind: None,
                                    sacrifice: None,
                                    counters_removed: None,
                                });
                            }
                            continue;
                        }
                    }
                }
            } else if self.controller(source) != Some(player) {
                if permission.is_none() {
                    continue;
                }
                other = true;
            }
            let fast_skip = observer_free
                && state.representation.card_like().is_some_and(|card| {
                    card.face.face_down.is_none()
                        && card.copy.is_none()
                        && match &card.substrate {
                            crate::state::CardSubstrate::Components {
                                definition,
                                arrangement: crate::state::ComponentArrangement::Single { .. },
                                ..
                            }
                            | crate::state::CardSubstrate::Virtual { definition, .. } => {
                                !self.pack.card_may_have_mana_ability(*definition)
                                    || (permanent.tapped
                                        && self.pack.card_mana_only_tap(*definition))
                            }
                            _ => false,
                        }
                });
            if fast_skip && !verifying {
                continue;
            }
            let before_len = result.len();
            if !observer_free
                && (self.activated_abilities_prohibited(source, player)
                    || self.activation_prohibited_under(&rules, player, source, None))
            {
                continue;
            }
            let Ok(current) = query.derive_shared(source) else {
                continue;
            };
            let is_creature =
                creature.is_some_and(|creature| current.type_line.card_types.contains(&creature));
            let Some(intrinsic) = super::effective_ability_identity::intrinsic_ability_ids(
                self.pack.catalog(),
                &state.representation,
            ) else {
                continue;
            };
            for (ability_ordinal, ability) in
                self.mana_abilities_with_ordinals(&current, &intrinsic)
            {
                if other
                    && !permission.is_some_and(|(kind, _)| {
                        tap_permission::applies(self.rules_query(), source, player, kind, ability)
                    })
                {
                    continue;
                }
                // An ability functions only in its zones (rule 113.6).
                if !ability
                    .active_zones
                    .zones
                    .contains(&AbilityZone::Battlefield)
                {
                    continue;
                }
                if sacrifice_costs && !super::payment::nested_sacrifice::supported(ability) {
                    continue;
                }
                if !super::craft_activated::available(
                    self,
                    super::AbilityActivation {
                        source,
                        ability_ordinal,
                    },
                    ability,
                ) || (needs_announcement(self.pack.catalog(), ability) && !sacrifice_costs)
                    || !self.activation_limits_hold_with_count(
                        player,
                        super::AbilityActivation {
                            source,
                            ability_ordinal,
                        },
                        ability,
                        check_count,
                    )
                {
                    continue;
                }
                let Some(activation) = &ability.activation else {
                    continue;
                };
                if let Some(cost) = activation.source_counter_cost
                    && !super::source_counter::cost_is_payable(self, source, cost)
                {
                    continue;
                }
                // Rules 101.2 and 119.4: a rule can forbid a cost.
                if !observer_free
                    && self.mana_cost_prohibited(player, source, ability_ordinal, ability)
                {
                    continue;
                }
                let symbol = activation.source_symbol_tap_state();
                if symbol.is_some()
                    && !super::activation::source_symbol_is_ready(symbol, permanent.tapped, || {
                        !is_creature
                            || self.symbol_costs_ready(
                                source,
                                current.controller.unwrap_or(player),
                                Some(&rules),
                            )
                    })
                {
                    continue;
                }
                let picks = match self.effective_mana_picks(
                    player,
                    source,
                    ability_ordinal,
                    ability,
                    stable,
                ) {
                    Ok(picks) => picks.values,
                    Err(error) => {
                        found.fault.get_or_insert(error);
                        continue;
                    }
                };
                if sacrifice_costs {
                    for activation in offers(source, ability_ordinal, picks) {
                        result.extend(super::payment::nested_sacrifice::offers(
                            self, player, activation,
                        ));
                    }
                } else {
                    result.extend(offers(source, ability_ordinal, picks));
                }
            }
            if fast_skip && verifying {
                assert_eq!(
                    result.len(),
                    before_len,
                    "fast mana skip disagreed with derived mana abilities for {source:?}"
                );
            }
        }
        // No card outside the battlefield pays a sacrifice.
        if !sacrifice_costs {
            self.extend_card_mana_abilities(
                player,
                check_count,
                &rules,
                observer_free,
                verifying,
                &mut found,
            );
        }
        found
    }

    /// The mana abilities of the cards of `player`'s hand and graveyard that
    /// function there (rules 113.6 and 605.3a). The printed abilities name
    /// the cards to derive. The work is linear in those two zones.
    fn extend_card_mana_abilities(
        &self,
        player: PlayerId,
        check_count: bool,
        rules: &[LiveStaticRestriction],
        observer_free: bool,
        verifying: bool,
        found: &mut ManaOffers,
    ) {
        for (zone, ability_zone) in [
            (ZoneKind::Hand, AbilityZone::Hand),
            (ZoneKind::Graveyard, AbilityZone::Graveyard),
        ] {
            let functions = |ability: &AbilityDefinition| {
                is_mana_ability(ability) && ability.active_zones.zones.contains(&ability_zone)
            };
            for &source in self.objects_in(self.location(zone, Some(player))) {
                let Some(state) = self.state.active_object(source) else {
                    continue;
                };
                let fast_skip = observer_free
                    && state.representation.card_like().is_some_and(|card| {
                        card.face.face_down.is_none()
                            && card.copy.is_none()
                            && match &card.substrate {
                                crate::state::CardSubstrate::Components {
                                    definition,
                                    arrangement: crate::state::ComponentArrangement::Single { .. },
                                    ..
                                }
                                | crate::state::CardSubstrate::Virtual { definition, .. } => {
                                    !self.pack.card_may_have_mana_ability(*definition)
                                }
                                _ => false,
                            }
                    });
                if fast_skip && !verifying {
                    continue;
                }
                let before_len = found.activations.len();
                let printed = super::effective_ability_identity::intrinsic_ability_ids(
                    self.pack.catalog(),
                    &state.representation,
                );
                if !printed.is_some_and(|ids| {
                    ids.iter()
                        .filter_map(|id| self.pack.catalog().ability(*id))
                        .any(&functions)
                }) || self.activated_abilities_prohibited(source, player)
                    || self.activation_prohibited_under(rules, player, source, None)
                {
                    continue;
                }
                for (ability_ordinal, ability) in
                    self.effective_mana_abilities_with_ordinals(source)
                {
                    let activation = super::AbilityActivation {
                        source,
                        ability_ordinal,
                    };
                    if functions(ability)
                        && !needs_announcement(self.pack.catalog(), ability)
                        && self.activation_limits_hold_with_count(
                            player,
                            activation,
                            ability,
                            check_count,
                        )
                    {
                        match self.effective_mana_picks(
                            player,
                            source,
                            ability_ordinal,
                            ability,
                            false,
                        ) {
                            Ok(picks) => found.activations.extend(offers(
                                source,
                                ability_ordinal,
                                picks.values,
                            )),
                            Err(error) => {
                                found.fault.get_or_insert(error);
                            }
                        }
                    }
                }
                if fast_skip && verifying {
                    assert_eq!(
                        found.activations.len(),
                        before_len,
                        "fast card mana skip disagreed with derived abilities for {source:?}"
                    );
                }
            }
        }
    }

    /// Whether `object` is a card outside the battlefield, where a mana
    /// ability that moves it leaves nothing to pay with again.
    pub(super) fn is_zone_card(&self, object: ObjectId) -> bool {
        self.state
            .active_object(object)
            .is_some_and(|state| matches!(state.role, ObjectRole::ZoneCard))
    }

    pub(super) fn mana_source_life_cost(&self, activation: ManaAbilityActivation) -> u32 {
        self.effective_mana_ability_definition(activation.source, activation.ability_ordinal)
            .and_then(flat_source_life_cost)
            .unwrap_or(0)
    }

    /// Whether one payment can use the ability again: it costs life alone,
    /// so no cost of it is spent by one use (rules 602.2 and 605.3a).
    pub(super) fn mana_source_repeats(&self, activation: ManaAbilityActivation) -> bool {
        use vizier_content_magic::{ActivationSourceDisposition, ActivationTracking};
        self.effective_mana_ability_definition(activation.source, activation.ability_ordinal)
            .filter(|ability| flat_source_life_cost(ability).is_some())
            .and_then(|ability| ability.activation.as_ref())
            .is_some_and(|cost| {
                cost.loyalty_cost.is_none()
                    && cost.mana_cost.is_none()
                    && cost.dynamic_mana_cost.is_none()
                    && cost.source_symbol_tap_state().is_none()
                    && cost.source_disposition == ActivationSourceDisposition::None
                    && cost.source_counter_cost.is_none()
                    && cost.tracking == ActivationTracking::None
            })
    }

    pub(super) fn life_after_mana_sources(
        &self,
        player: PlayerId,
        sources: &[ManaAbilityActivation],
    ) -> Option<i64> {
        let initial = self.player(player)?.life.get();
        sources.iter().try_fold(initial, |life, source| {
            let remaining = life.checked_sub(i64::from(self.mana_source_life_cost(*source)))?;
            (remaining >= life || remaining >= 0).then_some(remaining)
        })
    }

    pub(super) fn effective_mana_ability_definitions(
        &self,
        object: ObjectId,
    ) -> Vec<&AbilityDefinition> {
        self.effective_mana_abilities_with_ordinals(object)
            .into_iter()
            .map(|(_, ability)| ability)
            .collect()
    }

    /// Looks up a currently available mana ability by its effective printed ordinal.
    pub fn effective_mana_ability_definition(
        &self,
        object: ObjectId,
        ordinal: u32,
    ) -> Option<&AbilityDefinition> {
        if !crate::state::verifying_memos()
            && self.rules_query().has_static_free_battlefield()
            && let Some(state) = self.state.active_object(object)
            && state
                .designations
                .iter()
                .all(|d| self.characteristic_rules.history_only(d.kind))
            && let Some(card) = state.representation.card_like()
            && card.copy.is_none()
            && card.face.face_down.is_none()
        {
            let top = card.top_component();
            if let crate::state::CardSubstrate::Components { definition, .. }
            | crate::state::CardSubstrate::Virtual { definition, .. } = &top.substrate
                && let Some(face_info) = self.pack.face_spell_info(top.face.face)
                && face_info.card == *definition
                && !face_info.is_split
                && face_info.has_distinct_printed_ordinals
            {
                if !face_info.has_mana_ability {
                    return None;
                }
                let catalog = self.pack.catalog();
                let face = catalog.face(top.face.face)?;
                if !face.abilities.is_empty() {
                    return face.abilities.iter().find_map(|id| {
                        let ability = catalog.ability(*id)?;
                        (ability.ordinal == ordinal && is_mana_ability(ability)).then_some(ability)
                    });
                }
            }
        }
        self.effective_mana_ability_definition_slow(object, ordinal)
    }

    #[cold]
    #[inline(never)]
    fn effective_mana_ability_definition_slow(
        &self,
        object: ObjectId,
        ordinal: u32,
    ) -> Option<&AbilityDefinition> {
        self.with_mana_ability_inputs(object, |current, intrinsic| {
            self.mana_abilities_with_ordinals(current, intrinsic)
                .find_map(|(effective, ability)| (effective == ordinal).then_some(ability))
        })
        .flatten()
    }

    #[cfg(test)]
    pub(super) fn effective_mana_ability_kind_choices(
        &self,
        object: ObjectId,
        ordinal: u32,
    ) -> Result<Vec<crate::state::ManaPick>, EngineFault> {
        let Some(player) = self.rules_query().mana_source_player(object) else {
            return Ok(Vec::new());
        };
        self.effective_mana_ability_kind_choices_for(player, object, ordinal)
    }

    pub(super) fn effective_mana_ability_kind_choices_for(
        &self,
        player: PlayerId,
        object: ObjectId,
        ordinal: u32,
    ) -> Result<Vec<crate::state::ManaPick>, EngineFault> {
        let Some(ability) = self.effective_mana_ability_definition(object, ordinal) else {
            // Non-mana activations also check whether a color is outstanding.
            return Ok(Vec::new());
        };
        Ok(self
            .effective_mana_picks(player, object, ordinal, ability, false)?
            .values)
    }

    pub(super) fn effective_mana_picks(
        &self,
        player: PlayerId,
        object: ObjectId,
        ordinal: u32,
        ability: &AbilityDefinition,
        stable: bool,
    ) -> Result<ManaPicks, EngineFault> {
        let intrinsic = self.intrinsic_mana_kinds(player, object, ability)?;
        if !stable
            && let Some(cost) = &ability.activation
            && cost.taps_source
        {
            let replacements = self.land_tap_mana_replacements(object)?;
            if !replacements.kinds.is_empty()
                && (!intrinsic.is_empty() || cost.mana_kind_choices.is_empty())
            {
                return Ok(ManaPicks {
                    values: replacements.picks(),
                    amounts: replacements.amounts,
                });
            }
        }
        Ok(ManaPicks {
            values: self.mana_picks(player, object, ordinal, ability, &intrinsic),
            amounts: None,
        })
    }

    pub(super) fn intrinsic_mana_kinds(
        &self,
        player: PlayerId,
        object: ObjectId,
        ability: &AbilityDefinition,
    ) -> Result<Vec<crate::state::ManaKind>, EngineFault> {
        let activation = ability.activation.as_ref();
        let intrinsic = activation.map_or_else(Vec::new, |activation| {
            activation
                .mana_kind_choices
                .iter()
                .copied()
                .map(crate::cardpack::map_mana_kind)
                .collect()
        });
        let program = ability
            .programs
            .resolution
            .and_then(|id| self.pack.catalog().program(id));
        let intrinsic = program
            .and_then(vizier_content_magic::chosen_color_mana_choice::decode)
            .map_or(intrinsic, |fixed| {
                let fixed = crate::cardpack::map_mana_kind(fixed);
                let mut choices = vec![fixed];
                if let Some(color) = super::chosen_color_mana::current(
                    self.rules_query(),
                    &crate::state::ObjectReference::Live(object),
                )
                .and_then(vizier_content_magic::mana_kind_from_program_tag)
                .map(crate::cardpack::map_mana_kind)
                    && color != crate::state::ManaKind::Colorless
                    && color != fixed
                {
                    choices.push(color);
                }
                choices
            });
        let intrinsic = if let Some(scope) = program.and_then(vizier_content_magic::land_mana_scope)
        {
            let kinds = self
                .rules_query()
                .qualified_land_mana_kinds(player, scope)?;
            let available = intrinsic
                .into_iter()
                .filter(|kind| kinds.contains(*kind))
                .collect::<Vec<_>>();
            if available.is_empty() {
                // An undefined choice still permits an activation with no output.
                return Ok(available);
            }
            available
        } else {
            intrinsic
        };
        Ok(
            match activation.and_then(|a| a.mana_colors_among.as_ref()) {
                Some(predicate) => super::mana_colors_among::narrow_for(
                    self.rules_query(),
                    player,
                    object,
                    predicate,
                    intrinsic,
                ),
                None => intrinsic,
            },
        )
    }

    fn effective_mana_abilities_with_ordinals(
        &self,
        object: ObjectId,
    ) -> Vec<(u32, &AbilityDefinition)> {
        self.with_mana_ability_inputs(object, |current, intrinsic| {
            super::effective_ability_identity::with_effective_ordinals(
                self.pack.catalog(),
                &current.abilities,
                intrinsic,
            )
            .unwrap_or_default()
            .filter_map_collect(|pair| is_mana_ability(pair.1).then_some(pair))
        })
        .unwrap_or_default()
    }

    fn with_mana_ability_inputs<T>(
        &self,
        object: ObjectId,
        select: impl FnOnce(
            &crate::state::CurrentCharacteristics,
            &[vizier_content_magic::AbilityDefId],
        ) -> T,
    ) -> Option<T> {
        let intrinsic = self.state.active_object(object).and_then(|state| {
            super::effective_ability_identity::intrinsic_ability_ids(
                self.pack.catalog(),
                &state.representation,
            )
        })?;
        let current = self.characteristic_query().derive_shared(object).ok()?;
        Some(select(&current, &intrinsic))
    }

    fn mana_abilities_with_ordinals<'catalog, 'ids>(
        &'catalog self,
        current: &'ids crate::state::CurrentCharacteristics,
        intrinsic_ability_ids: &'ids [vizier_content_magic::AbilityDefId],
    ) -> impl Iterator<Item = (u32, &'catalog AbilityDefinition)> + use<'catalog, 'ids> {
        super::effective_ability_identity::with_effective_ordinals(
            self.pack.catalog(),
            &current.abilities,
            intrinsic_ability_ids,
        )
        .unwrap_or_default()
        .filter(|(_, ability)| is_mana_ability(ability))
    }
}

impl<'a> RulesQuery<'a> {
    /// The default activator, before applying permissions (rule 602.2).
    pub(in crate::game) fn mana_source_player(&self, source: ObjectId) -> Option<PlayerId> {
        self.controller(source).or_else(|| self.owner(source))
    }

    pub(in crate::game) fn source_mana_ability_still_usable(
        &self,
        activation: ManaAbilityActivation,
        original: &AbilityDefinition,
        player: PlayerId,
    ) -> bool {
        let Some(source) = self.object(activation.source) else {
            return false;
        };
        let Ok(current) = self.current_characteristics_shared(activation.source) else {
            return false;
        };
        let usable = match &source.role {
            ObjectRole::Permanent(permanent) => {
                !permanent.phased_out
                    && (current.controller == Some(player)
                        || self
                            .other_mana_permission(player, activation.source, original)
                            .is_some())
            }
            ObjectRole::ZoneCard => self.owner(activation.source) == Some(player),
            ObjectRole::Spell(_)
            | ObjectRole::StackAbility(_)
            | ObjectRole::InherentAbility(_)
            | ObjectRole::Emblem { .. } => false,
        };
        if !usable {
            return false;
        }
        let Some(intrinsic) = super::effective_ability_identity::intrinsic_ability_ids(
            self.pack.catalog(),
            &source.representation,
        ) else {
            return false;
        };
        super::effective_ability_identity::with_effective_ordinals(
            self.pack.catalog(),
            &current.abilities,
            &intrinsic,
        )
        .unwrap_or_default()
        .any(|(ordinal, ability)| {
            ordinal == activation.ability_ordinal && ability.id == original.id
        })
    }

    pub(super) fn effective_mana_ability_definitions(
        &self,
        object: ObjectId,
    ) -> Vec<&'a AbilityDefinition> {
        let Ok(current) = self.current_characteristics_shared(object) else {
            return Vec::new();
        };
        let Some(intrinsic) = self.object(object).and_then(|state| {
            super::effective_ability_identity::intrinsic_ability_ids(
                self.pack.catalog(),
                &state.representation,
            )
        }) else {
            return Vec::new();
        };
        super::effective_ability_identity::with_effective_ordinals(
            self.pack.catalog(),
            &current.abilities,
            &intrinsic,
        )
        .unwrap_or_default()
        .filter_map_collect(|(_, ability)| is_mana_ability(ability).then_some(ability))
    }
}

pub(super) fn is_mana_ability(ability: &AbilityDefinition) -> bool {
    ability.kind == AbilityKind::Activated
        && ability.traits.contains(&AbilityTrait::ManaAbility)
        && ability
            .activation
            .as_ref()
            .is_some_and(|activation| activation.is_mana_ability)
}

/// Whether an activation asks for something that a payment cannot bind.
fn needs_announcement(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    super::activation::mana_ability_needs_activation(catalog, ability)
        && flat_source_life_cost(ability).is_none()
        && ability.activation_time_source_counter_payment().is_none()
}

/// One offer for each kind of mana that the activation can name.
fn offers(
    source: ObjectId,
    ability_ordinal: u32,
    kinds: Vec<crate::state::ManaPick>,
) -> Vec<ManaAbilityActivation> {
    let offer = |mana_kind| ManaAbilityActivation {
        source,
        ability_ordinal,
        mana_kind,
        sacrifice: None,
        counters_removed: None,
    };
    if kinds.is_empty() {
        vec![offer(None)]
    } else {
        kinds.into_iter().map(|kind| offer(Some(kind))).collect()
    }
}

// A mana source that only requires a fixed payment of life has no choices
// or effects to announce before executing its ordinary mana program.
pub(super) fn flat_source_life_cost(ability: &AbilityDefinition) -> Option<u32> {
    use vizier_content_magic::{AdditionalCostDefinition, NumberExpr};

    if ability.mode_choice.is_some() || ability.activation_time_source_counter_payment().is_some() {
        return None;
    }
    let [AdditionalCostDefinition::PayLife(NumberExpr::Constant(life))] =
        ability.additional_costs.as_slice()
    else {
        return None;
    };
    u32::try_from(*life).ok().filter(|&life| life != 0)
}
