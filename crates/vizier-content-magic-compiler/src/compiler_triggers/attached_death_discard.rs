#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn enchanted_creature_death_targets_a_player_to_discard_two() {
        let ability = crate::compiler_aura::compile_attached_fixture(
            "creature",
            "When enchanted creature dies, target player discards two cards.",
        );
        let trigger = ability.spec.trigger.as_ref().expect("death trigger");
        assert_eq!(trigger.event, crate::TriggerEventKind::ZoneChange);
        assert_eq!(trigger.from_zone, Some(crate::AbilityZone::Battlefield));
        assert_eq!(trigger.to_zone, Some(crate::AbilityZone::Graveyard));
        assert_eq!(trigger.subject, crate::TriggerSubject::AttachedObject);
        assert!(matches!(ability.spec.targets.as_slice(),
            [target] if target.predicate == crate::TargetSpecPredicate::Player));
        let program = &ability.program;
        assert!(program.operations.iter().any(|op| matches!(op,
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::TargetHandDiscardByChooser, inputs, ..
            } if inputs.first() == inputs.get(1)
                && program.operations.iter().any(|value| matches!(value,
                    vizier_rules::Operation::ConstInt { out, value: 2 } if inputs.get(2) == Some(out)))
        )));
    }
}
