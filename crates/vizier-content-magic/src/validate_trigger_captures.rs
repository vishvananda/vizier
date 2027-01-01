//! Validate trigger captures against their typed resolution contracts.
use crate::{AbilityDefinition, DefinitionCatalog};
use vizier_rules::ValueType;

pub(super) fn valid(ability: &AbilityDefinition, catalog: &DefinitionCatalog) -> bool {
    if !crate::completed_vote::valid(ability, catalog) {
        return false;
    }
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
            || (crate::aura_reincarnation::valid_capture(ability, catalog)
                && crate::aura_reincarnation::valid_operands(ability, catalog))
            || super::block_pair_capture::valid(ability, catalog, trigger)
            || crate::is_enlist_keyword(catalog, ability)
            || crate::squad_program::valid(ability, catalog)
            || crate::annihilator_amount(catalog, ability).is_some()
            || crate::is_myriad_keyword(catalog, ability)
            || crate::haunt_program::valid_keyword(catalog, ability)
            || crate::is_increment_keyword(catalog, ability)
            || event_player(ability, catalog, trigger)
            || crate::event_values::valid_capture(ability, catalog, trigger)
            || crate::event_members::valid_capture(ability, catalog, trigger)
            || (trigger.captures == [crate::TriggerCapture::SpellCaster]
                && ability.resolution_payment.as_ref().is_some_and(|payment| {
                    matches!(payment.cost, crate::ResolutionPaymentCost::DynamicGeneric(
                        crate::ResolutionNumberExpression::SourcePower,
                    ))
                })
                && super::valid_dynamic_resolution_staging(ability))
            || crate::public_object_selection::observed_actor(catalog, ability).is_some()
            || trigger.captures.is_empty()
            || (matches!(trigger.captures.as_slice(), [capture] if capture.is_spell_payment())
                && trigger.event == crate::TriggerEventKind::SpellCast
                // The cast observers of the battlefield and of graveyards
                // both capture the payment (rule 113.6m).
                && !ability.active_zones.zones.is_empty()
                && ability.active_zones.zones.iter().all(|zone| {
                    matches!(
                        zone,
                        crate::AbilityZone::Battlefield | crate::AbilityZone::Graveyard
                    )
                })
                && ability.programs.resolution.and_then(|id| catalog.program(id)).is_some_and(|program| {
                    // An intervening "if" can be the only reader of the payment.
                    program.parameters.iter().filter(|p| p.value_type == ValueType::Int).count() <= 1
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
            || super::entry_amount::valid_capture(ability, catalog, trigger)
            || (matches!(trigger.captures.as_slice(), [crate::TriggerCapture::PriorQualifiedCasts(_)])
                && trigger.event == crate::TriggerEventKind::SpellCast
                && ability.programs.resolution.and_then(|id| catalog.program(id)).is_some_and(|program| {
                    program.parameters.iter().filter(|p| p.value_type == ValueType::Int).count() == 1
                }))
            || ((trigger.captures.as_slice() == [crate::TriggerCapture::ConspirePaid]
                || trigger.captures.as_slice() == [crate::TriggerCapture::PriorSpellsCastThisTurn]
                || matches!(trigger.captures.as_slice(), [crate::TriggerCapture::ReplicatePayments(cost)] if match cost { crate::ReplicateCost::Mana(id) => catalog.cost(*id).is_some(), crate::ReplicateCost::Energy(count) | crate::ReplicateCost::Casualty(count) => *count > 0, crate::ReplicateCost::SpellMana => true }))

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
                    && matches!(
                        trigger.activation_kind_filter,
                        crate::TriggerActivationKindFilter::NonMana
                            | crate::TriggerActivationKindFilter::Loyalty
                    )))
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
                            // A program that names the tapped permanent by
                            // role takes no stored value by its position.
                            || (trigger.captures.as_slice() == [crate::TriggerCapture::ActivatedObject]
                                && trigger.activation_cost_filter
                                    == crate::TriggerActivationCostFilter::TapsSource
                                && trigger.activation_kind_filter
                                    == crate::TriggerActivationKindFilter::Mana
                                && crate::event_parameter(program, crate::EventRole::Object).is_some())
                            || (trigger.captures.as_slice() == [crate::TriggerCapture::ActivatedObject]
                                && trigger.activation_cost_filter
                                    == crate::TriggerActivationCostFilter::TapsSource
                                && trigger.activation_kind_filter
                                    == crate::TriggerActivationKindFilter::Mana
                                && ability.traits.contains(&crate::AbilityTrait::ManaAbility)
                                && ability.traits.contains(&crate::AbilityTrait::OptionalResolution)
                                && crate::SnowManaBonus::decode(program).is_some())
                    }))
            || (trigger.captures.as_slice() == [crate::TriggerCapture::ActivatedStackAbility]
                && trigger.event == crate::TriggerEventKind::BecomesTarget
                && ability
                    .programs
                    .resolution
                    .and_then(|program| catalog.program(program))
                    .is_some_and(|program| {
                        program
                            .parameters
                            .iter()
                            .filter(|parameter| parameter.value_type == ValueType::Object)
                            .count()
                            == 1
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
            || life_change_amount(ability, catalog)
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

/// A cast, draw, discard, attack or entry can supply a player distinct from the controller.
/// Exactly one player parameter must consume this capture. The results of the
/// program's own actions are not event values.
fn event_player(
    ability: &AbilityDefinition,
    catalog: &DefinitionCatalog,
    trigger: &crate::TriggerDefinition,
) -> bool {
    let caster = trigger.captures == [crate::TriggerCapture::SpellCaster]
        && trigger.event == crate::TriggerEventKind::SpellCast
        && matches!(
            trigger.from_zone,
            None | Some(crate::AbilityZone::Graveyard)
        )
        && matches!(
            trigger.observation_condition,
            None | Some(
                crate::TriggerObservationCondition::SpellManaValueAtMost(_)
                    | crate::TriggerObservationCondition::SpellManaValueAtLeast(_)
                    | crate::TriggerObservationCondition::SpellCardProperty(_)
                    | crate::TriggerObservationCondition::QualifiedSpellCastOrdinal { .. }
            )
        );
    let drawer = trigger.captures == [crate::TriggerCapture::DrawingPlayer]
        && trigger.event == crate::TriggerEventKind::DrawCard
        && trigger.from_zone.is_none()
        && trigger.to_zone.is_none()
        && matches!(
            trigger.observation_condition,
            None | Some(crate::TriggerObservationCondition::DrawOrdinal(1..))
        )
        && matches!(
            trigger.controller_scope,
            crate::TriggerControllerScope::Any
                | crate::TriggerControllerScope::SourceController
                | crate::TriggerControllerScope::OpponentOfSourceController
        );
    let defender = trigger.captures == [crate::TriggerCapture::DefendingPlayer]
        && trigger.event == crate::TriggerEventKind::AttackersDeclared
        && trigger.subject == crate::TriggerSubject::Source
        && trigger.from_zone.is_none()
        && trigger.to_zone.is_none()
        && trigger.observation_condition.is_none()
        && trigger.object_filter.is_none();
    let entrant = trigger.captures == [crate::TriggerCapture::BattlefieldEntryController]
        && trigger.event == crate::TriggerEventKind::ZoneChange
        && trigger.from_zone.is_none()
        && trigger.to_zone == Some(crate::AbilityZone::Battlefield)
        && trigger.controller_scope == crate::TriggerControllerScope::OpponentOfSourceController
        && trigger.observation_condition.is_none();
    let caster_payment = caster
        && ability.resolution_payment.as_ref().is_some_and(|payment| {
            matches!(payment.cost, crate::ResolutionPaymentCost::Fixed(_))
                && payment.payer == crate::TriggerPlayer::SubjectController
                && (payment.effect_on == crate::ResolutionPaymentOutcome::Paid
                    || (payment.effect_on == crate::ResolutionPaymentOutcome::Declined
                        && trigger.controller_scope
                            == crate::TriggerControllerScope::OpponentOfSourceController))
                && payment.preparation_program.is_none()
                && payment.alternate_program.is_none()
        })
        && crate::ability_contract::unstaged_metadata_except_payment(ability);
    if !(defender
        || trigger.captures_discarding_player()
        || trigger.captures_discard_cause()
        || ((caster || drawer || entrant) && trigger.subject == crate::TriggerSubject::Any))
        || !trigger.additional_events.is_empty()
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || ability.kind != crate::AbilityKind::Triggered
        || !(crate::ability_contract::unstaged_metadata(ability) || caster_payment)
        || !ability.targets.is_empty()
        || !ability.programs.continuous.is_empty()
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
    let controller = crate::trigger_controller_parameter(program);
    program.kind == vizier_rules::ProgramKind::TriggerResolution
        && program
            .captures
            .iter()
            .filter(|capture| capture.tag < vizier_rules::FIRST_RESULT_CAPTURE)
            .count()
            == usize::from(controller.is_some())
        && program.parameters.len() == 1 + usize::from(controller.is_some())
        && program
            .parameters
            .iter()
            .all(|parameter| parameter.value_type == ValueType::Player)
}

/// A direct read of one committed life change has a single integer
/// input. The repeated-payment consumer has its own contract above.
fn life_change_amount(ability: &AbilityDefinition, catalog: &DefinitionCatalog) -> bool {
    use crate::{TriggerCapture as Capture, TriggerEventKind as Event};
    let Some(trigger) = ability.trigger.as_ref() else {
        return false;
    };
    matches!(
        (trigger.event, trigger.captures.as_slice()),
        (Event::LifeChange, [Capture::LifeLost]) | (Event::LifeGain, [Capture::LifeGained])
    ) && trigger.subject == crate::TriggerSubject::Any
        && matches!(
            trigger.controller_scope,
            crate::TriggerControllerScope::SourceController
                | crate::TriggerControllerScope::OpponentOfSourceController
                | crate::TriggerControllerScope::Any
        )
        && trigger.additional_events.is_empty()
        && trigger.step.is_none()
        && trigger.from_zone.is_none()
        && trigger.to_zone.is_none()
        && trigger.object_filter.is_none()
        && !trigger.exclude_source
        // A condition of the event that reads no value of it leaves the amount.
        && trigger.condition_program.is_none_or(|id| {
            catalog.program(id).is_some_and(|program| {
                !crate::reads_event_values(program)
                    && program
                        .parameters
                        .iter()
                        .all(|parameter| parameter.value_type != ValueType::Int)
            })
        })
        && trigger.intervening_condition.is_none()
        && trigger.observation_condition.is_none()
        // A mana payment that is offered once keeps the captured amount for its
        // own effect program.
        && ability.resolution_payment.as_ref().is_none_or(|payment| {
            matches!(payment.cost, crate::ResolutionPaymentCost::Fixed(_))
                && payment.preparation_program.is_none()
                && payment.alternate_program.is_none()
        })
        && ability.resolution_sacrifice.is_none()
        && ability.resolution_number_choice.is_none()
        && ability.mode_choice.is_none()
        && ability
            .programs
            .resolution
            .and_then(|id| catalog.program(id))
            .is_some_and(|program| {
                program
                    .parameters
                    .iter()
                    .filter(|p| p.value_type == ValueType::Int)
                    .count()
                    == 1
            })
}
