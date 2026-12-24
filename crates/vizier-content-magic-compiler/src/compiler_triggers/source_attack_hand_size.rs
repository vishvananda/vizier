//! Self-attack trigger with an intervening controller hand-size condition.

#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn attaches_the_intervening_hand_size_condition_to_the_attack_trigger() {
        let card = crate::compiler_activated_tests::compile_activation_fixture(
            "Whenever this creature attacks, if you have ten or more cards in hand, it gets +10/+10 until end of turn.",
            "Creature — Demon",
        );
        let ability = &card.abilities[0];
        let trigger = ability.spec.trigger.as_ref().unwrap();
        assert_eq!(trigger.event, crate::TriggerEventKind::AttackersDeclared);
        assert_eq!(trigger.subject, crate::TriggerSubject::Source);
        let condition = ability
            .condition_program
            .as_ref()
            .expect("intervening condition");
        assert!(condition.operations.iter().any(|op| matches!(
            op,
            vizier_rules::Operation::Query {
                kind: vizier_rules::QueryKind::PlayerHandSize,
                ..
            }
        )));
        assert!(
            condition
                .operations
                .iter()
                .any(|op| matches!(op, vizier_rules::Operation::ConstInt { value: 10, .. }))
        );
    }
}
