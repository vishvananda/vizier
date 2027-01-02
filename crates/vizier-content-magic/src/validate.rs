#[path = "validate_created_payloads.rs"]
mod created_payloads;
#[path = "validate_trigger_subject.rs"]
mod trigger_subject;
use trigger_subject::{
    valid_combat_role_trigger_shape, valid_trigger_subject, valid_watch_condition,
};
#[path = "validate_dynamic_staging.rs"]
mod dynamic_staging;
pub(crate) use dynamic_staging::valid_dynamic_resolution_staging;
#[path = "validate_activated.rs"]
mod activated;
#[path = "validate_attached_activation_trigger.rs"]
mod attached_activation_trigger;
#[path = "validate_attached_combat_sacrifice_capture.rs"]
mod attached_combat_sacrifice_capture;
#[path = "validate_block_pair_capture.rs"]
mod block_pair_capture;
#[path = "validate_casting_branch.rs"]
mod casting_branch;
#[path = "validate_entry_amount.rs"]
mod entry_amount;
#[path = "validate_escalate.rs"]
mod escalate;
#[path = "validate_gift.rs"]
mod gift;
#[path = "validate_hideaway_link.rs"]
mod hideaway_link;
use crate::{
    AbilityDefinition, AbilityKind, AbilityLinkRole, AbilityTrait, AbilityZone, ArtifactError,
    DefinitionCatalog, ManaColor, ManaKind, decode_static_cost_modifier,
    decode_static_land_play_permission, decode_static_mana_permission, decode_static_operation,
    decode_static_restriction,
};
use activated::valid_activated_ability_shape;
use std::collections::BTreeSet;
use vizier_rules::{CaptureSpec, PlayActions, ValueType};
#[cfg(test)]
#[path = "validate_activated_mana_cost_tests.rs"]
pub(crate) mod activated_mana_cost_tests;
#[path = "validate_exploit.rs"]
mod exploit;
#[path = "validate_imprint_link.rs"]
mod imprint_link;
#[path = "validate_miracle.rs"]
mod miracle;
#[path = "validate_resolution_number.rs"]
mod resolution_number;
#[path = "validate_resolution_selection.rs"]
mod resolution_selection;
#[path = "validate_static_contribution.rs"]
mod static_contribution;
#[path = "validate_subgame.rs"]
mod subgame;
#[path = "validate_trigger_captures.rs"]
mod trigger_captures;
#[path = "validate_zone_predecessor.rs"]
mod zone_predecessor;
#[path = "validate_zone_successor.rs"]
mod zone_successor;

#[doc(hidden)]
pub fn catalog_ability_shapes(catalog: &DefinitionCatalog) -> Result<(), ArtifactError> {
    crate::dungeon_catalog::validate(catalog).map_err(|_| ArtifactError::InvalidReference)?;
    catalog
        .validate_ability_owners()
        .map_err(|_| ArtifactError::InvalidReference)?;
    if catalog.cards.iter().any(|card| {
        card.layout == crate::Layout::Emblem && !crate::emblem::valid_template(catalog, card.id)
    }) {
        return Err(ArtifactError::InvalidReference);
    }
    ability_shapes_from(catalog, 0)
}

// The admitted extension boundary proves that old owners and their linked
// groups cannot acquire new abilities before using a nonzero starting row.
pub(crate) fn ability_shapes_from(
    catalog: &DefinitionCatalog,
    start: usize,
) -> Result<(), ArtifactError> {
    for ability in catalog.abilities.iter().skip(start) {
        if !valid_ability_shape(ability)
            || ability.trigger.as_ref().is_some_and(|trigger| {
                if let crate::TriggerSubject::ControlledCreatureSubtypeCombatDamage(subtype) =
                    trigger.subject
                {
                    catalog.registries.subtypes.get(subtype).is_none()
                } else {
                    false
                }
            })
            || !valid_added_cast_costs(ability, catalog)
            || !crate::emblem::valid_binding(catalog, ability)
            || !crate::named_conjure::valid_binding(catalog, ability)
            || !crate::opponent_target_groups::valid(ability)
            || !valid_untyped_selected_effects(ability, catalog)
            || !valid_equivalent_grants(ability, catalog)
            || !valid_activation_program(ability, catalog)
            || !valid_ability_link(ability, catalog)
            || !crate::exalted::valid_counter_payload(catalog, ability)
            || !crate::combat_pair_keyword::valid_if_pair(catalog, ability)
            || !valid_room_door_trigger_owner(ability, catalog)
            || !valid_watch_condition(ability, catalog)
            || !crate::trigger_rule::valid(ability, catalog)
            || !valid_mana_spend_restrictions(ability, catalog)
            || !valid_variable_mana_life_gain_bound(ability)
            || !resolution_number::valid_choice(ability, catalog)
            || !subgame::valid_stage(ability, catalog)
            || !miracle::valid(catalog, ability)
            || (ability
                .resolution_sacrifice
                .as_ref()
                .is_some_and(|sacrifice| sacrifice.minimum > 1)
                && crate::annihilator_amount(catalog, ability).is_none())
        {
            return Err(ArtifactError::InvalidAbilityShape(ability.id.index()));
        }
    }
    one_spell_ability_of_each_face(catalog, start)
}

/// Rule 608.2c. The engine resolves the first spell ability of a face, and
/// none after it. Every other form of a spell is data of that one ability, as
/// a fused or a second half is data of its own face. Only the owners of the
/// abilities from `start` are read, each once.
fn one_spell_ability_of_each_face(
    catalog: &DefinitionCatalog,
    start: usize,
) -> Result<(), ArtifactError> {
    let mut owners = BTreeSet::new();
    for ability in catalog.abilities.iter().skip(start) {
        let crate::AbilityOwner::Face(owner) = ability.owner else {
            continue;
        };
        if !owners.insert(owner) {
            continue;
        }
        let mut spells = catalog
            .face(owner)
            .into_iter()
            .flat_map(|face| &face.abilities)
            .filter_map(|id| catalog.ability(*id))
            .filter(|ability| {
                ability.kind == AbilityKind::Spell
                    && ability.traits.contains(&AbilityTrait::SpellAbility)
                    && !ability.traits.contains(&AbilityTrait::AuraSpell)
                    && ability.programs.resolution.is_some()
            });
        if let Some(second) = spells.nth(1) {
            return Err(ArtifactError::SecondSpellAbility(second.id.index()));
        }
    }
    Ok(())
}

/// Each program of the ability that a continuous effect runs: of its
/// resolution, of its modes and of its static contributions.
fn continuous_effect_programs(
    ability: &AbilityDefinition,
) -> impl Iterator<Item = &crate::ProgramId> {
    ability
        .programs
        .continuous
        .iter()
        .chain(ability.mode_choice.iter().flat_map(|choice| {
            choice
                .modes
                .iter()
                .flat_map(|mode| mode.continuous_programs.iter())
        }))
        .chain(
            ability
                .static_contributions
                .iter()
                .map(|contribution| &contribution.program),
        )
}

fn valid_equivalent_grants(ability: &AbilityDefinition, catalog: &DefinitionCatalog) -> bool {
    continuous_effect_programs(ability).all(|id| {
        let Some(program) = catalog.program(*id) else {
            return false;
        };
        if let Ok(crate::StaticOperation::GrantAbility {
            ordinal,
            only_if_no_rampage: true,
            independent: true,
        }) = decode_static_operation(program)
        {
            return ability.kind == AbilityKind::Activated
                && ability.mode_choice.is_none()
                && ability.programs.continuous.len() == 1
                && ability
                    .programs
                    .resolution
                    .and_then(|id| catalog.program(id))
                    .is_some_and(valid_equivalent_grant_resolution)
                && program.captures.as_slice()
                    == [CaptureSpec {
                        tag: 0,
                        kind: vizier_rules::CaptureKind::LockedTarget,
                        value_type: ValueType::Target,
                    }]
                && catalog
                    .ability_on_owner(ability.owner, ordinal)
                    .and_then(|id| catalog.ability(id))
                    .is_some_and(|granted| {
                        crate::equivalent_counter_payment_trigger(catalog, granted, granted)
                    });
        }
        true
    })
}

// Only a counter proposal may precede this resolution-time query. Zone moves
// and other deferred plans require their own staged-state contract.
fn valid_equivalent_grant_resolution(program: &vizier_rules::Program) -> bool {
    use vizier_rules::{ActionKind, Operation, ProposalKind};
    let mut counter = false;
    let mut grant = false;
    for operation in &program.operations {
        if let Operation::ProposeEvent {
            kind: ProposalKind::CounterChange,
            ..
        } = operation
        {
            if counter || grant {
                return false;
            }
            counter = true;
        } else if let Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect,
            continuation_slot: None,
            ..
        } = operation
        {
            if grant {
                return false;
            }
            grant = true;
        } else if !matches!(
            operation,
            Operation::ConstInt { .. }
                | Operation::ConstBool { .. }
                | Operation::ConstDuration { .. }
                | Operation::Query { .. }
                | Operation::Select { .. }
                | Operation::ValidateTarget { .. }
                | Operation::AsTarget { .. }
                | Operation::Capture { .. }
                | Operation::Return
        ) {
            return false;
        }
    }
    grant
}

fn valid_room_door_trigger_owner(ability: &AbilityDefinition, catalog: &DefinitionCatalog) -> bool {
    let Some(trigger) = &ability.trigger else {
        return true;
    };
    if !trigger.observes(crate::TriggerEventKind::RoomDoorUnlocked) {
        return true;
    }
    let crate::AbilityOwner::Face(owner) = ability.owner else {
        return false;
    };
    let Some(face) = catalog.face(owner) else {
        return false;
    };
    let Some(card) = catalog.card(face.card) else {
        return false;
    };
    let Some(room) = catalog.registries.subtypes.id_for("Room") else {
        return false;
    };
    ability.active_zones.zones == [AbilityZone::Battlefield]
        && card.layout == crate::Layout::Split
        && card.faces.len() == 2
        && card.faces.contains(&owner)
        && card.faces.iter().all(|id| {
            catalog
                .face(*id)
                .is_some_and(|face| face.type_line.subtypes.contains(&room))
        })
}

/// A life-gain bound counts mana spent on this ability's variable cost, so it
/// requires a variable mana requirement that admits the counted kind.
fn valid_variable_mana_life_gain_bound(ability: &AbilityDefinition) -> bool {
    match ability.variable_mana_life_gain_bound {
        None => true,
        Some(kind) => ability
            .variable_mana_requirement
            .is_some_and(|kinds| kinds.contains(kind)),
    }
}

fn valid_mana_spend_restrictions(ability: &AbilityDefinition, catalog: &DefinitionCatalog) -> bool {
    let valid = |restrictions: &[crate::ManaSpendRestrictionDefinition]| {
        restrictions.iter().all(|restriction| match restriction {
            crate::ManaSpendRestrictionDefinition::Term(term) => {
                term.is_registered(&catalog.registries)
            }
            crate::ManaSpendRestrictionDefinition::Rider(rider) => {
                rider.is_registered(&catalog.registries)
            }
            crate::ManaSpendRestrictionDefinition::NotForGenericCosts => true,
            // Only the engine notes a producer; no ability states one.
            crate::ManaSpendRestrictionDefinition::ProducedBy(_) => false,
        })
    };
    ability
        .activation
        .as_ref()
        .is_none_or(|activation| valid(&activation.mana_spend_restrictions))
        && valid(&ability.resolution_mana_spend_restrictions)
}

