fn register_counter_rules(rules: &mut CharacteristicRules) {
    for (counter, power, toughness) in [
        (PLUS_ONE_PLUS_ONE_COUNTER, 1, 1),
        (PLUS_TWO_PLUS_TWO_COUNTER, 2, 2),
        (PLUS_ONE_PLUS_TWO_COUNTER, 1, 2),
        (PLUS_ONE_PLUS_ZERO_COUNTER, 1, 0),
        (PLUS_ZERO_PLUS_ONE_COUNTER, 0, 1),
        (PLUS_TWO_PLUS_ZERO_COUNTER, 2, 0),
        (PLUS_ZERO_PLUS_TWO_COUNTER, 0, 2),
        (MINUS_ONE_MINUS_ONE_COUNTER, -1, -1),
        (MINUS_TWO_MINUS_TWO_COUNTER, -2, -2),
        (MINUS_ZERO_MINUS_ONE_COUNTER, 0, -1),
        (MINUS_ZERO_MINUS_TWO_COUNTER, 0, -2),
        (MINUS_TWO_MINUS_ONE_COUNTER, -2, -1),
    ] {
        rules
            .register_counter_delta(
                counter,
                PowerToughnessDelta {
                    power: CheckedI64::new(power),
                    toughness: CheckedI64::new(toughness),
                },
            )
            .expect("unique built-in counter rule");
    }
}

fn register_base_toughness_rule(rules: &mut CharacteristicRules) {
    rules
        .register_effect_operation(
            SET_BASE_TOUGHNESS_EFFECT,
            CharacteristicEffectOperation::SetPowerToughness {
                target_capture: 0,
                power_capture: None,
                toughness_capture: Some(1),
            },
        )
        .expect("unique base-toughness effect operation");
}
