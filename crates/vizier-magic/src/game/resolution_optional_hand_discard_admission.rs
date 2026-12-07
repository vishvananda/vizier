//! Admit the Aura entry trigger that may privately discard one nonland card.

use vizier_content_magic::{
    AbilityDefinition, AbilityKind, AbilityZone, ProgramId, TargetPredicate,
    TriggerControllerScope, TriggerEventKind, TriggerSubject, ZoneChangeReasonFilter,
};
use vizier_rules::{ActionKind, Operation, Program, ProgramInvocations, ProgramKind, ValueType};

pub(super) fn supports(
    definition: &AbilityDefinition,
    id: ProgramId,
    program: &Program,
    invocations: &ProgramInvocations,
) -> Option<bool> {
    if !invocations
        .actions
        .iter()
        .any(|action| action.kind == ActionKind::TargetHandOptionalNonlandDiscardByChooser)
    {
        return None;
    }
    Some(shape(definition, id, program, invocations))
}

fn shape(
    definition: &AbilityDefinition,
    id: ProgramId,
    program: &Program,
    invocations: &ProgramInvocations,
) -> bool {
    let Some(trigger) = definition.trigger.as_ref() else {
        return false;
    };
    let [player, chooser] = program.parameters.as_slice() else {
        return false;
    };
    let [target] = definition.targets.as_slice() else {
        return false;
    };
    if definition.kind != AbilityKind::Triggered
        || definition.programs.resolution != Some(id)
        || definition.active_zones.zones != [AbilityZone::Battlefield]
        || definition.resolution_sacrifice.is_some()
        || definition.resolution_payment.is_some()
        || definition.resolution_object_choice.is_some()
        || definition.resolution_number_choice.is_some()
        || definition.resolution_subgame.is_some()
        || target.predicate != TargetPredicate::Player
        || trigger.event != TriggerEventKind::ZoneChange
        || trigger.from_zone.is_some()
        || trigger.to_zone != Some(AbilityZone::Battlefield)
        || trigger.zone_change_reason != ZoneChangeReasonFilter::Any
        || trigger.subject != TriggerSubject::Source
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.object_filter.is_some()
        || !trigger.additional_events.is_empty()
        || trigger.step.is_some()
        || trigger.exclude_source
        || !trigger.captures.is_empty()
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || program.kind != ProgramKind::TriggerResolution
        || !program.captures.is_empty()
        || player.value_type != ValueType::Player
        || chooser.value_type != ValueType::Player
        || invocations.actions.len() != 1
        || !invocations.actions_are_isolated
    {
        return false;
    }
    matches!(
        program.operations.as_slice(),
        [
            Operation::ValidateTarget {
                target: actual_player,
                target_spec: 1,
            },
            Operation::ConstInt {
                out: count,
                value: 1,
            },
            Operation::ApplyAction {
                kind: ActionKind::TargetHandOptionalNonlandDiscardByChooser,
                inputs,
                continuation_slot: Some(0),
                item_bound: 1,
            },
            Operation::Return,
        ] if actual_player == player
            && inputs.as_slice() == [*player, *chooser, *count]
    )
}

#[cfg(test)]
pub(in crate::game) mod tests {
    use super::supports;

    pub(in crate::game) fn optional_private_nonland_hand_discard_is_admitted_only_for_its_aura_trigger()
     {
        const ID: &str = "00000000-0000-4000-8000-00000000fa21";
        let source = serde_json::json!({
            "oracle_id": ID,
            "name": "Generic Skull Aura",
            "layout": "normal",
            "type_line": "Enchantment — Aura",
            "oracle_text": "Enchant creature\nWhen this Aura enters, look at target player's hand. You may choose a nonland card from it. That player discards that card.\nWhen enchanted creature is dealt damage, destroy it.",
            "keywords": ["Enchant"]
        })
        .to_string();
        let pack = crate::CardPack::from_json_lines(&source).expect("generic cardpack");
        let definition = &pack.catalog().abilities[1];
        let id = definition.programs.resolution.expect("trigger resolution");
        let program = pack.catalog().program(id).expect("resolution program");
        let invocations = vizier_rules::inspect_invocations(program);
        assert_eq!(supports(definition, id, program, &invocations), Some(true));

        let mut damaged = program.clone();
        let vizier_rules::Operation::ConstInt { value, .. } = &mut damaged.operations[1] else {
            panic!("discard count");
        };
        *value = 2;
        assert_eq!(
            supports(
                definition,
                id,
                &damaged,
                &vizier_rules::inspect_invocations(&damaged)
            ),
            Some(false)
        );
    }
}