fn valid_ability_link(ability: &AbilityDefinition, catalog: &DefinitionCatalog) -> bool {
    if !created_payloads::valid(catalog, ability) {
        return false;
    }
    if crate::next_spell_copy::is_payload(catalog, ability)
        && crate::next_spell_copy::paired_producer(catalog, ability).is_none()
    {
        return false;
    }
    if let Some(valid) = hideaway_link::valid(ability, catalog) {
        return valid;
    }
    if let Some(valid) = crate::validate_linked_target_exile::valid(ability, catalog) {
        return valid;
    }
    if let Some(valid) = crate::validate_champion_link::valid(ability, catalog) {
        return valid;
    }
    if let Some(valid) = imprint_link::valid(ability, catalog) {
        return valid;
    }
    let Some(link) = ability.link else {
        return true;
    };
    if !matches!(
        link.role,
        AbilityLinkRole::LinkedReference | AbilityLinkRole::Pair
    ) {
        return true;
    }
    let Some(intrinsic_abilities) = catalog.intrinsic_abilities(ability.owner) else {
        return false;
    };
    let intrinsic = intrinsic_abilities.contains(&ability.id);
    // A static ability or a resolution grants the reference (rule 603.7).
    let granted_reference = !intrinsic
        && link.role == AbilityLinkRole::LinkedReference
        && catalog.abilities.iter().any(|grant| {
            grant.owner == ability.owner
                && continuous_effect_programs(grant).any(|id| {
                    catalog.program(*id).is_some_and(|program| {
                        crate::decode_static_operations(program).is_ok_and(|operations| {
                            operations.iter().any(|operation| {
                                matches!(operation, crate::StaticOperation::GrantAbility { ordinal, .. } if *ordinal == ability.ordinal)
                            })
                        })
                    })
                })
        });
    if (link.role == AbilityLinkRole::LinkedReference) != (intrinsic || granted_reference) {
        return false;
    }
    let mut references = 0;
    let mut pairs = 0;
    for candidate in &catalog.abilities {
        let Some(candidate_link) = candidate.link else {
            continue;
        };
        if candidate.owner != ability.owner || candidate_link.group != link.group {
            continue;
        }
        match candidate_link.role {
            AbilityLinkRole::LinkedReference => references += 1,
            AbilityLinkRole::Pair => pairs += 1,
            // A created trigger is the payload its producer arms.
            role @ AbilityLinkRole::Custom(_)
                if role == crate::CREATED_WATCH_LINK_ROLE
                    || role == crate::CREATED_NEXT_LINK_ROLE
                    || role == crate::REFLEXIVE_LINK_ROLE
                    || role == crate::GRANTED_SPELL_LINK_ROLE
                    || role == crate::MANA_SPENT_LINK_ROLE
                    || role == crate::PLAY_RIDER_LINK_ROLE =>
            {
                pairs += 1;
            }
            AbilityLinkRole::Exiler | AbilityLinkRole::Imprint | AbilityLinkRole::Custom(_) => {}
        }
    }
    let source_reflexive = ability.trigger.as_ref().is_some_and(|trigger| {
        trigger.event == crate::TriggerEventKind::Reflexive
            && trigger.subject == crate::TriggerSubject::Source
    });
    // A created ability that schedules another one is the reference of a group
    // of its own, and keeps the link to what created it.
    let has_creator = references == 1
        || references == 0
            && catalog
                .linked_ability_with_role(ability.id, AbilityLinkRole::LinkedReference)
                .and_then(|creator| catalog.ability(creator)?.link)
                .is_some_and(|creator| creator.creates(link));
    has_creator
        && pairs == 1
        && (!source_reflexive
            || crate::regeneration_shield_rider::for_child(catalog, ability).is_some()
            || crate::regeneration_shield_rider::is_control_child(catalog, ability))
}

fn valid_trigger_shape(ability: &AbilityDefinition, trigger: &crate::TriggerDefinition) -> bool {
    let has_zone_pattern = trigger.from_zone.is_some() || trigger.to_zone.is_some();
    let valid_zone_pattern = if trigger.observes(crate::TriggerEventKind::ZoneChange) {
        has_zone_pattern
    } else {
        !has_zone_pattern
            || trigger.observes_graveyard_activation()
            // The zone of the source of an observed activation.
            // And the printed words of a permanent that watches its own
            // loss of control, which a delayed ability does not have.
            || (matches!(
                trigger.event,
                crate::TriggerEventKind::AbilityActivated
                    | crate::TriggerEventKind::ControllerChanged
            ) && trigger.additional_events.is_empty()
                && trigger.from_zone == Some(crate::AbilityZone::Battlefield)
                && trigger.to_zone.is_none())
            || (trigger.event == crate::TriggerEventKind::SpellCast
                && trigger.additional_events.is_empty()
                && trigger.from_zone.is_some()
                && trigger.to_zone.is_none())
    };
    let has_step = trigger.step.is_some();
    // One chapter ability names every number on its line (CR 714.2). The saga
    // check bounds those numbers, so the bound here is for other events.
    let additional_events_are_canonical = (trigger.additional_events.len() <= 3
        || matches!(trigger.event, crate::TriggerEventKind::SagaChapter(_)))
        && !trigger.additional_events.contains(&trigger.event)
        && trigger
            .additional_events
            .windows(2)
            .all(|events| events[0] < events[1]);
    additional_events_are_canonical
        && crate::saga_trigger::valid(trigger)
        && valid_zone_pattern
        && (trigger.observes(crate::TriggerEventKind::StepOrPhase) == has_step)
        && (trigger.zone_change_reason == crate::ZoneChangeReasonFilter::Any
            || trigger.observes(crate::TriggerEventKind::ZoneChange))
        && (trigger.source_tap_condition == crate::SourceTapCondition::Any || has_step)
        && (trigger.activation_cost_filter == crate::TriggerActivationCostFilter::Any
            || trigger.observes(crate::TriggerEventKind::AbilityActivated))
        && (trigger.activation_kind_filter == crate::TriggerActivationKindFilter::Any
            || trigger.observes(crate::TriggerEventKind::AbilityActivated))
        && (trigger.activation_kind_filter != crate::TriggerActivationKindFilter::ManaOfChosenColor
            || (trigger.event == crate::TriggerEventKind::AbilityActivated
                && trigger.additional_events.is_empty()
                && trigger.subject == crate::TriggerSubject::Any
                && trigger.from_zone == Some(AbilityZone::Battlefield)
                && trigger.object_filter.is_some()
                && trigger.captures.is_empty()
                && trigger.condition_program.is_none()
                && trigger.observation_condition.is_none()
                && trigger.intervening_condition.is_none()
                && !trigger.exclude_source
                && ability.traits.contains(&AbilityTrait::ManaAbility)
                && !ability.traits.contains(&AbilityTrait::OptionalResolution)
                && matches!(
                    (trigger.activation_cost_filter, trigger.controller_scope),
                    (
                        crate::TriggerActivationCostFilter::Any,
                        crate::TriggerControllerScope::SourceController
                    ) | (
                        crate::TriggerActivationCostFilter::TapsSource,
                        crate::TriggerControllerScope::Any
                    )
                )))
        && valid_trigger_subject(ability, trigger)
        && valid_combat_role_trigger_shape(ability, trigger)
        && !(trigger.subject == crate::TriggerSubject::Source && trigger.exclude_source)
        && (trigger.controller_scope != crate::TriggerControllerScope::AttachedController
            || ((trigger.observes(crate::TriggerEventKind::StepOrPhase)
                || trigger.observes(crate::TriggerEventKind::DrawCard)
                || trigger.observes(crate::TriggerEventKind::ZoneChange)
                || trigger.observes(crate::TriggerEventKind::SpellCast)
                || trigger.observes(crate::TriggerEventKind::SpellCopied)
                || matches!(trigger.event, crate::TriggerEventKind::PlayerAction(_)))
                && ability.traits.contains(&AbilityTrait::UsesAttachedObject)))
}

fn valid_mana_kind_choices(choices: &[crate::ManaKind]) -> bool {
    choices
        .iter()
        .enumerate()
        .all(|(index, choice)| !choices[..index].contains(choice))
}

fn valid_ability_shape(ability: &AbilityDefinition) -> bool {
    if ability
        .link
        .is_some_and(|link| link.role == AbilityLinkRole::Pair)
        && ability.trigger.is_none()
    {
        return valid_linked_resolution_shape(ability);
    }
    if ability
        .target_count_cost_increase
        .as_ref()
        .is_some_and(|increase| ability.kind != AbilityKind::Spell || increase.free_targets == 0)
    {
        return false;
    }
    if ability.variable_maximum.is_some() && ability.kind != AbilityKind::Spell {
        return false;
    }
    if ability.active_zones.zones.is_empty()
        || (ability.active_zones.zones.contains(&AbilityZone::Any)
            && ability.active_zones.zones.len() != 1)
        || ability
            .targets
            .iter()
            .any(|target| target.maximum == 0 || target.minimum > target.maximum)
    {
        return false;
    }
    if ability.chooses_modes_on_resolution()
        && (!matches!(ability.kind, AbilityKind::Activated | AbilityKind::Spell)
            || (ability.kind == AbilityKind::Activated
                && ability
                    .activation
                    .as_ref()
                    .is_none_or(|activation| activation.is_mana_ability))
            || ability.mode_choice.as_ref().is_none_or(|choice| {
                choice.minimum != 1
                    || choice.maximum != 1
                    || choice.allow_repetition
                    || choice.commander_both
                    || !choice.spree_costs.is_empty()
                    || choice.awaken.is_some()
                    || choice.cleave.is_some()
                    || choice.overload.is_some()
                    || choice.escalate.is_some()
                    || choice.entwine.is_some()
                    || choice.modes.len() < 2
                    || choice
                        .modes
                        .iter()
                        .any(|mode| mode.targets != ability.targets)
            }))
    {
        return false;
    }
    if ability.mode_choice.as_ref().is_some_and(|choice| {
        choice.modes.is_empty()
            || (choice.minimum == 0
                && (!matches!(ability.kind, AbilityKind::Triggered | AbilityKind::Spell)
                    || ability.chooses_modes_on_resolution()
                    || (choice.allow_repetition && ability.kind != AbilityKind::Spell)
                    || choice.commander_both
                    || !choice.spree_costs.is_empty()
                    || choice.awaken.is_some()
                    || choice.cleave.is_some()
                    || choice.overload.is_some()
                    || choice.escalate.is_some()
                    || choice.entwine.is_some()))
            || choice.minimum >= (1 << 8)
            || choice.maximum >= (1 << 10)
            || casting_branch::invalid(ability, choice)
            || casting_branch::invalid_count(ability, choice)
            || casting_branch::invalid_draw(ability, choice)
            || (choice.unchosen.is_some()
                && (!matches!(
                    ability.kind,
                    AbilityKind::Triggered | AbilityKind::Activated
                ) || ability.chooses_modes_on_resolution()
                    || ability
                        .activation
                        .as_ref()
                        .is_some_and(|activation| activation.is_mana_ability)
                    || choice.allow_repetition
                    || choice.commander_both
                    || !choice.spree_costs.is_empty()
                    || choice.awaken.is_some()
                    || choice.cleave.is_some()
                    || choice.overload.is_some()
                    || choice.escalate.is_some()
                    || choice.entwine.is_some()))
            || (choice.allow_repetition
                && (choice.overload.is_some()
                    || choice.entwine.is_some()
                    || !choice.spree_costs.is_empty()))
            || (!choice.spree_costs.is_empty()
                && (ability.kind != AbilityKind::Spell
                    || choice.minimum != 1
                    // Tiered chooses one mode, spree up to all of them.
                    || (choice.maximum != 1
                        && usize::from(choice.maximum) != choice.modes.len())
                    || choice.spree_costs.len() != choice.modes.len()
                    || choice.cleave.is_some()
                    || choice.overload.is_some()
                    || choice.awaken.is_some()
                    || choice.entwine.is_some()))
            || choice.awaken.as_ref().is_some_and(|_| {
                ability.kind != AbilityKind::Spell
                    || choice.minimum != 1
                    || choice.maximum != 1
                    || choice.modes.len() != 2
                    || choice.entwine.is_some()
                    || choice.overload.is_some()
                    || choice.modes[1].targets.len() != choice.modes[0].targets.len() + 1
            })
            || choice.cleave.as_ref().is_some_and(|_| {
                ability.kind != AbilityKind::Spell
                    || choice.minimum != 1
                    || choice.maximum != 1
                    || choice.modes.len() != 2
                    || choice.overload.is_some()
                    || choice.awaken.is_some()
                    || choice.entwine.is_some()
            })
            || choice.overload.is_some_and(|_| {
                ability.kind != AbilityKind::Spell
                    || choice.minimum != 1
                    || choice.maximum != 1
                    || choice.modes.len() != 2
                    || choice.entwine.is_some()
                    || choice.awaken.is_some()
                    || !choice.modes[1].targets.is_empty()
            })
            || escalate::invalid(ability.kind, choice)
            || choice.entwine.as_ref().is_some_and(|cost| {
                ability.kind != AbilityKind::Spell
                    || choice.minimum >= choice.maximum
                    || usize::from(choice.maximum) != choice.modes.len()
                    || cost.additional_costs.len() > 1
            })
            || (choice.commander_both
                && (ability.kind != AbilityKind::Spell
                    || choice.minimum != 1
                    || choice.maximum != 2
                    || choice.modes.len() != 2
                    || choice.overload.is_some()
                    || choice.entwine.is_some()
                    || !choice.spree_costs.is_empty()))
            || (!choice.weights.is_empty()
                && (ability.kind != AbilityKind::Spell
                    || choice.minimum != 0
                    || choice.weights.len() != choice.modes.len()
                    || choice
                        .weights
                        .iter()
                        .any(|weight| *weight == 0 || *weight > choice.maximum)))
            || choice.maximum < choice.minimum
            || (!choice.allow_repetition && usize::from(choice.maximum) > choice.modes.len())
            || choice.modes.iter().enumerate().any(|(index, mode)| {
                mode.ordinal != u32::try_from(index + 1).expect("bounded mode count")
                    || mode
                        .targets
                        .iter()
                        .any(|target| target.maximum == 0 || target.minimum > target.maximum)
            })
    }) {
        return false;
    }
    if ability.resolution_mana_spend_restrictions.len() > crate::MAXIMUM_MANA_SPEND_RESTRICTIONS
        || !ability
            .resolution_mana_spend_restrictions
            .windows(2)
            .all(|pair| pair[0] < pair[1])
        || (!ability.resolution_mana_spend_restrictions.is_empty()
            && ability.kind == AbilityKind::Static)
    {
        return false;
    }
    if !valid_resolution_staging_shape(ability) {
        return false;
    }
    if !ability
        .trigger
        .as_ref()
        .is_none_or(|trigger| valid_trigger_shape(ability, trigger))
    {
        return false;
    }

    match ability.kind {
        AbilityKind::Spell => {
            ability.activation.is_none()
                && ability.trigger.is_none()
                && ability.static_contributions.is_empty()
                && ability.traits.contains(&AbilityTrait::SpellAbility)
                && ability.programs.resolution.is_some()
        }
        AbilityKind::Activated => valid_activated_ability_shape(ability),
        AbilityKind::Triggered => {
            let mana_shape = !ability.traits.contains(&AbilityTrait::ManaAbility)
                || ability.trigger.as_ref().is_some_and(|trigger| {
                    trigger.observes(crate::TriggerEventKind::AbilityActivated)
                        && ability.resolution_payment.is_none()
                        && ability.resolution_sacrifice.is_none()
                });
            ability.activation.is_none()
                && crate::replicate_cost::valid_payment_parts(ability)
                && ability.trigger.is_some()
                && ability.static_contributions.is_empty()
                && ability.traits.contains(&AbilityTrait::TriggeredAbility)
                && mana_shape
                && ability.programs.resolution.is_some()
        }
        AbilityKind::Static => valid_static_ability_shape(ability),
    }
}

