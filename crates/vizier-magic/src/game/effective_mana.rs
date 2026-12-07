use vizier_content_magic::{AbilityDefinition, AbilityKind, AbilityTrait};
use vizier_core::{ObjectId, PlayerId};

use super::query::RulesQuery;
use super::{MagicEngine, ManaAbilityActivation};
use crate::state::ObjectRole;

impl MagicEngine {
    pub(super) fn structurally_available_mana_abilities(
        &self,
        player: PlayerId,
    ) -> Vec<ManaAbilityActivation> {
        self.memoized_structural_mana_abilities(player, false, true)
    }

    pub(super) fn mana_abilities_with_sacrifice_costs(
        &self,
        player: PlayerId,
    ) -> Vec<ManaAbilityActivation> {
        self.memoized_structural_mana_abilities(player, true, true)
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
    }

    fn memoized_structural_mana_abilities(
        &self,
        player: PlayerId,
        sacrifice_costs: bool,
        check_count: bool,
    ) -> Vec<ManaAbilityActivation> {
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
    ) -> Vec<ManaAbilityActivation> {
        let _span = crate::state::profile::span("mana_structural_uncached");
        let creature = self.pack.creature_type();
        let haste = self.pack.catalog().registries.keywords.id_for("Haste");
        let mut query = self.characteristic_query();
        self.objects_in(self.location(crate::state::ZoneKind::Battlefield, None))
            .iter()
            .copied()
            .filter(|object| {
                self.state.objects().get(*object).is_some_and(|state| {
                    matches!(&state.role, ObjectRole::Permanent(value) if !value.phased_out)
                }) && self.controller(*object) == Some(player)
            })
            .flat_map(|source| {
                if self.activated_abilities_prohibited(source, player) {
                    return Vec::new();
                }
                let Ok(current) = query.derive_shared(source) else {
                    return Vec::new();
                };
                let is_creature = creature
                    .is_some_and(|creature| current.type_line.card_types.contains(&creature));
                let has_haste = haste.is_some_and(|haste| current.keywords.contains(&haste));
                let Some(intrinsic) = self.state.active_object(source).and_then(|state| {
                    super::effective_ability_identity::intrinsic_ability_ids(
                        self.pack.catalog(),
                        &state.representation,
                    )
                }) else {
                    return Vec::new();
                };
                let activations = self
                    .mana_abilities_with_ordinals(&current, &intrinsic)
                    .filter(|(ordinal, ability)| {
                        if sacrifice_costs && !super::payment::nested_sacrifice::supported(ability)
                        {
                            return false;
                        }
                        if !super::craft_activated::available(
                            self,
                            super::AbilityActivation {
                                source,
                                ability_ordinal: *ordinal,
                            },
                            ability,
                        ) || (super::activation::mana_ability_needs_activation(ability)
                            && flat_source_life_cost(ability).is_none()
                            && ability.activation_time_source_counter_payment().is_none()
                            && !sacrifice_costs)
                            || !self.activation_limits_hold_with_count(
                                player,
                                super::AbilityActivation {
                                    source,
                                    ability_ordinal: *ordinal,
                                },
                                ability,
                                check_count,
                            )
                        {
                            return false;
                        }
                        let Some(activation) = &ability.activation else {
                            return false;
                        };
                        if let Some(cost) = activation.source_counter_cost
                            && !super::source_counter::cost_is_payable(self, source, cost)
                        {
                            return false;
                        }
                        let symbol = activation.source_symbol_tap_state();
                        if symbol.is_none() {
                            return true;
                        }
                        self.state.objects().get(source).is_some_and(|state| {
                            let ObjectRole::Permanent(permanent) = &state.role else {
                                return false;
                            };
                            super::activation::source_symbol_is_ready(
                                symbol,
                                permanent.tapped,
                                || {
                                    !is_creature
                                        || self.continuously_controlled_since_controllers_turn(
                                            source, player,
                                        )
                                        || has_haste
                                },
                            )
                        })
                    })
                    .flat_map(|(ability_ordinal, _ability)| {
                        let choices =
                            self.effective_mana_ability_kind_choices(source, ability_ordinal);
                        if choices.is_empty() {
                            vec![ManaAbilityActivation {
                                source,
                                ability_ordinal,
                                mana_kind: None,
                                sacrifice: None,
                                counters_removed: None,
                            }]
                        } else {
                            choices
                                .into_iter()
                                .map(|mana_kind| ManaAbilityActivation {
                                    source,
                                    ability_ordinal,
                                    mana_kind: Some(mana_kind),
                                    sacrifice: None,
                                    counters_removed: None,
                                })
                                .collect()
                        }
                    });
                if sacrifice_costs {
                    activations
                        .flat_map(|activation| {
                            super::payment::nested_sacrifice::offers(self, player, activation)
                        })
                        .collect()
                } else {
                    activations.collect()
                }
            })
            .collect()
    }

