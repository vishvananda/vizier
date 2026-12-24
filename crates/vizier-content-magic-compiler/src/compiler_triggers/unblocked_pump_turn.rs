#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn unblocked_pump_retains_end_of_turn_duration() {
        let card = crate::compiler_activated_tests::compile_activation_fixture(
            "Whenever this creature attacks and isn't blocked, it gets +1/+0 until end of turn.",
            "Creature — Goblin",
        );
        let ability = &card.abilities[0];
        assert_eq!(
            ability.spec.trigger.as_ref().unwrap().event,
            crate::TriggerEventKind::AttackerUnblocked
        );
        assert!(ability.program.operations.iter().any(|op| matches!(
            op,
            vizier_rules::Operation::ConstDuration {
                value: vizier_rules::DurationKind::UntilEndOfTurn,
                ..
            }
        )));
    }
}