/// A static ability adds costs only to the casts that its permission to cast
/// spells allows (rule 601.2f), or states them as parts of the alternative
/// cost that it offers (rule 118.9). Its one program states nothing else.
fn valid_added_cast_costs(ability: &AbilityDefinition, catalog: &DefinitionCatalog) -> bool {
    if ability.kind != AbilityKind::Static || ability.additional_costs.is_empty() {
        return true;
    }
    let [program] = ability.programs.continuous.as_slice() else {
        return false;
    };
    ability.static_contributions.is_empty()
        && (ability.additional_costs.len() == 1
            || crate::cost_list_payable(&ability.additional_costs))
        && catalog.program(*program).is_some_and(|program| {
            crate::decode_spell_cost_offer(program).is_some()
                || crate::decode_static_play_permissions(program).is_some_and(|rows| {
                    rows.iter()
                        .all(|row| row.permission.actions != PlayActions::Lands)
                })
        })
}

fn valid_static_ability_shape(ability: &AbilityDefinition) -> bool {
    // A body of a replaced event belongs to the rule program that names it.
    if ability.programs.event_body.is_some() && ability.programs.continuous.is_empty() {
        return false;
    }
    let entry_replacement = ability.programs.replacement.is_some()
        && ability.programs.continuous.is_empty()
        && ability.static_contributions.is_empty();
    let continuous = ability.programs.replacement.is_none()
        && (!ability.static_contributions.is_empty() || !ability.programs.continuous.is_empty());
    ability.activation.is_none()
        && ability.trigger.is_none()
        && ability.traits.contains(&AbilityTrait::StaticAbility)
        && (entry_replacement || continuous)
        && ability.static_contributions.iter().all(|contribution| {
            contribution.selector.valid_type_match()
                && (contribution.selector.object_relation
                    != crate::StaticObjectRelation::CardsInSourceControllerGraveyard
                    || (contribution.selector.controller == crate::StaticControllerScope::Any
                        && !contribution.selector.permanent_types.is_empty()))
                && (!contribution.selector.permanent_types.is_empty()
                    || matches!(
                        contribution.selector.object_relation,
                        crate::StaticObjectRelation::Source
                            | crate::StaticObjectRelation::Any
                            | crate::StaticObjectRelation::AttachedToSource
                            | crate::StaticObjectRelation::OtherThanSource
                            | crate::StaticObjectRelation::Token
                            | crate::StaticObjectRelation::OtherTokenThanSource
                            | crate::StaticObjectRelation::Nontoken
                            | crate::StaticObjectRelation::OtherNontokenThanSource
                            | crate::StaticObjectRelation::InZones(_)
                    )
                    || contribution.selector.spell_grant_filter().is_some()
                    || !contribution.selector.subtypes.is_empty())
                && contribution
                    .selector
                    .permanent_types
                    .windows(2)
                    .all(|pair| pair[0] < pair[1])
                && contribution
                    .selector
                    .excluded_permanent_types
                    .windows(2)
                    .all(|pair| pair[0] < pair[1])
                && contribution
                    .selector
                    .excluded_permanent_types
                    .iter()
                    .all(|excluded| !contribution.selector.permanent_types.contains(excluded))
                && valid_zone_selector(&contribution.selector)
                && contribution.selector.color != Some(ManaColor::Colorless)
                && (!contribution.selector.color_negated || contribution.selector.color.is_some())
                && contribution
                    .selector
                    .predicate
                    .as_deref()
                    .is_none_or(valid_selector_predicate)
        })
}

/// An object outside the battlefield is not tapped, attacking or blocking,
/// so a zone domain that reaches one states none of those.
fn valid_zone_selector(selector: &crate::StaticSelectorDefinition) -> bool {
    selector.object_relation.zone_domain().is_none_or(|domain| {
        !domain.zones.leaves_the_battlefield()
            || (selector.tapped.is_none()
                && !selector.attacking
                && !selector.blocking
                && selector.object_filter.is_none())
    })
}

/// The shared predicate of a selector is bounded, and each atom reads an
/// input of its own type.
fn valid_selector_predicate(definition: &crate::SelectionPredicateDefinition) -> bool {
    use vizier_rules::ValueType;
    let predicate = &definition.predicate;
    let mut typed = true;
    predicate.visit(&mut |atom| {
        if let vizier_rules::ObjectPredicate::Supertype(tag) = atom {
            typed &= crate::Supertype::from_runtime_tag(*tag).is_some();
        }
        typed &= atom.inputs().all(|(index, value_type)| {
            definition
                .inputs
                .get(usize::from(index))
                .is_some_and(|input| {
                    // Only a target reads a computed value, and a cost the X
                    // that its payer announced.
                    Some(value_type)
                        == match input {
                            crate::TargetPredicateInput::Source
                            | crate::TargetPredicateInput::SourceSuccessor
                            | crate::TargetPredicateInput::EventSuccessor => {
                                Some(ValueType::Object)
                            }
                            crate::TargetPredicateInput::Controller
                            | crate::TargetPredicateInput::EventPlayer
                            | crate::TargetPredicateInput::DefendingPlayer
                            | crate::TargetPredicateInput::ActivePlayer => Some(ValueType::Player),
                            crate::TargetPredicateInput::Subtype(_) => Some(ValueType::Subtype),
                            crate::TargetPredicateInput::ControllerGraveyardSize => None,
                            crate::TargetPredicateInput::SourceTimesKicked
                            | crate::TargetPredicateInput::ScaledX { .. }
                            | crate::TargetPredicateInput::EventAmount
                            | crate::TargetPredicateInput::EventObject(_)
                            | crate::TargetPredicateInput::ChosenX
                            | crate::TargetPredicateInput::Counted { .. } => Some(ValueType::Int),
                        }
                })
        });
    });
    typed
        && predicate.nodes() <= vizier_rules::MAXIMUM_PREDICATE_NODES
        && predicate.depth() <= vizier_rules::MAXIMUM_PREDICATE_DEPTH
}

/// Every permanent has a type line and a color set, whatever its card types
/// are.
fn changes_shared_characteristic(operation: &crate::StaticOperation) -> bool {
    matches!(
        operation,
        crate::StaticOperation::ChangeSelectedCardTypes { .. }
            | crate::StaticOperation::GrantSelectedSupertype(_)
            | crate::StaticOperation::RemoveSelectedSupertype(_)
            | crate::StaticOperation::SetColorSet(_)
            | crate::StaticOperation::AddColorSet(_)
            | crate::StaticOperation::SetToSourceChosenColor
            | crate::StaticOperation::AddSourceChosenColor
    )
}

/// A single keyword grant can be encoded directly or as a zero modifier.
/// Only this shape can wait for the toxic family in layer 6.
fn pure_keyword_grant(operations: &[crate::StaticOperation]) -> bool {
    use crate::StaticOperation;
    matches!(
        operations,
        [StaticOperation::GrantSelectedKeyword(_)
            | StaticOperation::ModifyPowerToughness {
                power: 0,
                toughness: 0,
                keyword: Some(_),
            }]
    )
}

fn grants_in_ability_layer(operations: &[crate::StaticOperation]) -> bool {
    use crate::StaticOperation;
    !operations.is_empty()
        && operations.iter().all(|operation| {
            matches!(
                operation,
                StaticOperation::GrantSelectedKeyword(_)
                    | StaticOperation::ModifyPowerToughness {
                        keyword: Some(_),
                        ..
                    }
                    | StaticOperation::GrantAbility {
                        independent: false,
                        only_if_no_rampage: false,
                        ..
                    }
            )
        })
}

