//! Source attack trigger that doubles +1/+1 counters before a power check.

#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn counter_doubling_checks_the_resulting_power_threshold() {
        let oracle = "Whenever this creature attacks, double the number of +1/+1 counters on it. Then if it has power ten or greater, draw a card.";
        let kind = "Creature — Plant";
        let node = crate::compiler_activated_tests::compile_activation_fixture(oracle, kind);
        crate::compiler_trigger_counter_double_power_draw::tests::doubles_counter_total_before_testing_power_and_drawing(&node);
        let operations = &node.abilities[0].program.operations;
        let bound = operations
            .iter()
            .find_map(|op| {
                if let vizier_rules::Operation::ConstInt { value: 10, out } = op {
                    Some(*out)
                } else {
                    None
                }
            })
            .expect("power threshold");
        assert!(
            operations
                .iter()
                .any(|op| matches!(op,vizier_rules::Operation::CompareInt{
            right,comparison:vizier_rules::IntegerComparison::GreaterThanOrEqual,..
        } if *right==bound))
        );
    }
}
