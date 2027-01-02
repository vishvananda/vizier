//! Validation of activated ability metadata and payment shapes.
use super::{is_any_color_mana_choices, valid_mana_kind_choices};
use crate::{AbilityDefinition, AbilityTrait};

pub(super) fn valid_activation_metadata(
    ability: &AbilityDefinition,
    catalog: &crate::DefinitionCatalog,
) -> bool {
    ability.activation.as_ref().is_none_or(|activation| {
        valid_condition_references(activation, catalog)
            // The condition and its program come together.
            && activation.conditions.iter().any(|condition| {
                condition.value == crate::ActivationConditionValue::AbilityConditionProgram
            }) == ability.programs.condition.is_some()
            && valid_cost_adjustment(activation, catalog)
            // Only a mana choice narrows to colors among permanents.
            && (activation.mana_colors_among.is_none()
                || (activation.is_mana_ability && !activation.mana_kind_choices.is_empty()))
            && if activation.is_mana_ability {
                ability
                    .programs
                    .resolution
                    .and_then(|program| catalog.program(program))
                    .is_some_and(|program| {
                        if program.required_capabilities.contains(
                            &vizier_rules::Capability::CoreAction(
                                vizier_rules::ActionKind::CreateContinuousEffect,
                            ),
                        ) {
                            let [contribution] = ability.programs.continuous.as_slice() else {
                                return false;
                            };
                            return ability.targets.is_empty()
                                && ability.mode_choice.is_none()
                                && ability.additional_costs.is_empty()
                                && ability.active_zones.zones.as_slice()
                                    == [crate::AbilityZone::Battlefield]
                                && activation.source_disposition
                                    == crate::ActivationSourceDisposition::None
                                && activation.mana_kind_choices.len() >= 2
                                && !activation.mana_kind_choices.contains(&crate::ManaKind::Colorless)
                                && catalog.program(*contribution).is_some_and(|contribution| {
                                    crate::mana_color_capture(program, contribution).is_some()
                                });
                        }
                        super::valid_mana_ability_parameters(ability, program, catalog)
                    })
            } else {
                activation.mana_kind_choices.is_empty()
            }
    })
}

/// A cost adjustment names a read-only program and a positive amount.
fn valid_cost_adjustment(
    activation: &crate::ActivationDefinition,
    catalog: &crate::DefinitionCatalog,
) -> bool {
    let value = activation.variable_mana_cost_value.is_none_or(|value| {
        catalog
            .program(value.value.program)
            .is_some_and(|program| program.kind == vizier_rules::ProgramKind::TriggerCondition)
    });
    value
        && activation.cost_adjustment.is_none_or(|adjustment| {
            (adjustment.per > 0 || adjustment.colored.is_some())
                && adjustment.colored.is_none_or(|colored| {
                    colored.total() > 0
                        && adjustment.direction == crate::ActivationCostDirection::Reduction
                        && adjustment.count == crate::ActivationCostCount::Condition
                })
                && catalog.program(adjustment.program).is_some_and(|program| {
                    program.kind == vizier_rules::ProgramKind::TriggerCondition
                })
        })
}

pub(super) fn valid_condition_references(
    activation: &crate::ActivationDefinition,
    catalog: &crate::DefinitionCatalog,
) -> bool {
    activation.conditions.iter().all(|condition| {
        if let crate::ActivationConditionValue::ActivatorGraveyardSubtype(subtype) = condition.value
        {
            catalog.registries.subtypes.get(subtype).is_some()
        } else {
            true
        }
    })
}

/// A cost paid with cards of the hand leaves the tap states of the
/// battlefield alone, so it stands beside an untap symbol (rule 602.2b).
fn pays_from_hand(cost: &crate::AdditionalCostDefinition) -> bool {
    matches!(
        cost,
        crate::AdditionalCostDefinition::DiscardHand
            | crate::AdditionalCostDefinition::DiscardChosenCard
            | crate::AdditionalCostDefinition::DiscardPermanentsOfType { .. }
            | crate::AdditionalCostDefinition::DiscardMatching { .. }
    )
}

