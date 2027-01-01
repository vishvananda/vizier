//! Shared metadata preconditions for exact typed behavior decoders.

use crate::AbilityDefinition;
use vizier_rules::{CaptureKind, Operation, Program, Register, ValueType};

impl AbilityDefinition {
    /// The trigger supplies the defender for its battlefield targets.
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
                    matches!(
                        target.predicate,
                        crate::TargetPredicate::DefendingPlayerCreature
                            | crate::TargetPredicate::DefendingPlayerPermanentTypes(_)
                    )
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
    unstaged_metadata_with_payment(ability, false)
}

pub(crate) fn unstaged_metadata_except_payment(ability: &AbilityDefinition) -> bool {
    ability.activation.is_none() && unstaged_metadata_with_payment(ability, true)
}

fn unstaged_metadata_with_payment(ability: &AbilityDefinition, allow_payment: bool) -> bool {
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
        trigger_rule: None,
        resolution_payment,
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
        named_conjure_definitions,
        programs: _,
        display: _,
    } if (allow_payment || resolution_payment.is_none())
        && additional_costs.is_empty()
        && resolution_objects.is_empty()
        && resolution_mana_spend_restrictions.is_empty()
        && token_definitions.is_empty()
        && emblem_definition.is_none()
        && named_conjure_definitions.is_empty())
}

/// Identify the player parameter bound to the ability's controller at
/// creation. Any additional player parameter still reads the event actor.
#[must_use]
pub fn trigger_controller_parameter(program: &Program) -> Option<Register> {
    program.captures.iter().find_map(|capture| {
        if capture.kind != CaptureKind::ControllerAtCreation
            || capture.value_type != ValueType::Player
        {
            return None;
        }
        program
            .operations
            .iter()
            .find_map(|operation| match operation {
                Operation::Capture { capture_tag, value }
                    if *capture_tag == capture.tag
                        && value.value_type == ValueType::Player
                        && program.parameters.contains(value) =>
                {
                    Some(*value)
                }
                _ => None,
            })
    })
}

#[path = "player_link_contract.rs"]
pub(crate) mod player_link;

#[path = "marked_land_contract.rs"]
pub(crate) mod marked_land;
