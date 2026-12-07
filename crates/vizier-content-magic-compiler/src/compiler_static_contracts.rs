#[cfg(test)]
pub(crate) fn assert_packet_contracts() {
    chosen_color_protection::assert_packet_contracts();
    attached_conditional_keyword::tests::attached_conditional_keywords_compile_and_render();
    attached_control::tests::attached_enchantment_control_compiles_and_renders();
    attached_characteristics_grant::tests::attached_characteristic_and_granted_activation_parse_as_distinct_abilities();
}

fn lower_counter_scaled_characteristics(effect: &EffectSpec) -> Option<Program> {
    let EffectSpec::Primitive(crate::EffectPrimitive::ScaleCharacteristicsByCounters {
        changes:
            crate::CharacteristicValues {
                values: [power, toughness],
                keys: std::marker::PhantomData,
            },
        counter,
        count_source,
        ..
    }) = effect
    else {
        return None;
    };
    Some(static_power_toughness_by_counter_program(
        *power,
        *toughness,
        *counter,
        *count_source,
    ))
}