pub(super) fn valid_activated_ability_shape(ability: &AbilityDefinition) -> bool {
    let Some(activation) = &ability.activation else {
        return false;
    };
    let has_mana_trait = ability.traits.contains(&AbilityTrait::ManaAbility);
    let counted_untap = matches!(
        ability.additional_costs.as_slice(),
        [crate::AdditionalCostDefinition::UntapPermanentCount { .. }]
    );
    // Both stack and mana activations use the same untap-symbol payment.
    let untap_symbol_is_valid = !activation.untaps_source
        || (!activation.taps_source
            && activation.authority == crate::ActivationAuthority::Controller
            && activation.loyalty_cost.is_none()
            && activation.dynamic_mana_cost.is_none()
            && activation.variable_mana_cost_counter.is_none()
            && activation.source_disposition == crate::ActivationSourceDisposition::None
            && activation.source_counter_cost.is_none()
            && ability.active_zones.zones.as_slice() == [crate::AbilityZone::Battlefield]
            && (counted_untap || ability.additional_costs.iter().all(pays_from_hand)));
    let loyalty_is_valid = activation.loyalty_cost.is_some()
        == ability.traits.contains(&AbilityTrait::LoyaltyAbility)
        && activation.loyalty_cost.is_none_or(|_| {
            !activation.is_mana_ability
                && activation.mana_cost.is_none()
                && activation.dynamic_mana_cost.is_none()
                && activation.source_counter_cost.is_none()
                && activation.variable_mana_cost_counter.is_none()
                && !activation.taps_source
                && activation.source_disposition == crate::ActivationSourceDisposition::None
                && activation.timing == crate::ActivationTiming::Sorcery
                && activation.tracking == crate::ActivationTracking::OnceEachTurn
                && activation.authority == crate::ActivationAuthority::Controller
        });
    let choices_are_canonical = valid_mana_kind_choices(&activation.mana_kind_choices);
    let choice_shape_is_valid = if activation.is_mana_ability {
        choices_are_canonical
    } else {
        activation.mana_kind_choices.is_empty()
            || is_any_color_mana_choices(&activation.mana_kind_choices)
    };
    let mana_restrictions_are_valid = activation.mana_spend_restrictions.len()
        <= crate::MAXIMUM_MANA_SPEND_RESTRICTIONS
        && activation
            .mana_spend_restrictions
            .windows(2)
            .all(|pair| pair[0] < pair[1])
        && (activation.is_mana_ability
            || activation.mana_spend_restrictions.is_empty()
            || activation.mana_spend_restrictions == ability.resolution_mana_spend_restrictions);
    let source_counter_cost_is_valid = activation
        .source_counter_cost
        .is_none_or(|cost| cost.count > 0);
    let variable_mana_cost_counter_is_valid = activation
        .variable_mana_cost_counter
        .is_none_or(|counter| counter.runtime_tag() > 0);
    let conditions_are_valid = valid_activation_conditions(activation);
    let noted_mana_kind_is_valid = activation.notes_mana_kind_slot.is_none()
        || (activation.mana_cost.is_some() && !activation.is_mana_ability);
    let dynamic_mana_cost_is_valid = match activation.dynamic_mana_cost {
        None => true,
        Some(
            crate::ActivationManaCost::AttachedObjectManaCost
            | crate::ActivationManaCost::SourceObjectManaCost
            | crate::ActivationManaCost::SourceObjectManaValue,
        ) => activation.mana_cost.is_none(),
        Some(crate::ActivationManaCost::Waterbend) => activation.mana_cost.is_some(),
    };
    (ability.additional_costs.len() <= 1 || crate::cost_list_payable(&ability.additional_costs))
        && ability.trigger.is_none()
        && ability.static_contributions.is_empty()
        && ability.programs.cost.is_none()
        && ability.programs.resolution.is_some()
        && activation.is_mana_ability == has_mana_trait
        && loyalty_is_valid
        && untap_symbol_is_valid
        // The payment reserves the permanents until the mana abilities are
        // done, which no mana ability can do for its own cost.
        && (!counted_untap || !activation.is_mana_ability)
        && noted_mana_kind_is_valid
        && dynamic_mana_cost_is_valid
        && choice_shape_is_valid
        && mana_restrictions_are_valid
        && source_counter_cost_is_valid
        && variable_mana_cost_counter_is_valid
        && conditions_are_valid
        && if activation.is_mana_ability {
            activation.authority == crate::ActivationAuthority::Controller
                && (activation.mana_cost.is_some()
                    || activation.dynamic_mana_cost.is_some()
                    || activation.taps_source
                    || activation.untaps_source
                    || activation.source_disposition.leaves_battlefield()
                    || !ability.additional_costs.is_empty()
                    || activation.mana_cost.is_some()
                    || activation.source_counter_cost.is_some()
                    || ability.activation_time_source_counter_payment().is_some())
        } else {
            activation.mana_cost.is_some()
                || activation.loyalty_cost.is_some()
                || activation.taps_source
                || activation.untaps_source
                || activation.dynamic_mana_cost.is_some()
                || !ability.additional_costs.is_empty()
                || activation.source_counter_cost.is_some()
                || activation.source_disposition.leaves_battlefield()
        }
}

