use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, AbilityTrait, DefinitionCatalog,
    TargetPredicate, TriggerActivationCostFilter, TriggerActivationKindFilter,
    TriggerControllerScope, TriggerEventKind, TriggerSubject,
};

use super::fragments::TokenBuilder;
use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::attached_combat_power_damage_program::{self, CombatDamageAmount};

fn validate_trigger(
    ability: &AbilityDefinition,
    subject: TriggerSubject,
) -> Result<(), RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "unblocked optional-damage trigger",
        ))?;
    if trigger.event != TriggerEventKind::AttackerUnblocked
        || !trigger.additional_events.is_empty()
        || trigger.step.is_some()
        || trigger.source_tap_condition != crate::SourceTapCondition::Any
        || trigger.activation_cost_filter != TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != TriggerActivationKindFilter::Any
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.zone_change_reason != crate::ZoneChangeReasonFilter::Any
        || trigger.object_filter.is_some()
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.exclude_source
        || trigger.subject != subject
        || !trigger.captures.is_empty()
        || trigger.observation_condition.is_some()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "unblocked optional-damage trigger filters",
        ));
    }
    Ok(())
}

fn validate_target(
    ability: &AbilityDefinition,
    catalog: &DefinitionCatalog,
    attached: bool,
) -> Result<(), RulesTextErrorKind> {
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one required unblocked damage target",
        ));
    };
    let creature = catalog
        .registries
        .card_types
        .id_for(crate::PermanentType::Creature.oracle_name())
        .ok_or(RulesTextErrorKind::MissingSemanticToken(
            super::SemanticTokenKind::CardType,
        ))?;
    let expected = if attached {
        TargetPredicate::PermanentCharacteristics {
            required_types: vec![creature],
            required_supertypes: Vec::new(),
            required_subtypes: Vec::new(),
            required_keywords: Vec::new(),
            required_colors: Vec::new(),
            excluded_types: Vec::new(),
            excluded_colors: Vec::new(),
            excluded_supertypes: Vec::new(),
            excluded_subtypes: Vec::new(),
            excluded_keywords: Vec::new(),
            controller: crate::TargetControllerRelation::Any,
            owner: crate::TargetOwnerRelation::Any,
            nontoken: false,
            attacking: None,
            exclude_source: true,
            comparisons: Vec::new(),
        }
    } else {
        TargetPredicate::PermanentTypes(vec![creature])
    };
    if target.minimum != 1
        || target.maximum != 1
        || !target.distinct
        || target.predicate != expected
        || target.maximum_source_counter.is_some()
        || target.chooser != crate::TargetChooser::AbilityController
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "required creature target",
        ));
    }
    Ok(())
}

pub(super) fn render(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if ability.kind != AbilityKind::Triggered
        || ability.activation.is_some()
        || ability.resolution_object_choice.is_some()
        || !ability.traits.contains(&AbilityTrait::OptionalResolution)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "unblocked optional-damage ability shape",
        ));
    }
    let attached = ability
        .trigger
        .as_ref()
        .is_some_and(|trigger| trigger.subject == TriggerSubject::AttachedObject);
    validate_trigger(
        ability,
        if attached {
            TriggerSubject::AttachedObject
        } else {
            TriggerSubject::Source
        },
    )?;
    validate_target(ability, catalog, attached)?;
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "unblocked optional-damage program",
        ))?;
    let mut output = TokenBuilder::default();
    if let Some(amount) =
        attached_combat_power_damage_program::decode_source_combat_prevention(program)
    {
        // This composition is source-only, optional, and has no other stages.
        // The exact program decoder fixes the prevention scope and duration.
        if attached
            || ability.active_zones.zones != [crate::AbilityZone::Battlefield]
            || ability.traits
                != std::collections::BTreeSet::from([
                    AbilityTrait::TriggeredAbility,
                    AbilityTrait::OptionalResolution,
                ])
            || ability.captures != program.captures
            || ability.link.is_some()
            || ability.trigger_rule.is_some()
            || ability.target_count_cost_increase.is_some()
            || ability.variable_mana_requirement.is_some()
            || ability.variable_mana_life_gain_bound.is_some()
            || ability.variable_maximum.is_some()
            || !ability.token_definitions.is_empty()
            || ability.emblem_definition.is_some()
            || !ability.named_conjure_definitions.is_empty()
            || !ability.additional_costs.is_empty()
            || ability.resolution_payment.is_some()
            || ability.resolution_sacrifice.is_some()
            || ability.resolution_number_choice.is_some()
            || ability.resolution_subgame.is_some()
            || !ability.resolution_objects.is_empty()
            || !ability.resolution_mana_spend_restrictions.is_empty()
            || !ability.static_contributions.is_empty()
            || ability.mode_choice.is_some()
            || ability.programs.condition.is_some()
            || ability.programs.cost.is_some()
            || ability.programs.replacement.is_some()
            || !ability.programs.continuous.is_empty()
            || ability.programs.event_body.is_some()
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "source combat-prevention ability shape",
            ));
        }
        output.text(format!("Whenever this creature attacks and isn't blocked, you may have it deal {amount} damage to target creature. If you do, prevent all combat damage this creature would deal this turn."));
        return Ok(output.finish());
    }
    match (
        attached,
        attached_combat_power_damage_program::decode(program),
    ) {
        (true, Some(CombatDamageAmount::PowerPlus(amount))) if amount > 0 => {
            output.text(format!("Whenever enchanted creature attacks and isn't blocked, its controller may have it deal damage equal to its power plus {amount} to another target creature. If that player does, the attacking creature assigns no combat damage this turn."));
        }
        (false, Some(CombatDamageAmount::Fixed(amount))) => {
            output.text(format!("Whenever this creature attacks and isn't blocked, you may have it deal {amount} damage to target creature. If you do, this creature assigns no combat damage this turn."));
        }
        _ => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "unblocked optional-damage program",
            ));
        }
    }
    Ok(output.finish())
}