fn valid_untyped_selected_effects(
    ability: &AbilityDefinition,
    catalog: &DefinitionCatalog,
) -> bool {
    use crate::{StaticObjectFilter, StaticOperation};
    ability.static_contributions.iter().all(|contribution| {
        let selector = &contribution.selector;
        // A static effect can goad. Only a blocking restriction can read
        // the result without introducing a dependency on its own selector.
        if selector.object_filter
            == Some(StaticObjectFilter::State(
                vizier_rules::ObjectStateFact::Goaded,
            ))
        {
            return matches!(
                catalog.static_operations(contribution.program),
                Ok([StaticOperation::CantBlock])
            );
        }
        // Power and toughness are of the last layer, so only a rule that the
        // engine reads from the whole object selects by them (rule 613.11).
        if matches!(
            selector.object_filter,
            Some(StaticObjectFilter::State(
                vizier_rules::ObjectStateFact::PowerBelowToughness
                    | vizier_rules::ObjectStateFact::PowerEqualsToughness
                    | vizier_rules::ObjectStateFact::PowerAboveBase
                    | vizier_rules::ObjectStateFact::PowerDiffersFromBase
            ))
        ) {
            return catalog
                .static_operations(contribution.program)
                .is_ok_and(|operations| {
                    !operations.is_empty() && operations.iter().all(crate::asks_guard_where_read)
                });
        }
        // A counted bound runs after every layer, so only a rule that the
        // engine reads from the whole object holds one (rule 613.11).
        if selector.predicate.as_deref().is_some_and(|predicate| {
            predicate
                .inputs
                .iter()
                .any(|input| matches!(input, crate::TargetPredicateInput::Counted { .. }))
        }) && !catalog
            .static_operations(contribution.program)
            .is_ok_and(|operations| {
                !operations.is_empty() && operations.iter().all(crate::asks_guard_where_read)
            })
        {
            return false;
        }
        // Abilities settle in layer 6, so only a rule or a layer-7 modifier
        // selects by their absence (rules 613.1f and 613.1g).
        if selector.object_filter
            == Some(StaticObjectFilter::State(
                vizier_rules::ObjectStateFact::NoAbilities,
            ))
        {
            return catalog
                .static_operations(contribution.program)
                .is_ok_and(|operations| {
                    !operations.is_empty()
                        && operations.iter().all(|operation| {
                            crate::asks_guard_where_read(operation)
                                || matches!(
                                    operation,
                                    StaticOperation::ModifyPowerToughness { keyword: None, .. }
                                        | StaticOperation::SetConstantBasePowerToughness { .. }
                                        | StaticOperation::SetConstantBasePower { .. }
                                        | StaticOperation::SetConstantBaseToughness { .. }
                                )
                        })
                });
        }
        // Hexproof from a described quality is a targeting rule of its
        // holder, while the holder has the keyword (rule 702.11e). The holder
        // can have any card type.
        if selector.object_relation == crate::StaticObjectRelation::Source
            && selector.permanent_types.is_empty()
            && selector.object_filter
                == Some(StaticObjectFilter::HasKeyword(
                    crate::GrantedKeyword::HexproofFromDescribed,
                ))
        {
            return catalog
                .static_operations(contribution.program)
                .is_ok_and(|operations| {
                    matches!(operations, [StaticOperation::CantBeTargetedBy { .. }])
                });
        }
        if selector.object_filter == Some(StaticObjectFilter::HasToxic) {
            return catalog
                .static_operations(contribution.program)
                .is_ok_and(pure_keyword_grant);
        }
        // A grant of layer 6 that selects by a keyword waits for what the
        // layer leaves each object (rule 613.8a), so any set can take it.
        if matches!(
            selector.object_filter,
            Some(StaticObjectFilter::HasKeyword(_))
        ) && catalog
            .static_operations(contribution.program)
            .is_ok_and(grants_in_ability_layer)
        {
            return true;
        }
        if let Some(filter @ (StaticObjectFilter::Modified | StaticObjectFilter::HasKeyword(_))) =
            selector.object_filter
        {
            if catalog
                .registries
                .card_types
                .id_for("Creature")
                .is_none_or(|id| selector.permanent_types.as_slice() != [id])
            {
                return false;
            }
            return catalog
                .static_operations(contribution.program)
                .is_ok_and(|operations| match filter {
                    // The grants of layer 6 returned above.
                    StaticObjectFilter::HasKeyword(_) => matches!(
                        operations,
                        [StaticOperation::ModifyPowerToughness { keyword: None, .. }]
                    ),
                    StaticObjectFilter::Modified => pure_keyword_grant(operations),
                    StaticObjectFilter::HasToxic
                    | StaticObjectFilter::AttackingLastChosenPlayer
                    | StaticObjectFilter::Counter(_)
                    | StaticObjectFilter::AnyCounter
                    | StaticObjectFilter::State(_) => false,
                });
        }
        if !selector.permanent_types.is_empty()
            || !selector.subtypes.is_empty()
            || selector.predicate.is_some()
        {
            return true;
        }
        // No layer changes a settled designation, so it can guard each effect
        // that a permanent has on itself.
        if selector.object_relation == crate::StaticObjectRelation::Source
            && let Some(StaticObjectFilter::State(fact)) = selector.object_filter
            && fact.settled()
        {
            return true;
        }
        if matches!(selector.object_filter, Some(StaticObjectFilter::State(_))) {
            return valid_state_selection(selector, contribution.program, catalog);
        }
        // "If you tap a permanent for mana" names every permanent.
        if matches!(
            catalog.static_operations(contribution.program),
            Ok([StaticOperation::ManaMultiplier(_)])
        ) {
            return true;
        }
        // "All nonland permanents are legendary" and "each nonland permanent
        // you control is all colors" need no card type.
        if catalog
            .static_operations(contribution.program)
            .is_ok_and(|operations| {
                !operations.is_empty() && operations.iter().all(changes_shared_characteristic)
            })
        {
            return true;
        }
        let single_keyword = || {
            catalog
                .static_operations(contribution.program)
                .is_ok_and(|operations| {
                    matches!(
                        operations,
                        [crate::StaticOperation::GrantSelectedKeyword(_)]
                    )
                })
        };
        // The catalog states a keyword that a condition guards as a change of
        // power and toughness by zero.
        let conditional_keyword = || {
            contribution.condition.is_some()
                && catalog
                    .static_operations(contribution.program)
                    .is_ok_and(|operations| {
                        matches!(
                            operations,
                            [StaticOperation::ModifyPowerToughness {
                                power: 0,
                                toughness: 0,
                                keyword: Some(_),
                                ..
                            }]
                        )
                    })
        };
        // A prohibition is a rule of each permanent that the selection names,
        // whatever its card types are (rules 502.3 and 704.5j).
        if catalog
            .program(contribution.program)
            .is_some_and(|program| {
                matches!(
                    decode_static_restriction(program),
                    Ok(crate::StaticRestriction::Prohibition { .. })
                )
            })
        {
            return true;
        }
        if selector.object_relation == crate::StaticObjectRelation::OtherThanSource {
            return selector.controller == crate::StaticControllerScope::SourceController
                && single_keyword();
        }
        if selector.object_relation != crate::StaticObjectRelation::Any {
            return true;
        }
        if !selector.excluded_permanent_types.is_empty()
            || selector.supertype.is_some()
            || selector.color.is_some()
            || selector.color_negated
            || selector.tapped.is_some()
            || selector.source_tapped.is_some()
            || selector.attacking
            || selector.blocking
        {
            return false;
        }
        // Each permanent can have protection from a quality (rule 702.16a).
        let protection = || {
            catalog
                .static_operations(contribution.program)
                .is_ok_and(|operations| {
                    matches!(
                        operations,
                        [crate::StaticOperation::ProtectionFromObjects { .. }]
                    )
                })
        };
        // "Permanents you control have hexproof" selects by controller only.
        if selector.controller != crate::StaticControllerScope::Any {
            return selector.controller == crate::StaticControllerScope::SourceController
                && selector.object_filter.is_none()
                && (single_keyword() || conditional_keyword() || protection());
        }
        if selector.object_filter.is_some() {
            return single_keyword();
        }
        catalog
            .program(contribution.program)
            .is_some_and(|program| {
                crate::decode_static_operations(program).is_ok_and(|operations| {
                    matches!(
                        operations.as_slice(),
                        [crate::StaticOperation::SetColorSet(0)
                            | crate::StaticOperation::AddColorSet(0)
                            | crate::StaticOperation::AddSourceChosenColor]
                    )
                })
            })
    })
}

const COMMANDERS: crate::StaticObjectFilter =
    crate::StaticObjectFilter::State(vizier_rules::ObjectStateFact::Commander);

/// A selection by a state alone names permanents of every card type. It
/// changes only what each permanent can have: keywords, supertypes, colors,
/// card types and limits on the creatures that can block it (rule 509.1b).
/// "Commanders you control have menace" is such a selection.
fn valid_state_selection(
    selector: &crate::StaticSelectorDefinition,
    program: crate::ProgramId,
    catalog: &DefinitionCatalog,
) -> bool {
    matches!(
        selector.controller,
        crate::StaticControllerScope::Any | crate::StaticControllerScope::SourceController
    ) && matches!(
        selector.object_relation,
        crate::StaticObjectRelation::Any | crate::StaticObjectRelation::OtherThanSource
    ) && selector.excluded_permanent_types.is_empty()
        && selector.supertype.is_none()
        && selector.color.is_none()
        && !selector.color_negated
        && selector.tapped.is_none()
        && selector.source_tapped.is_none()
        && !selector.attacking
        && !selector.blocking
        && catalog.static_operations(program).is_ok_and(|operations| {
            !operations.is_empty()
                && operations.iter().all(|operation| {
                    changes_shared_characteristic(operation)
                        // Being a commander is no characteristic (rule
                        // 903.3), so power and toughness can select by it.
                        || selector.object_filter == Some(COMMANDERS)
                            && matches!(
                                operation,
                                crate::StaticOperation::ModifyPowerToughness { .. }
                            )
                        || matches!(
                            operation,
                            crate::StaticOperation::GrantSelectedKeyword(_)
                                // Protection is an ability, so a state
                                // selects its holders as it does keywords'.
                                | crate::StaticOperation::ProtectionFromColor { .. }
                                | crate::StaticOperation::ProtectionFromChosenColor { .. }
                                | crate::StaticOperation::ProtectionFromMulticolored { .. }
                                | crate::StaticOperation::ProtectionFromObjects { .. }
                                | crate::StaticOperation::ProtectionFromSharedColors { .. }
                                | crate::StaticOperation::ProtectionKeepsAttachments(..)
                                | crate::StaticOperation::CantBeBlockedByGreaterPower
                                | crate::StaticOperation::CantBeBlockedByMoreThanOne
                                | crate::StaticOperation::CantBeBlockedByBlockerPowerAtLeast { .. }
                        )
                })
        })
}

fn valid_resolution_staging_shape(ability: &AbilityDefinition) -> bool {
    let has_staging = ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
        || ability.resolution_object_choice.is_some()
        || ability.resolution_number_choice.is_some()
        || ability.resolution_subgame.is_some();
    let ability_can_suspend = (ability.kind != AbilityKind::Static
        && !ability.traits.contains(&AbilityTrait::ManaAbility))
        || ability.activation_time_source_counter_payment().is_some();
    let sacrifice_follows_declined_payment = ability.resolution_object_choice.is_some()
        || ability.resolution_sacrifice.is_none()
        || ability
            .resolution_payment
            .as_ref()
            .is_none_or(|payment| payment.effect_on == crate::ResolutionPaymentOutcome::Declined);
    let sacrifice_shape_is_valid = ability
        .resolution_sacrifice
        .as_ref()
        .is_none_or(|sacrifice| {
            (sacrifice.minimum <= 1
                || (sacrifice.controller == crate::TriggerPlayer::DefendingPlayer
                    && sacrifice.effect_on == crate::ResolutionSacrificeOutcome::Always))
                && (sacrifice.minimum == 0
                    || !matches!(
                        sacrifice.effect_on,
                        crate::ResolutionSacrificeOutcome::Declined
                            | crate::ResolutionSacrificeOutcome::DeclinedOrUnavailable
                    ))
        });
    (!has_staging || ability_can_suspend)
        && sacrifice_follows_declined_payment
        && sacrifice_shape_is_valid
}

fn valid_linked_resolution_shape(ability: &AbilityDefinition) -> bool {
    matches!(
        ability.kind,
        AbilityKind::Spell | AbilityKind::Activated | AbilityKind::Triggered
    ) && ability.activation.is_none()
        && ability.additional_costs.is_empty()
        && ability.target_count_cost_increase.is_none()
        && ability.variable_mana_requirement.is_none()
        && ability.variable_maximum.is_none()
        && ability.trigger.is_none()
        && ability.resolution_payment.is_none()
        && ability.resolution_sacrifice.is_none()
        && ability.resolution_object_choice.is_none()
        && ability.resolution_number_choice.is_none()
        && ability.resolution_subgame.is_none()
        && ability.resolution_objects.is_empty()
        && ability.static_contributions.is_empty()
        && ability.targets.is_empty()
        && ability.mode_choice.is_none()
        && ability.programs.condition.is_none()
        && ability.programs.cost.is_none()
        && ability.programs.resolution.is_some()
        && ability.programs.replacement.is_none()
        && ability.programs.continuous.is_empty()
}

