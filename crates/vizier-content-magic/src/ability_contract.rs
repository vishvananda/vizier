//! Shared metadata preconditions for exact typed behavior decoders.

use crate::AbilityDefinition;

impl AbilityDefinition {
    /// The trigger supplies the defender for its battlefield creature targets.
    #[must_use]
    pub fn source_attack_defender_target_trigger(&self) -> Option<&crate::TriggerDefinition> {
        self.trigger.as_deref().filter(|trigger| {
            trigger.subject == crate::TriggerSubject::Source
                && matches!(
                    trigger.event,
                    crate::TriggerEventKind::AttackersDeclared
                        | crate::TriggerEventKind::AttackerUnblocked
                )
                && self.targets.iter().any(|target| {
                    target.predicate == crate::TargetPredicate::DefendingPlayerCreature
                })
        })
    }
}

/// Excludes extra costs, choices and staged effects. Callers must also check
/// zones, kind, trigger, targets, traits, captures and the complete program set.
pub(crate) fn unstaged_metadata(ability: &AbilityDefinition) -> bool {
    ability.activation.is_none() && unstaged_metadata_except_activation(ability)
}

pub(crate) fn unstaged_metadata_except_activation(ability: &AbilityDefinition) -> bool {
    matches!(ability, AbilityDefinition {
        id: _, owner: _, ordinal: _, mechanic: _, kind: _,
        active_zones: _,
        activation: _,
        additional_costs,
        target_count_cost_increase: None,
        variable_mana_requirement: None,
        variable_mana_life_gain_bound: None,
        variable_maximum: None,
        trigger: _,
        resolution_payment: None,
        resolution_sacrifice: None,
        resolution_object_choice: None,
        resolution_number_choice: None,
        resolution_subgame: None,
        resolution_objects,
        resolution_mana_spend_restrictions,
        static_contributions: _,
        targets: _,
        mode_choice: None,
        traits: _, captures: _, link: None,
        token_definitions,
        emblem_definition,
        named_conjure_definition,
        programs: _,
    } if additional_costs.is_empty()
        && resolution_objects.is_empty()
        && resolution_mana_spend_restrictions.is_empty()
        && token_definitions.is_empty()
        && emblem_definition.is_none()
        && named_conjure_definition.is_none())
}
