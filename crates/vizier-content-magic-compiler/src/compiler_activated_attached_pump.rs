#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn tapped_attached_source_pumps_the_enchanted_creature() {
        let card = crate::compiler_activated_tests::compile_activation_fixture(
            "Enchant creature\n{T}: Enchanted creature gets +2/-2 until end of turn.",
            "Enchantment — Aura",
        );
        let activation = card
            .abilities
            .iter()
            .find_map(|ability| ability.spec.activation.as_ref())
            .expect("activated attached pump");
        assert!(activation.taps_source);
    }
}