fn valid_activation_program(ability: &AbilityDefinition, catalog: &DefinitionCatalog) -> bool {
    let activation_valid = activated::valid_activation_metadata(ability, catalog);
    let resolution_payment_valid = valid_resolution_payment_cost(ability, catalog);
    let resolution_objects_valid = ability.resolution_objects.len()
        <= usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
        && ability
            .resolution_objects
            .iter()
            .enumerate()
            .all(|(index, object)| {
                !ability.resolution_objects[..index].contains(object)
                    && match object {
                        crate::ResolutionObjectDefinition::Source => true,
                        crate::ResolutionObjectDefinition::TargetGroup(group) => {
                            *group > 0 && usize::from(*group) <= ability.targets.len()
                        }
                    }
            })
        && (ability.resolution_objects.is_empty() || ability.kind == AbilityKind::Activated);
    let inspected_hand = crate::inspected_library_hand::valid_staging(ability, catalog);
    let resolution_object_choice_valid = inspected_hand.unwrap_or_else(|| {
        ability
            .resolution_object_choice
            .as_ref()
            .is_none_or(|choice| {
                choice.minimum <= choice.maximum
                    && choice.maximum > 0
                    && choice.maximum <= vizier_rules::MAXIMUM_BOUNDED_ITEMS
                    && matches!(
                        choice.predicate,
                        crate::TargetPredicate::SourceControllerLibraryCardWithSourceManaValue
                            | crate::TargetPredicate::SourceControllerLibraryCreatureCardWithSourceManaValue
                            | crate::TargetPredicate::SourceControllerZoneCardsWithAnySubtype { .. }
                            | crate::TargetPredicate::SourceControllerZoneCardsWithSubtypesAndManaValue { .. }
                            | crate::TargetPredicate::ZoneCards { .. }
                            | crate::TargetPredicate::SourceControllerZoneCards { .. }
                            | crate::TargetPredicate::SourceControllerZoneCardsWithColors { .. }
                            | crate::TargetPredicate::DefendingPlayerPermanentTypes(_)
                            | crate::TargetPredicate::PermanentCharacteristics { .. }
                            | crate::TargetPredicate::PermanentTypes(_)
                            | crate::TargetPredicate::PermanentSubtypes(_)
                            | crate::TargetPredicate::PermanentTypesOrSubtypes { .. }
                            | crate::TargetPredicate::SourceControllerPermanentTypes(_)
                    )
            })
    });
    let dynamic_resolution_staging_valid =
        inspected_hand.is_some() || crate::chroma_reveal::valid_staging(ability, catalog);
    let resolution_payment_programs_valid =
        ability.resolution_payment.as_ref().is_none_or(|payment| {
            valid_resolution_payment_staging(payment)
                && (payment.payer != crate::TriggerPlayer::FirstWillingOpponent
                    || (ability.kind == AbilityKind::Activated
                        && matches!(payment.cost, crate::ResolutionPaymentCost::Fixed(_))
                        && payment.preparation_program.is_none()
                        && ability.resolution_sacrifice.is_none()))
                && [payment.preparation_program, payment.alternate_program]
                    .into_iter()
                    .flatten()
                    .all(|program| catalog.program(program).is_some())
        });
    let trigger_captures_valid = trigger_captures::valid(ability, catalog)
        && crate::mana_kind_trigger::valid(ability, catalog)
        && ability.trigger.as_ref().is_none_or(|trigger| {
            trigger.activation_kind_filter != crate::TriggerActivationKindFilter::ManaOfChosenColor
                || ability
                    .programs
                    .resolution
                    .and_then(|id| catalog.program(id))
                    .and_then(crate::chosen_mana_recipient)
                    .is_some()
        });
    let continuous_programs_valid = ability.programs.continuous.iter().all(|program| {
        catalog.program(*program).is_some_and(|program| {
            captures_are_available(&program.captures, &ability.captures)
                && (crate::decode_static_operations(program).is_ok()
                    || (ability.kind == AbilityKind::Static
                        && (decode_static_restriction(program).is_ok_and(|rule| {
                            if let crate::StaticRestriction::CastingAbility(
                                grant @ (crate::GrantedCasting::FixedEscape { .. }
                                | crate::GrantedCasting::FixedFlashback { .. }),
                            ) = rule
                            {
                                return grant.fixed_cost_id(catalog).is_some();
                            }
                            // Devotion is settled before type and ability changes
                            // (rule 700.5a). A guard could itself read devotion.
                            !matches!(
                                rule,
                                crate::StaticRestriction::ControllerDevotionBonus { .. }
                            ) || ability.programs.condition.is_none()
                        }) || decode_static_mana_permission(program).is_ok()
                            || decode_static_land_play_permission(program).is_ok()
                            || crate::decode_collect_evidence_alternative_cost(program).is_some()
                            || crate::decode_spell_cost_offer(program).is_some_and(|offer| {
                                offer
                                    .words
                                    .iter()
                                    .all(|name| catalog.registries.subtypes.id_for(name).is_some())
                            })
                            || crate::decode_keyword_cost_offer(program).is_some()
                            || crate::decode_teamwork(program).is_some()
                            || crate::decode_static_library_top_permission(program).is_ok()
                            || crate::decode_static_look_rule(program).is_some()
                            || vizier_rules::graveyard_cast_permission::decode(program).is_some()
                            || crate::decode_static_play_permissions(program).is_some()
                            || crate::is_opening_battlefield_program(program)
                            || crate::opening_reveal(program).is_some()
                            || crate::decode_companion(program).is_some()
                            || decode_static_cost_modifier(program).is_ok_and(|modifier| {
                                if let crate::StaticCostModifier::ActivationAdjustment {
                                    count: Some(register),
                                    ..
                                } = modifier
                                {
                                    // Counted activations have no source predicate or words.
                                    return ability
                                        .programs
                                        .condition
                                        .and_then(|id| catalog.program(id))
                                        .is_some_and(|program| {
                                            crate::static_cost_filtered::activation_count(
                                                program, register,
                                            )
                                        });
                                }
                                if let crate::StaticCostModifier::SpellSubtypeReduction {
                                    first,
                                    second,
                                    ..
                                } = modifier
                                {
                                    std::iter::once(first).chain(second).all(|name| {
                                        catalog.registries.subtypes.id_for(name).is_some()
                                    })
                                } else if let crate::StaticCostModifier::FilteredSpellAdjustment {
                                    words,
                                    ..
                                }
                                | crate::StaticCostModifier::ActivationAdjustment {
                                    words,
                                    ..
                                } = modifier
                                {
                                    words.iter().all(|name| {
                                        catalog.registries.subtypes.id_for(name).is_some()
                                    })
                                } else {
                                    true
                                }
                            })
                            || crate::decode_affinity(program).is_some()
                            || crate::decode_static_global_keyword_removal(program).is_some())))
        })
    });
    let mode_continuous_valid = ability.mode_choice.as_ref().is_none_or(|choice| {
        choice.modes.iter().all(|mode| {
            mode.continuous_programs.iter().all(|id| {
                catalog.program(*id).is_some_and(|program| {
                    program.kind == vizier_rules::ProgramKind::ContinuousContribution
                        && crate::decode_static_operations(program).is_ok()
                })
            })
        })
    });
    let static_replacement_valid = static_replacement_is_valid(ability, catalog);
    activation_valid
        && crate::inspected_library_hand::valid_modes(ability, catalog)
        && resolution_payment_valid
        && resolution_object_choice_valid
        && resolution_objects_valid
        && dynamic_resolution_staging_valid
        && resolution_payment_programs_valid
        && trigger_captures_valid
        && continuous_programs_valid
        && mode_continuous_valid
        && continuous_group_is_valid(catalog, ability)
        && static_replacement_valid
        && ability.programs.event_body.is_none_or(|program| {
            catalog.program(program).is_some_and(|program| {
                // The body of a replaced event, or the read-only number of a
                // count rule.
                program.kind == vizier_rules::ProgramKind::TriggerResolution
                    || (program.kind == vizier_rules::ProgramKind::TriggerCondition
                        && crate::guards_declared_rule(program))
            })
        })
        && ability
            .static_contributions
            .iter()
            .all(|contribution| static_contribution::valid(contribution, catalog))
}

/// Whether the replacement program of a static ability is one that the engine runs.
fn static_replacement_is_valid(ability: &AbilityDefinition, catalog: &DefinitionCatalog) -> bool {
    ability.kind != AbilityKind::Static
        || ability.programs.replacement.is_none_or(|program| {
            catalog.program(program).is_some_and(|program| {
                // A counter choice requires the exact escaped-source condition.
                // Other conditional entry programs retain their own contracts.
                if ability.programs.condition.is_some() {
                    return (crate::entry_counter_choice::decode(program).is_ok_and(|choice| choice.is_some()) && ability.programs.condition.and_then(|id| catalog.program(id))
                        .is_some_and(crate::escaped_entry_condition::escaped_entry_condition))
                        || crate::is_entry_operation_program(program) || matches!(
                        decode_static_operation(program),
                        Ok(crate::StaticOperation::EntersTapped
                            | crate::StaticOperation::EntersAsCopy { .. }
                            | crate::StaticOperation::EntersWithCounters { .. }
                            // The keyword of one paid kicker cost.
                            | crate::StaticOperation::EntersWithCountersIfKicked { .. }
                            | crate::StaticOperation::EntersWithCountersByCount { .. }
                            | crate::StaticOperation::EntersWithVariableCounters { .. }
                            | crate::StaticOperation::EntersWithManaColorsCounters { .. })
                    );
                }
                crate::is_entry_event_program(program)
                    || crate::is_entry_operation_program(program)
                    || matches!(
                        decode_static_operation(program),
                        Ok(crate::StaticOperation::Bloodthirst { .. }
                            | crate::StaticOperation::Riot | crate::StaticOperation::Tribute { .. }
                            | crate::StaticOperation::Amplify { .. }
                            | crate::StaticOperation::Devour { .. }
                            | crate::StaticOperation::DevourPerDevoured
                            | crate::StaticOperation::EntersExilingCards { .. }
                            | crate::StaticOperation::EntersReading { .. }
                            | crate::StaticOperation::TurnedFaceUpCounters { .. }
                            | crate::StaticOperation::TurnedFaceUpAttach
                            | crate::StaticOperation::TurnedFaceUpCountersByCount { .. }
                            | crate::StaticOperation::InitializeDayAsEnters
                            | crate::StaticOperation::EntersPrepared
                            | crate::StaticOperation::EntersTapped
                            | crate::StaticOperation::EntersTappedUnlessAnyPlayerLifeAtMost { .. }
                            | crate::StaticOperation::EntersTappedUnlessOpponentsAtLeast { .. }
                            | crate::StaticOperation::EntersTappedUnlessControlledPermanentThreshold(_)
                            | crate::StaticOperation::EntersAsCopy { .. }
                            | crate::StaticOperation::EntersChooseValues { .. }
                            | crate::StaticOperation::EntersByProgram(_)
                            | crate::StaticOperation::EntersChooseCharacteristics
                            | crate::StaticOperation::EntersChooseStoredInteger { .. }
                            | crate::StaticOperation::EntersChooseCounters(_)
                            | crate::StaticOperation::EntersPayLifeAndStore { .. }
                            | crate::StaticOperation::EntersWithCountersIfControllerCreaturePowerAtLeast { .. }
                            | crate::StaticOperation::EntersWithCountersIfControllerPermanentLeftThisTurn { .. }
                            | crate::StaticOperation::EntersWithCountersIfCreatureDiedThisTurn { .. }
                            | crate::StaticOperation::EntersWithManaSpentCounters { .. }
                            | crate::StaticOperation::EntersWithCountersIfKicked { .. }
                            | crate::StaticOperation::Sunburst
                            | crate::StaticOperation::Compleated
                            | crate::StaticOperation::EntersWithManaColorsCounters { .. }
                            | crate::StaticOperation::EntersWithCounters { .. }
                            | crate::StaticOperation::EntersWithCountersByCount { .. }
                            | crate::StaticOperation::EntersWithVariableCounters { .. }
                            | crate::StaticOperation::EntersExilesCreatureCardsWithVariableCounters { .. })
                    )
            })
        })
}