fn valid_activation_conditions(activation: &crate::ActivationDefinition) -> bool {
    activation.conditions.len() <= crate::MAXIMUM_ACTIVATION_CONDITIONS
        && activation
            .conditions
            .windows(2)
            .all(|pair| pair[0] < pair[1])
        && activation
            .conditions
            .iter()
            .all(|condition| match condition.value {
                crate::ActivationConditionValue::SourceClassLevel
                | crate::ActivationConditionValue::ActivatorHandSize
                | crate::ActivationConditionValue::ActivatorDistinctCreaturePowerCount
                | crate::ActivationConditionValue::CreatureCardsAboveSource
                | crate::ActivationConditionValue::SourceCounterCount(_)
                | crate::ActivationConditionValue::ActivatorControlsSnowLand
                | crate::ActivationConditionValue::ActivatorControlsSnowMountain
                | crate::ActivationConditionValue::DefendingPlayerControlsSnowLand => {
                    condition.operand >= 0
                }
                crate::ActivationConditionValue::SourcePower => {
                    condition.comparison == vizier_rules::IntegerComparison::GreaterThanOrEqual
                }
                crate::ActivationConditionValue::ActivatorSpellsCastThisTurn(_)
                | crate::ActivationConditionValue::MaximumOpponentPoison
                | crate::ActivationConditionValue::ActivatorGraveyardCardTypes => {
                    condition.comparison == vizier_rules::IntegerComparison::GreaterThanOrEqual
                        && condition.operand > 0
                }
                crate::ActivationConditionValue::ActivatorCreatureTotalPower => {
                    condition.comparison == vizier_rules::IntegerComparison::GreaterThanOrEqual
                        && condition.operand >= 0
                }
                crate::ActivationConditionValue::ActivatorObjectCount(count) => {
                    count.accepts_bound(condition.comparison, condition.operand)
                }
                crate::ActivationConditionValue::ActivatorGraveyardSubtype(_)
                | crate::ActivationConditionValue::ActivatorControlsCreaturePowerAtLeast(_)
                | crate::ActivationConditionValue::SourceIsBlocked
                | crate::ActivationConditionValue::SourceAttackedThisTurn
                | crate::ActivationConditionValue::SourceIsAttacking
                | crate::ActivationConditionValue::ActivatorAttackedThisTurn
                | crate::ActivationConditionValue::CreaturesDiedThisTurn
                | crate::ActivationConditionValue::ActivatorControlsCreatureWithFlying
                | crate::ActivationConditionValue::AttachedObjectIsWhite
                | crate::ActivationConditionValue::ActivatorHasCitysBlessing
                | crate::ActivationConditionValue::AbilityConditionProgram => {
                    condition.comparison == vizier_rules::IntegerComparison::GreaterThanOrEqual
                        && condition.operand == 1
                }
            })
}