    pub(super) fn mana_source_life_cost(&self, activation: ManaAbilityActivation) -> u32 {
        self.effective_mana_ability_definition(activation.source, activation.ability_ordinal)
            .and_then(flat_source_life_cost)
            .unwrap_or(0)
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
        self.with_mana_ability_inputs(object, |current, intrinsic| {
            self.mana_abilities_with_ordinals(current, intrinsic)
                .find_map(|(effective, ability)| (effective == ordinal).then_some(ability))
        })
        .flatten()
    }

    pub(super) fn effective_mana_ability_kind_choices(
        &self,
        object: ObjectId,
        ordinal: u32,
    ) -> Vec<crate::state::ManaKind> {
        let ability = self.effective_mana_ability_definition(object, ordinal);
        let activation = ability.and_then(|ability| ability.activation.as_ref());
        let intrinsic = activation.map_or_else(Vec::new, |activation| {
            activation
                .mana_kind_choices
                .iter()
                .copied()
                .map(crate::cardpack::map_mana_kind)
                .collect()
        });
        let program = ability
            .and_then(|ability| ability.programs.resolution)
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
            && let Some(controller) = self.controller(object)
            && let Ok(kinds) = self
                .rules_query()
                .qualified_land_mana_kinds(controller, scope)
        {
            let available = intrinsic
                .into_iter()
                .filter(|kind| kinds.contains(*kind))
                .collect::<Vec<_>>();
            if available.is_empty() {
                // An undefined choice still permits an activation with no output.
                return available;
            }
            available
        } else {
            intrinsic
        };
        let taps_source = activation.is_some_and(|activation| activation.taps_source);
        if !taps_source {
            return intrinsic;
        }
        let Ok(replacements) = self.land_tap_mana_replacements(object) else {
            return intrinsic;
        };
        match replacements.as_slice() {
            [] => intrinsic,
            [_] => Vec::new(),
            _ => replacements,
        }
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
    pub(in crate::game) fn source_mana_ability_still_usable(
        &self,
        activation: ManaAbilityActivation,
        original: &AbilityDefinition,
        player: PlayerId,
    ) -> bool {
        let Some(source) = self.object(activation.source) else {
            return false;
        };
        let ObjectRole::Permanent(permanent) = &source.role else {
            return false;
        };
        let Ok(current) = self.current_characteristics_shared(activation.source) else {
            return false;
        };
        if permanent.phased_out || current.controller != Some(player) {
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

fn is_mana_ability(ability: &AbilityDefinition) -> bool {
    ability.kind == AbilityKind::Activated
        && ability.traits.contains(&AbilityTrait::ManaAbility)
        && ability
            .activation
            .as_ref()
            .is_some_and(|activation| activation.is_mana_ability)
}

// A mana source that only requires a fixed payment of life has no choices
// or effects to announce before executing its ordinary mana program.
fn flat_source_life_cost(ability: &AbilityDefinition) -> Option<u32> {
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
