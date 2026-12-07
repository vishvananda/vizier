//! Validate trigger captures against their typed resolution contracts.
use crate::{AbilityDefinition, DefinitionCatalog};
use vizier_rules::ValueType;

pub(super) fn valid(ability: &AbilityDefinition, catalog: &DefinitionCatalog) -> bool {
    if let Some(trigger) = ability.source_attack_defender_target_trigger() {
        return trigger.additional_events.is_empty()
            && trigger.captures == [crate::TriggerCapture::DefendingPlayer];
    }
    ability.trigger.as_ref().is_none_or(|trigger| {
        crate::land_entry_counter_choice::ability_amount(catalog, ability).is_some()
            || crate::attached_source_return::valid_capture(ability, catalog)
            || super::attached_combat_sacrifice_capture::valid(ability, catalog, trigger)
            || attached_player_capture(ability, catalog)
            || (trigger.captures == [crate::TriggerCapture::StepAttachedObject]
                && trigger.event == crate::TriggerEventKind::StepOrPhase
                && trigger.step.is_some()
                && trigger.subject == crate::TriggerSubject::AttachedObject
                && trigger.additional_events.is_empty()
                && ability.traits.contains(&crate::AbilityTrait::UsesAttachedObject)
                && ability.programs.resolution.and_then(|id| catalog.program(id)).is_some_and(|program| {
                    program.parameters.iter().any(|parameter| {
                        matches!(parameter.value_type, ValueType::Object | ValueType::Target)
                    })
                }))
            || crate::aura_reincarnation::valid_capture(ability, catalog)
            || crate::is_enlist_keyword(catalog, ability)
            || crate::squad_program::valid(ability, catalog)
            || crate::annihilator_amount(catalog, ability).is_some()
            || crate::is_myriad_keyword(catalog, ability)
            || crate::haunt_program::valid_keyword(catalog, ability)
            || crate::is_increment_keyword(catalog, ability)
            || crate::caster_damage_program::amount(catalog, ability).is_some()
            || (trigger.captures == [crate::TriggerCapture::SpellCaster]
                && ability.resolution_payment.as_ref().is_some_and(|payment| {
                    matches!(payment.cost, crate::ResolutionPaymentCost::DynamicGeneric(
                        crate::ResolutionNumberExpression::SourcePower,
                    ))
                })
                && super::valid_dynamic_resolution_staging(ability))
            || crate::public_object_selection::observed_actor(catalog, ability).is_some()
            || trigger.captures.is_empty()
            || (trigger.captures == [crate::TriggerCapture::SpellManaSpent]
                && trigger.event == crate::TriggerEventKind::SpellCast
                && ability.active_zones.zones == [crate::AbilityZone::Battlefield]
                && ability.programs.resolution.and_then(|id| catalog.program(id)).is_some_and(|program| {
                    program.parameters.iter().filter(|p| p.value_type == ValueType::Int).count() == 1
                }))
            || super::exploit::valid_capture(ability, catalog, trigger)
            || super::zone_predecessor::valid_capture(ability, catalog, trigger)
            || super::zone_successor::valid_capture(ability, catalog, trigger)
            || (trigger.captures.as_slice() == [crate::TriggerCapture::ZoneChangeSuccessor]
                && trigger.event == crate::TriggerEventKind::ZoneChange
                && trigger.intervening_condition
                    == Some(crate::TriggerConditionDefinition::SoulbondAvailable)
                && ability
                    .programs
                    .resolution
                    .and_then(|id| catalog.program(id))
                    .is_some_and(|program| *program == crate::soulbond_program::program()))
            || super::gift::valid_capture(trigger)
            || crate::energy_cast::valid_capture(ability, catalog)
            || crate::player_counter_payment::valid_child(ability, catalog)
            || super::multikicker::valid_capture(ability, catalog, trigger)
            || ((trigger.captures.as_slice() == [crate::TriggerCapture::ConspirePaid]
                || trigger.captures.as_slice() == [crate::TriggerCapture::PriorSpellsCastThisTurn]
                || matches!(trigger.captures.as_slice(), [crate::TriggerCapture::ReplicatePayments(cost)] if match cost { crate::ReplicateCost::Mana(id) => catalog.cost(*id).is_some(), crate::ReplicateCost::Energy(count) => *count > 0 }))

                && trigger.event == crate::TriggerEventKind::SpellCast
                && ability.active_zones.zones == [crate::AbilityZone::Stack]
                && ability
                    .programs
                    .resolution
                    .and_then(|id| catalog.program(id))
                    .is_some_and(|program| {
                        program
                            .parameters
                            .iter()
                            .map(|p| p.value_type)
                            .eq([ValueType::Object, ValueType::Int])
                    }))
            || ((trigger.captures.as_slice() == [crate::TriggerCapture::ActivatedObject]
                || (trigger.captures.as_slice() == [crate::TriggerCapture::ActivatedStackAbility]
                    && trigger.activation_kind_filter == crate::TriggerActivationKindFilter::NonMana))
                && trigger.event == crate::TriggerEventKind::AbilityActivated
                && ability
                    .programs
                    .resolution
                    .and_then(|program| catalog.program(program))
                    .is_some_and(|program| {
                        program
                            .parameters
                            .iter()
                            .map(|parameter| parameter.value_type)
                            .eq([ValueType::Player, ValueType::Object])
                            || (trigger.captures.as_slice() == [crate::TriggerCapture::ActivatedObject]
                                && trigger.activation_cost_filter
                                    == crate::TriggerActivationCostFilter::TapsSource
                                && trigger.activation_kind_filter
                                    == crate::TriggerActivationKindFilter::Mana
                                && ability.traits.contains(&crate::AbilityTrait::ManaAbility)
                                && ability.traits.contains(&crate::AbilityTrait::OptionalResolution)
                                && crate::SnowManaBonus::decode(program).is_some())
                    }))
            || (trigger.captures.as_slice()
                == [crate::TriggerCapture::ActivePlayerUntappedLandsAtTurnStart]
                && trigger.observes(crate::TriggerEventKind::StepOrPhase)
                && trigger.step == Some(crate::TriggerStep::Upkeep)
                && ability
                    .programs
                    .resolution
                    .and_then(|program| catalog.program(program))
                    .is_some_and(|program| {
                        program
                            .parameters
                            .iter()
                            .map(|parameter| parameter.value_type)
                            .eq([ValueType::Player, ValueType::Int])
                    }))
            || (trigger.captures.as_slice() == [crate::TriggerCapture::DamagedBySourceThisTurnDied]
                && trigger.observes(crate::TriggerEventKind::StepOrPhase)
                && trigger.step == Some(crate::TriggerStep::End)
                && crate::damage_history_return::linked_sacrifice(catalog, ability.id).is_some())
            || (trigger.captures.as_slice() == [crate::TriggerCapture::LifeLost]
                && trigger.event == crate::TriggerEventKind::LifeChange
                && trigger.additional_events.is_empty()
                && ability.resolution_payment.is_some())
            || (trigger.captures.as_slice() == [crate::TriggerCapture::DefendingPlayer]
                && (trigger.observes(crate::TriggerEventKind::AttackersDeclared)
                    || trigger.observes(crate::TriggerEventKind::AttackerUnblocked)
                    || (trigger.event == crate::TriggerEventKind::BecomesBlocked
                        && trigger.subject == crate::TriggerSubject::Source
                        && trigger.additional_events.is_empty()))
                && ability
                    .programs
                    .resolution
                    .and_then(|program| catalog.program(program))
                    .is_some_and(|program| {
                        program
                            .parameters
                            .iter()
                            .map(|parameter| parameter.value_type)
                            .eq([ValueType::Player])
                            || *program == crate::chosen_attacking_program::program()
                    }))
            || (trigger.captures.as_slice() == [crate::TriggerCapture::DefendingPlayer]
                && trigger.event == crate::TriggerEventKind::Damage
                && trigger.subject == crate::TriggerSubject::AttachedObject
                && trigger.object_filter == Some(crate::TargetPredicate::Player)
                && ability
                    .programs
                    .resolution
                    .and_then(|program| catalog.program(program))
                    .is_some_and(|program| {
                        program
                            .parameters
                            .iter()
                            .map(|parameter| parameter.value_type)
                            .eq([ValueType::Player])
                    }))
            || (trigger.captures.as_slice()
                == [crate::TriggerCapture::DamageRecipientObject]
                && trigger.event == crate::TriggerEventKind::Damage
                && matches!(
                    trigger.subject,
                    crate::TriggerSubject::AttachedObject
                )
                && catalog.registries.card_types.id_for("Creature").is_some_and(|creature| {
                    trigger.object_filter
                        == Some(crate::TargetPredicate::PermanentTypes(vec![creature]))
                })
                && ability
                    .programs
                    .resolution
                    .and_then(|program| catalog.program(program))
                    .is_some_and(|program| {
                        program
                            .parameters
                            .iter()
                            .map(|parameter| parameter.value_type)
                            .eq([ValueType::Object])
                    }))
    })
}

fn attached_player_capture(ability: &AbilityDefinition, catalog: &DefinitionCatalog) -> bool {
    let Some(trigger) = &ability.trigger else {
        return false;
    };
    if trigger.event != crate::TriggerEventKind::AttackersDeclared
        || !trigger.additional_events.is_empty()
    {
        return false;
    }
    let Some(program) = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
    else {
        return false;
    };
    match (trigger.subject, trigger.captures.as_slice()) {
        (
            crate::TriggerSubject::AttacksAttachedPlayer,
            [crate::TriggerCapture::DefendingPlayer],
        ) => {
            *program
                == crate::attached_player_trigger_programs::attached_player_life_draw_gain_program()
        }
        (
            crate::TriggerSubject::PlayerAttacksSourceController,
            [crate::TriggerCapture::AttackingPlayer],
        ) => *program
            == crate::attached_player_trigger_programs::optional_attach_to_attacking_player_program(
            ),
        _ => false,
    }
}