fn valid_resolution_payment_cost(ability: &AbilityDefinition, catalog: &DefinitionCatalog) -> bool {
    ability
        .resolution_payment
        .as_ref()
        .is_none_or(|payment| match &payment.cost {
            crate::ResolutionPaymentCost::FixedReflexive {
                cost,
                reflexive_ordinal,
            } => {
                catalog.cost(*cost).is_some()
                    && ability.kind == crate::AbilityKind::Triggered
                    && ability.targets.is_empty()
                    && payment.payer == crate::TriggerPlayer::AbilityController
                    && payment.effect_on == crate::ResolutionPaymentOutcome::Paid
                    && catalog.abilities.iter().any(|companion| {
                        companion.owner == ability.owner
                            && companion.ordinal == *reflexive_ordinal
                            && companion.kind == crate::AbilityKind::Triggered
                            && companion.id != ability.id
                            && !catalog
                                .intrinsic_abilities(ability.owner)
                                .is_some_and(|ids| ids.contains(&companion.id))
                    })
            }
            crate::ResolutionPaymentCost::Fixed(cost) => catalog.cost(*cost).is_some(),
            crate::ResolutionPaymentCost::AnyAmount => true,
            crate::ResolutionPaymentCost::SourcePowerLife => {
                ability.kind == crate::AbilityKind::Triggered
            }
            crate::ResolutionPaymentCost::AnyLife { .. } => {
                matches!(
                    ability.kind,
                    crate::AbilityKind::Triggered | crate::AbilityKind::Activated
                ) && payment.payer == crate::TriggerPlayer::AbilityController
                    && payment.effect_on == crate::ResolutionPaymentOutcome::Paid
                    && payment.preparation_program.is_none()
                    && payment.alternate_program.is_none()
                    && ability.resolution_number_choice.is_none()
                    && ability.resolution_sacrifice.is_none()
                    && ability.resolution_object_choice.is_none()
                    && ability.resolution_objects.is_empty()
                    && ability.mode_choice.is_none()
            }
            crate::ResolutionPaymentCost::DynamicGeneric(expression) => {
                matches!(expression, crate::ResolutionNumberExpression::SourcePower)
                    || valid_resolution_number_expression(expression, 0)
            }
            crate::ResolutionPaymentCost::PerSelectedPermanent { cost, selection } => {
                catalog.cost(*cost).is_some()
                    && !selection.card_types.is_empty()
                    && selection.object.is_none()
                    && resolution_selection::valid(ability, selection, catalog)
            }
            crate::ResolutionPaymentCost::FixedPlayerCounters { counter, amount } => {
                *counter == crate::CounterKind::Energy
                    && *amount > 0
                    && ability.kind == crate::AbilityKind::Triggered
                    && payment.payer == crate::TriggerPlayer::AbilityController
                    && payment.preparation_program.is_none()
                    && payment.alternate_program.is_none()
            }
            crate::ResolutionPaymentCost::CostList { mana, parts } => {
                mana.is_none_or(|mana| catalog.cost(mana).is_some())
                    && !parts.is_empty()
                    && crate::cost_list_payable(parts)
                    && ability.kind == crate::AbilityKind::Triggered
                    && payment.preparation_program.is_none()
                    && payment.alternate_program.is_none()
            }
            crate::ResolutionPaymentCost::DiscardCards { count } => *count > 0,
            crate::ResolutionPaymentCost::MillCards { count } => {
                (1..=vizier_rules::MAXIMUM_BOUNDED_ITEMS).contains(count)
                    && ability.kind == crate::AbilityKind::Triggered
                    && payment.payer == crate::TriggerPlayer::AbilityController
                    && payment.preparation_program.is_none()
            }
            crate::ResolutionPaymentCost::PerSourceCounter { cost, .. } => {
                catalog.cost(*cost).is_some()
            }
            crate::ResolutionPaymentCost::PerSourceCounterLife { amount, .. }
            | crate::ResolutionPaymentCost::Life { amount }
            | crate::ResolutionPaymentCost::PerSourceCounterPlacement { amount, .. } => *amount > 0,
            crate::ResolutionPaymentCost::PerSourceCounterAndLife { cost, life, .. } => {
                *life > 0 && catalog.cost(*cost).is_some()
            }
            crate::ResolutionPaymentCost::PlayerCounters { .. } => {
                crate::player_counter_payment::valid_parent(ability, catalog)
            }
            crate::ResolutionPaymentCost::SourceCounters { .. } => {
                resolution_number::valid_counter_payment(ability)
            }
            crate::ResolutionPaymentCost::MoveSelectedPermanents {
                destination,
                selection,
                minimum,
                maximum,
                exact_source_counter,
                mandatory,
                ..
            } => {
                (!*mandatory
                    || (payment.payer == crate::TriggerPlayer::AbilityController
                        && *destination == crate::AbilityZone::Graveyard
                        && *minimum > 0
                        && minimum == maximum
                        && exact_source_counter.is_none()))
                    && *minimum <= *maximum
                    && *maximum <= vizier_rules::MAXIMUM_BOUNDED_ITEMS
                    && matches!(
                        destination,
                        crate::AbilityZone::Exile
                            | crate::AbilityZone::Hand
                            | crate::AbilityZone::Graveyard
                    )
                    && resolution_selection::valid(ability, selection, catalog)
                    && resolution_number::valid_object_payment(ability, catalog)
                    && exact_source_counter.is_none_or(|_| {
                        *minimum == 0 && *maximum == vizier_rules::MAXIMUM_BOUNDED_ITEMS
                    })
            }
            crate::ResolutionPaymentCost::CollectEvidence {
                exile_event_card,
                minimum_mana_value,
                reflexive_ordinal,
            } => {
                *minimum_mana_value > 0
                    && (!*exile_event_card
                        || (reflexive_ordinal.is_none()
                            && payment.payer == crate::TriggerPlayer::AbilityController
                            && payment.effect_on == crate::ResolutionPaymentOutcome::Paid
                            && payment.preparation_program.is_none()
                            && payment.alternate_program.is_none()
                            && ability.kind == crate::AbilityKind::Triggered
                            && ability.targets.is_empty()
                            && ability.trigger.as_ref().is_some_and(|trigger| {
                                trigger.to_zone == Some(crate::AbilityZone::Graveyard)
                                    && trigger.additional_events.is_empty()
                                    && zone_successor::valid_capture(ability, catalog, trigger)
                            })))
                    && reflexive_ordinal.is_none_or(|ordinal| {
                        catalog.abilities.iter().any(|companion| {
                            companion.owner == ability.owner
                                && companion.ordinal == ordinal
                                && companion.kind == crate::AbilityKind::Triggered
                                && companion.id != ability.id
                        })
                    })
            }
            crate::ResolutionPaymentCost::MoveSelectedCards {
                zone,
                owner,
                object,
                count,
                destination,
            } => {
                resolution_selection::valid_cards(
                    *zone,
                    *owner,
                    *destination,
                    object.as_ref(),
                    catalog,
                ) && (1..=vizier_rules::MAXIMUM_BOUNDED_ITEMS).contains(count)
                    && (*destination != crate::AbilityZone::Library || *count == 1)
                    && ability.kind == crate::AbilityKind::Triggered
                    && matches!(
                        payment.effect_on,
                        crate::ResolutionPaymentOutcome::Paid
                            | crate::ResolutionPaymentOutcome::Declined
                    )
                    && payment.alternate_program.is_none()
                    && resolution_number::valid_object_payment(ability, catalog)
            }
            crate::ResolutionPaymentCost::AnteTopCardOfLibrary => matches!(
                payment.payer,
                crate::TriggerPlayer::TargetPlayer { target_group }
                    if valid_player_target_group(ability, target_group)
            ),
        })
}

fn continuous_group_is_valid(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    use crate::continuous_group::continuous_group;
    if ability.kind == AbilityKind::Static || ability.programs.continuous.len() <= 1 {
        return true;
    }
    // Each creation of a resolution captures in its own range of tags. The
    // contributions of one creation share one subject.
    let grouped = ability.programs.continuous.iter().any(|id| {
        catalog.program(*id).is_some_and(|program| {
            program
                .captures
                .iter()
                .any(|capture| continuous_group(capture.tag) > 0)
        })
    });
    let mut shared = std::collections::BTreeMap::new();
    ability.programs.continuous.iter().all(|id| {
        let Some(program) = catalog.program(*id) else {
            return false;
        };
        let Ok(operation) = decode_static_operation(program) else {
            return false;
        };
        if matches!(
            operation,
            crate::StaticOperation::ReplaceManaProduction { .. }
                | crate::StaticOperation::ChooseLandTapColor { .. }
                | crate::StaticOperation::AddManaOnTap { .. }
        ) {
            return !grouped;
        }
        // The engine creates the blocking restriction separately from the
        // characteristic layers. Both must bind the same object incarnation.
        let target = if let crate::StaticOperation::CantBeBlocked { target_capture }
        | crate::StaticOperation::RuleMatching {
            creation_capture: target_capture,
            ..
        }
        | crate::StaticOperation::PlayerRule {
            creation_capture: target_capture,
        } = operation
        {
            target_capture
        } else {
            let Ok(Some(target)) = operation.characteristic_target_capture_for_program(program)
            else {
                return false;
            };
            target
        };
        let group = continuous_group(target);
        if program
            .captures
            .iter()
            .any(|capture| continuous_group(capture.tag) != group)
        {
            return false;
        }
        let previous = *shared.entry(group).or_insert(target);
        previous == target
            || ability
                .programs
                .resolution
                .and_then(|id| catalog.program(id))
                .is_some_and(|resolution| {
                    crate::capture_alias::same_target(resolution, previous, target)
                })
    })
}

/// Whether the payer reveals a number of cards that they announce.
fn reveals_announced_number(ability: &AbilityDefinition) -> bool {
    ability.additional_costs.iter().any(|cost| {
        matches!(
            cost,
            crate::AdditionalCostDefinition::Counted { each, .. }
                if matches!(
                    each.as_ref(),
                    crate::AdditionalCostDefinition::RevealCardsFromHand { .. }
                )
        )
    })
}

fn valid_mana_ability_parameters(
    ability: &AbilityDefinition,
    program: &vizier_rules::Program,
    catalog: &DefinitionCatalog,
) -> bool {
    let Some(activation) = &ability.activation else {
        return false;
    };
    // X of a cost is a number that the activation announces (rule 107.3a).
    let announces_number = activation
        .mana_cost
        .and_then(|cost| catalog.cost(cost))
        .is_some_and(|cost| cost.symbols.contains(&crate::ManaSymbol::Variable))
        || ability
            .additional_costs
            .iter()
            .any(crate::cost_announces_number);
    let mut parameters = program
        .parameters
        .iter()
        .map(|parameter| parameter.value_type);
    if parameters.next() != Some(ValueType::Player) {
        return false;
    }
    // The number of revealed cards is a parameter, as a choice of mana is.
    if (!activation.mana_kind_choices.is_empty() || reveals_announced_number(ability))
        && parameters.next() != Some(ValueType::Int)
    {
        return false;
    }
    if crate::mana_next_untap::valid(program) {
        return activation.mana_kind_choices.len() >= 2 && ability.targets.is_empty();
    }
    let maximum_objects = ability
        .additional_costs
        .iter()
        .filter(|cost| {
            matches!(
                cost,
                crate::AdditionalCostDefinition::SacrificePermanent(_)
                    | crate::AdditionalCostDefinition::ExilePermanent(_)
                    | crate::AdditionalCostDefinition::SacrificeAnotherPermanent(_)
                    | crate::AdditionalCostDefinition::DiscardPermanentsOfType { .. }
                    | crate::AdditionalCostDefinition::SacrificeTokenSubtype(_)
            )
        })
        .count()
        + usize::from(activation.source_counter_cost.is_some());
    let has_activation_counter_payment = ability.activation_time_source_counter_payment().is_some();
    let mut remaining = parameters.collect::<Vec<_>>();
    // The announced number comes after the named color.
    if announces_number && remaining.first() == Some(&ValueType::Int) {
        remaining.remove(0);
    }
    if remaining.last() == Some(&ValueType::Ability)
        && [
            vizier_rules::ActionKind::ScheduleProgram,
            vizier_rules::ActionKind::CreateDelayedTriggeredAbility,
        ]
        .into_iter()
        .any(|action| {
            program
                .required_capabilities
                .contains(&vizier_rules::Capability::CoreAction(action))
        })
    {
        remaining.pop();
    }
    let has_source_counter_access = program.operations.iter().any(|operation| {
        matches!(
            operation,
            vizier_rules::Operation::ProposeEvent {
                kind: vizier_rules::ProposalKind::CounterChange,
                ..
            } | vizier_rules::Operation::Query {
                kind: vizier_rules::QueryKind::ObjectCounterCount,
                ..
            }
        )
    });
    let source_parameter = program
        .parameters
        .iter()
        .rev()
        .find(|parameter| parameter.value_type != ValueType::Ability);
    // A mana ability may read its source for the amount or the kind that it
    // adds (rule 605.1a). Payment evaluates the program as it asks.
    let has_source_query_access = source_parameter.is_some_and(|source| {
        source.value_type == ValueType::Object
            && vizier_rules::register_flow::live_at_start(&program.operations)
                .contains_key(&source.index)
    });
    remaining.len()
        <= maximum_objects
            + usize::from(has_activation_counter_payment)
            + usize::from(has_source_counter_access)
            + usize::from(has_source_query_access)
        && remaining.iter().enumerate().all(|(index, parameter)| {
            (*parameter == ValueType::Object && index < maximum_objects)
                || (has_activation_counter_payment
                    && index == maximum_objects
                    && *parameter == ValueType::Int)
                || (has_source_counter_access
                    && index == maximum_objects + usize::from(has_activation_counter_payment)
                    && *parameter == ValueType::Target)
                || (has_source_query_access
                    && index
                        == maximum_objects
                            + usize::from(has_activation_counter_payment)
                            + usize::from(has_source_counter_access)
                    && *parameter == ValueType::Object)
        })
}

