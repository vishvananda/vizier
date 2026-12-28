fn apply_counters(
    object: &ObjectState,
    rules: &CharacteristicRules,
    current: &mut CurrentCharacteristics,
) -> Result<(), CharacteristicError> {
    let mut values = [current.power, current.toughness];
    let result =
        vizier_engine::counter::apply_registered_deltas(&object.counters, &mut values, |kind| {
            rules
                .counter_deltas
                .get(&kind)
                .map(|delta| [delta.power, delta.toughness])
        });
    // Preserve the existing disposable calculation, including a partial update
    // if a later component overflows. The caller owns the failure boundary.
    [current.power, current.toughness] = values;
    result.ok_or(CharacteristicError::NumericOverflow)
}

fn apply_designations(
    object: &ObjectState,
    rules: &CharacteristicRules,
    current: &mut CurrentCharacteristics,
) -> Result<(), CharacteristicError> {
    for designation in &object.designations {
        if let Some(delta) = rules.designation_deltas.get(&designation.kind) {
            apply_scaled_delta(current, *delta, CheckedI64::new(1))?;
        }
    }
    if let Some(delta) = crate::state::perpetual::power_toughness(&object.designations) {
        apply_scaled_delta(current, delta, CheckedI64::new(1))?;
    }
    Ok(())
}

fn apply_scaled_delta(
    current: &mut CurrentCharacteristics,
    delta: PowerToughnessDelta,
    amount: GameInt,
) -> Result<(), CharacteristicError> {
    let mut values = [current.power, current.toughness];
    let result = vizier_engine::counter::apply_scaled_delta(
        &mut values,
        [delta.power, delta.toughness],
        amount,
    );
    [current.power, current.toughness] = values;
    result.ok_or(CharacteristicError::NumericOverflow)
}