fn is_any_color_mana_choices(choices: &[ManaKind]) -> bool {
    choices
        == [
            ManaKind::White,
            ManaKind::Blue,
            ManaKind::Black,
            ManaKind::Red,
            ManaKind::Green,
        ]
}

fn expression_object_indices_below(
    expression: &crate::ResolutionNumberExpression,
    bound: u16,
    depth: u8,
) -> bool {
    if depth >= 8 {
        return false;
    }
    match expression {
        crate::ResolutionNumberExpression::Constant(_) => true,
        crate::ResolutionNumberExpression::ActivationVariable { .. }
        | crate::ResolutionNumberExpression::SourcePower
        | crate::ResolutionNumberExpression::SourceCounterCount { .. }
        | crate::ResolutionNumberExpression::OpponentsDamageThisTurn
        | crate::ResolutionNumberExpression::ControllerDevotion { .. }
        | crate::ResolutionNumberExpression::SourceCharacteristicCount { .. }
        | crate::ResolutionNumberExpression::ResolutionVariable { .. }
        | crate::ResolutionNumberExpression::AnnouncedSpellX
        | crate::ResolutionNumberExpression::EmergeSacrificeToughness { .. } => false,
        crate::ResolutionNumberExpression::ObjectManaValue { object_index } => {
            *object_index < bound
        }
        crate::ResolutionNumberExpression::SubtractFloorZero {
            minuend,
            subtrahend,
        } => {
            expression_object_indices_below(minuend, bound, depth + 1)
                && expression_object_indices_below(subtrahend, bound, depth + 1)
        }
    }
}

/// Whether `target_group` names a one-player target group of this ability.
///
/// Target groups are numbered from one, matching the program's `target_spec`
/// operands and `ResolutionObjectDefinition::TargetGroup`.
fn valid_player_target_group(ability: &AbilityDefinition, target_group: u16) -> bool {
    usize::from(target_group)
        .checked_sub(1)
        .and_then(|index| ability.targets.get(index))
        .is_some_and(|group| {
            group.minimum == 1
                && group.maximum == 1
                && matches!(
                    group.predicate,
                    crate::TargetPredicate::Player | crate::TargetPredicate::OpponentPlayer
                )
        })
}

fn valid_resolution_payment_staging(payment: &crate::ResolutionPaymentDefinition) -> bool {
    payment.preparation_program.is_none()
        || matches!(
            payment.cost,
            crate::ResolutionPaymentCost::Fixed(_)
                | crate::ResolutionPaymentCost::FixedReflexive { .. }
                | crate::ResolutionPaymentCost::PlayerCounters { .. }
                | crate::ResolutionPaymentCost::PerSourceCounter { .. }
                | crate::ResolutionPaymentCost::SourcePowerLife
                | crate::ResolutionPaymentCost::PerSourceCounterLife { .. }
                | crate::ResolutionPaymentCost::PerSourceCounterPlacement { .. }
                | crate::ResolutionPaymentCost::PerSourceCounterAndLife { .. }
                | crate::ResolutionPaymentCost::Life { .. }
                | crate::ResolutionPaymentCost::MoveSelectedPermanents {
                    exact_source_counter: Some(_),
                    ..
                }
        )
}

fn valid_resolution_number_expression(
    expression: &crate::ResolutionNumberExpression,
    depth: u8,
) -> bool {
    if depth >= 8 {
        return false;
    }
    match expression {
        crate::ResolutionNumberExpression::Constant(value) => *value >= 0,
        crate::ResolutionNumberExpression::ActivationVariable { .. }
        | crate::ResolutionNumberExpression::SourcePower
        | crate::ResolutionNumberExpression::SourceCounterCount { .. }
        | crate::ResolutionNumberExpression::OpponentsDamageThisTurn
        | crate::ResolutionNumberExpression::ControllerDevotion { .. }
        | crate::ResolutionNumberExpression::SourceCharacteristicCount { .. }
        | crate::ResolutionNumberExpression::ResolutionVariable { .. }
        | crate::ResolutionNumberExpression::AnnouncedSpellX
        | crate::ResolutionNumberExpression::EmergeSacrificeToughness { .. } => false,
        crate::ResolutionNumberExpression::ObjectManaValue { object_index } => {
            *object_index < vizier_rules::MAXIMUM_BOUNDED_ITEMS
        }
        crate::ResolutionNumberExpression::SubtractFloorZero {
            minuend,
            subtrahend,
        } => {
            valid_resolution_number_expression(minuend, depth + 1)
                && valid_resolution_number_expression(subtrahend, depth + 1)
        }
    }
}

fn captures_are_available(required: &[CaptureSpec], available: &[CaptureSpec]) -> bool {
    required.iter().all(|capture| available.contains(capture))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use vizier_core::DenseId;
    use vizier_rules::{CaptureKind, CaptureSpec};

    use super::*;
    use crate::{
        AbilityLink, AbilityPrograms, ActivationDefinition, StaticContribution,
        TriggerControllerScope, TriggerDefinition, TriggerEventKind, ZonePredicate,
    };

    #[test]
    fn conditional_counter_choice_requires_canonical_escaped_source() {
        use vizier_rules::{
            ActionKind, Capability, ObjectPredicate, ObjectStateFact, Operation, Program,
            ProgramKind, QueryKind, Register,
        };

        let source = Register::new(0, ValueType::Object);
        let controller = Register::new(1, ValueType::Player);
        let holds = Register::new(2, ValueType::Bool);
        let singleton = Register::new(3, ValueType::ObjectSet);
        let matched = Register::new(4, ValueType::ObjectSet);
        let condition = Program {
            version: vizier_rules::IR_VERSION,
            continuation_version: vizier_rules::CONTINUATION_VERSION,
            kind: ProgramKind::TriggerCondition,
            parameters: vec![source, controller],
            captures: vec![],
            required_capabilities: [Capability::StateQuery, Capability::CandidateSelection].into(),
            operations: vec![
                Operation::AsObjectSet {
                    out: singleton,
                    input: source,
                },
                Operation::SelectMatching {
                    out: matched,
                    objects: singleton,
                    predicate: ObjectPredicate::State(ObjectStateFact::Escaped),
                    inputs: vec![],
                    maximum: 1,
                },
                Operation::Query {
                    out: holds,
                    kind: QueryKind::ObjectInSet,
                    inputs: vec![source, matched],
                },
                Operation::If {
                    condition: holds,
                    then_operations: vec![],
                    else_operations: vec![Operation::Fail { code: 1 }],
                },
                Operation::Return,
            ],
        };
        let registers = [0, 1, 2, 3].map(|index| Register::new(index, ValueType::Int));
        let values = [
            1,
            crate::CounterKind::PlusOnePlusOne.runtime_tag(),
            crate::CounterKind::Flying.runtime_tag(),
            crate::entry_counter_choice::NO_KIND,
        ];
        let mut operations = registers
            .into_iter()
            .zip(values)
            .map(|(out, value)| Operation::ConstInt { out, value })
            .collect::<Vec<_>>();
        operations.push(Operation::ApplyAction {
            kind: ActionKind::ChooseEntryCounters,
            inputs: registers.to_vec(),
            continuation_slot: Some(0),
            item_bound: 1,
        });
        operations.push(Operation::Return);
        let choice = Program {
            version: vizier_rules::IR_VERSION,
            continuation_version: vizier_rules::CONTINUATION_VERSION,
            kind: ProgramKind::Replacement,
            parameters: vec![],
            captures: vec![],
            required_capabilities: [
                Capability::CandidateSelection,
                Capability::PlayerDecision,
                Capability::CoreAction(ActionKind::ChooseEntryCounters),
            ]
            .into(),
            operations,
        };
        let mut catalog = crate::test_packs::slice().catalog;
        catalog.programs = vec![choice, condition.clone()].into();
        let mut entry = ability(AbilityKind::Static);
        entry.static_contributions.clear();
        entry.programs.replacement = Some(crate::ProgramId::from_index(0));
        entry.programs.condition = Some(crate::ProgramId::from_index(1));
        assert!(valid_activation_program(&entry, &catalog));

        let mut unrelated = condition.clone();
        if let Operation::SelectMatching { predicate, .. } = &mut unrelated.operations[1] {
            *predicate = ObjectPredicate::State(ObjectStateFact::Commander);
        }
        let mut malformed = condition;
        if let Operation::Query { inputs, .. } = &mut malformed.operations[2] {
            inputs.swap(0, 1);
        }
        for rejected in [unrelated, malformed] {
            catalog.programs[1] = rejected;
            assert!(!valid_activation_program(&entry, &catalog));
        }
    }

    #[test]
    fn static_selector_supertype_predicate_refuses_unknown_tags_under_negation() {
        use vizier_rules::ObjectPredicate;
        let definition = |tag| crate::SelectionPredicateDefinition {
            predicate: ObjectPredicate::Not(Box::new(ObjectPredicate::Supertype(tag))),
            inputs: vec![],
        };
        assert!(valid_selector_predicate(&definition(
            crate::Supertype::Legendary.runtime_tag()
        )));
        for tag in [0, 6, i64::MIN, i64::MAX] {
            assert!(!valid_selector_predicate(&definition(tag)));
        }
    }

    #[test]
    fn continuous_contributions_may_use_capture_subsets() {
        crate::voting_payoff_program::tests::canonical_payoffs_cover_filtered_and_unfiltered_subjects_and_both_tails();
        crate::voting_payoff_program::tests::historical_outputs_cannot_feed_an_unproved_suffix();
        crate::capture_alias::tests::conditional_aliases_require_the_same_parameter();
        let target = CaptureSpec {
            tag: 0,
            kind: CaptureKind::LockedTarget,
            value_type: ValueType::Target,
        };
        let power = CaptureSpec {
            tag: 1,
            kind: CaptureKind::ChosenValue,
            value_type: ValueType::Int,
        };

        assert!(captures_are_available(&[target], &[target, power]));
        assert!(!captures_are_available(&[target, power], &[target]));
    }

    fn ability(kind: AbilityKind) -> AbilityDefinition {
        let program = DenseId::from_index(0);
        let mut ability = AbilityDefinition {
            id: DenseId::from_index(0),
            owner: crate::AbilityOwner::Face(DenseId::from_index(0)),
            ordinal: 0,
            kind,
            active_zones: ZonePredicate {
                zones: vec![AbilityZone::Battlefield],
            },
            activation: None,
            additional_costs: Vec::new(),
            target_count_cost_increase: None,
            variable_mana_requirement: None,
            variable_mana_life_gain_bound: None,
            variable_maximum: None,
            trigger: None,
            trigger_rule: None,
            resolution_payment: None,
            resolution_sacrifice: None,
            resolution_object_choice: None,
            resolution_number_choice: None,
            resolution_subgame: None,
            resolution_objects: Vec::new(),
            resolution_mana_spend_restrictions: Vec::new(),
            static_contributions: Vec::new(),
            targets: Vec::new(),
            mode_choice: None,
            traits: BTreeSet::new(),
            captures: Vec::<CaptureSpec>::new(),
            link: None::<AbilityLink>,
            mechanic: DenseId::from_index(0),
            programs: AbilityPrograms::default(),
            emblem_definition: None,
            named_conjure_definitions: Vec::new(),
            token_definitions: Vec::new(),
            display: None,
        };
        match kind {
            AbilityKind::Spell => {
                ability.traits.insert(AbilityTrait::SpellAbility);
                ability.programs.resolution = Some(program);
            }
            AbilityKind::Activated => {
                ability.activation = Some(Box::new(ActivationDefinition {
                    loyalty_cost: None,
                    mana_cost: None,
                    dynamic_mana_cost: None,
                    variable_mana_cost_counter: None,
                    variable_mana_cost_value: None,
                    taps_source: true,
                    untaps_source: false,
                    source_disposition: crate::ActivationSourceDisposition::None,
                    source_counter_cost: None,
                    is_mana_ability: true,
                    notes_mana_kind_slot: None,
                    mana_kind_choices: Vec::new(),
                    mana_spend_restrictions: Vec::new(),
                    timing: crate::ActivationTiming::Any,
                    conditions: Vec::new(),
                    tracking: crate::ActivationTracking::None,
                    authority: crate::ActivationAuthority::Controller,
                    cost_adjustment: None,
                    mana_colors_among: None,
                }));
                ability.traits.insert(AbilityTrait::ManaAbility);
                ability.programs.resolution = Some(program);
            }
            AbilityKind::Triggered => {
                ability.trigger = Some(Box::new(TriggerDefinition {
                    event: TriggerEventKind::ZoneChange,
                    additional_events: Vec::new(),
                    step: None,
                    source_tap_condition: crate::SourceTapCondition::Any,
                    activation_cost_filter: crate::TriggerActivationCostFilter::Any,
                    activation_kind_filter: crate::TriggerActivationKindFilter::Any,
                    condition_program: None,
                    observation_condition: None,
                    intervening_condition: None,
                    from_zone: None,
                    to_zone: Some(AbilityZone::Battlefield),
                    zone_change_reason: crate::ZoneChangeReasonFilter::Any,
                    object_filter: None,
                    controller_scope: TriggerControllerScope::Any,
                    exclude_source: false,
                    subject: crate::TriggerSubject::Any,
                    captures: Vec::new(),
                }));
                ability.traits.insert(AbilityTrait::TriggeredAbility);
                ability.programs.resolution = Some(program);
            }
            AbilityKind::Static => {
                ability.static_contributions.push(StaticContribution {
                    value: None,
                    program,
                    layer: None,
                    condition: None,
                    selector: crate::StaticSelectorDefinition {
                        permanent_types: vec![DenseId::from_index(0)],
                        type_match: crate::StaticTypeMatch::Any,
                        excluded_permanent_types: Vec::new(),
                        subtypes: Vec::new(),
                        supertype: None,
                        color: None,
                        color_negated: false,
                        controller: crate::StaticControllerScope::Any,
                        tapped: None,
                        source_tapped: None,
                        object_filter: None,
                        attacking: false,
                        blocking: false,
                        object_relation: crate::StaticObjectRelation::Any,
                        predicate: None,
                    },
                });
                ability.traits.insert(AbilityTrait::StaticAbility);
            }
        }
        ability
    }

    #[test]
    fn every_base_kind_and_active_zone_has_a_valid_shape() {
        crate::chosen_color_mana_choice::tests::choice_program_verifies_round_trips_and_refuses_extra_effects();
        crate::mana_next_untap::tests::admission_and_rendering_reject_changed_subject_duration_or_extra_effects();
        let zones = [
            AbilityZone::Any,
            AbilityZone::Library,
            AbilityZone::Hand,
            AbilityZone::Battlefield,
            AbilityZone::Graveyard,
            AbilityZone::Stack,
            AbilityZone::Exile,
            AbilityZone::Command,
            AbilityZone::Ante,
            AbilityZone::Sideboard,
        ];
        for kind in [
            AbilityKind::Spell,
            AbilityKind::Activated,
            AbilityKind::Triggered,
            AbilityKind::Static,
        ] {
            for zone in zones {
                let mut ability = ability(kind);
                ability.active_zones.zones = vec![zone];
                assert!(valid_ability_shape(&ability), "{kind:?} in {zone:?}");
            }
        }

        let mut mana = ability(AbilityKind::Activated);
        let activation = mana.activation.as_mut().expect("mana activation");
        activation.taps_source = false;
        assert!(!valid_ability_shape(&mana));

        mana.activation.as_mut().expect("mana activation").mana_cost = Some(DenseId::from_index(0));
        assert!(valid_ability_shape(&mana));
    }

    #[test]
    fn missing_kind_subrecords_and_invalid_ranges_fail_closed() {
        let mut triggered = ability(AbilityKind::Triggered);
        triggered.trigger = None;
        assert!(!valid_ability_shape(&triggered));

        let mut activated = ability(AbilityKind::Activated);
        activated.programs.resolution = None;
        assert!(!valid_ability_shape(&activated));

        let mut static_ability = ability(AbilityKind::Static);
        static_ability.static_contributions.clear();
        assert!(!valid_ability_shape(&static_ability));

        let mut invalid_zones = ability(AbilityKind::Spell);
        invalid_zones.active_zones.zones = vec![AbilityZone::Any, AbilityZone::Stack];
        assert!(!valid_ability_shape(&invalid_zones));

        // The direct mana ABI binds its player input to the source controller.
        for authority in [
            crate::ActivationAuthority::AnyPlayer,
            crate::ActivationAuthority::SourceOwner,
        ] {
            let mut mana = ability(AbilityKind::Activated);
            mana.activation.as_mut().expect("mana activation").authority = authority;
            assert!(!valid_ability_shape(&mana));
        }
    }

    #[test]
    fn triggered_resolution_payment_may_continue_to_a_sacrifice_choice() {
        let mut triggered = ability(AbilityKind::Triggered);
        triggered.resolution_payment = Some(Box::new(crate::ResolutionPaymentDefinition {
            cost: crate::ResolutionPaymentCost::AnyAmount,
            payer: crate::TriggerPlayer::AbilityController,
            effect_on: crate::ResolutionPaymentOutcome::Declined,
            preparation_program: None,
            alternate_program: None,
        }));
        triggered.resolution_sacrifice = Some(Box::new(crate::ResolutionSacrificeDefinition {
            unless_opponent_counters: None,
            predicate: crate::TargetPredicate::Any,
            controller: crate::TriggerPlayer::AbilityController,
            chooser: crate::ResolutionSacrificeChooser::Controller,
            exclude_source: true,
            source_only: false,
            minimum: 1,
            effect_on: crate::ResolutionSacrificeOutcome::Unavailable,
        }));

        assert!(valid_ability_shape(&triggered));
    }

    #[test]
    fn resolution_staging_is_owned_by_nonmana_resolving_abilities() {
        let payment = crate::ResolutionPaymentDefinition {
            cost: crate::ResolutionPaymentCost::AnyAmount,
            payer: crate::TriggerPlayer::AbilityController,
            effect_on: crate::ResolutionPaymentOutcome::Declined,
            preparation_program: None,
            alternate_program: None,
        };

        let mut spell = ability(AbilityKind::Spell);
        spell.resolution_payment = Some(Box::new(payment.clone()));
        assert!(valid_ability_shape(&spell));

        let mut activated = ability(AbilityKind::Activated);
        activated.traits.remove(&AbilityTrait::ManaAbility);
        let activation = activated.activation.as_mut().expect("activation");
        activation.is_mana_ability = false;
        activation.source_disposition = crate::ActivationSourceDisposition::Exile;
        activated.resolution_payment = Some(Box::new(payment.clone()));
        assert!(valid_ability_shape(&activated));

        let mut mana = ability(AbilityKind::Activated);
        mana.resolution_payment = Some(Box::new(payment.clone()));
        assert!(!valid_ability_shape(&mana));

        let mut static_ability = ability(AbilityKind::Static);
        static_ability.resolution_payment = Some(Box::new(payment));
        assert!(!valid_ability_shape(&static_ability));
    }

    #[test]
    fn dynamic_resolution_payment_requires_bounded_spell_choices() {
        let mut spell = ability(AbilityKind::Spell);
        spell.resolution_payment = Some(Box::new(crate::ResolutionPaymentDefinition {
            cost: crate::ResolutionPaymentCost::DynamicGeneric(
                crate::ResolutionNumberExpression::SubtractFloorZero {
                    minuend: Box::new(crate::ResolutionNumberExpression::ObjectManaValue {
                        object_index: 1,
                    }),
                    subtrahend: Box::new(crate::ResolutionNumberExpression::ObjectManaValue {
                        object_index: 0,
                    }),
                },
            ),
            payer: crate::TriggerPlayer::AbilityController,
            effect_on: crate::ResolutionPaymentOutcome::Paid,
            preparation_program: None,
            alternate_program: None,
        }));
        spell.resolution_sacrifice = Some(Box::new(crate::ResolutionSacrificeDefinition {
            unless_opponent_counters: None,
            predicate: crate::TargetPredicate::PermanentTypes(vec![DenseId::from_index(0)]),
            controller: crate::TriggerPlayer::AbilityController,
            chooser: crate::ResolutionSacrificeChooser::Controller,
            exclude_source: false,
            source_only: false,
            minimum: 1,
            effect_on: crate::ResolutionSacrificeOutcome::Sacrificed,
        }));
        spell.resolution_object_choice = Some(Box::new(crate::ResolutionObjectChoiceDefinition {
            predicate: crate::TargetPredicate::ZoneCards {
                zone: AbilityZone::Library,
                card_types: vec![DenseId::from_index(0)],
                required_supertypes: Vec::new(),
                required_subtypes: Vec::new(),
            },
            source_player: crate::TriggerPlayer::AbilityController,
            chooser: crate::TriggerPlayer::AbilityController,
            minimum: 0,
            maximum: 1,
            reveal: true,
        }));
        assert!(valid_dynamic_resolution_staging(&spell));

        spell
            .resolution_object_choice
            .as_mut()
            .expect("choice")
            .maximum = 2;
        assert!(!valid_dynamic_resolution_staging(&spell));
        spell
            .resolution_object_choice
            .as_mut()
            .expect("choice")
            .maximum = 1;
        let crate::ResolutionPaymentCost::DynamicGeneric(
            crate::ResolutionNumberExpression::SubtractFloorZero { minuend, .. },
        ) = &mut spell.resolution_payment.as_mut().expect("payment").cost
        else {
            panic!("dynamic payment")
        };
        **minuend = crate::ResolutionNumberExpression::ObjectManaValue { object_index: 2 };
        assert!(!valid_dynamic_resolution_staging(&spell));
    }

    #[test]
    fn staged_resolution_payments_reject_runtime_unsupported_shapes() {
        let program = crate::ProgramId::from_index(0);
        let mut payment = crate::ResolutionPaymentDefinition {
            cost: crate::ResolutionPaymentCost::AnyAmount,
            payer: crate::TriggerPlayer::AbilityController,
            effect_on: crate::ResolutionPaymentOutcome::Declined,
            preparation_program: Some(program),
            alternate_program: None,
        };
        assert!(!valid_resolution_payment_staging(&payment));

        payment.cost = crate::ResolutionPaymentCost::PerSourceCounter {
            cost: crate::CostExprId::from_index(0),
            counter: crate::CounterKind::Wind,
        };
        payment.preparation_program = None;
        assert!(valid_resolution_payment_staging(&payment));

        payment.preparation_program = Some(program);
        assert!(valid_resolution_payment_staging(&payment));
    }
}
