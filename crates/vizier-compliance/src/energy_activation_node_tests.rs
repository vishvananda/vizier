use crate::player_view_retained_cost_tests::native_case;

#[test]
fn printed_energy_activation_and_shortfall_match_both_recipients() {
    use crate::ExecutionPath;
    let fixtures: &[(&str, &[u8], Option<&str>)] = &[
        (
            "paid energy",
            include_bytes!("testdata/consulate-turret-energy-cost.mtg"),
            Some(include_str!("testdata/consulate-turret-energy-cost.check")),
        ),
        (
            "insufficient energy",
            include_bytes!("testdata/consulate-turret-energy-short.mtg"),
            None,
        ),
    ];
    let sources = fixtures
        .iter()
        .map(|(_, source, _)| *source)
        .collect::<Vec<_>>();
    let card = serde_json::from_value(serde_json::json!({
        "oracle_id":"14d71432-c2e6-4c81-92ef-cf98e1fcf5f8", "name":"Consulate Turret",
        "layout":"normal", "mana_cost":"{3}", "type_line":"Artifact", "keywords":[],
        "oracle_text":"{T}: You get {E} (an energy counter).\n{T}, Pay {E}{E}{E}: This artifact deals 2 damage to target player or planeswalker."
    })).unwrap();
    let mut run =
        crate::adapter::fixture_session_for_sources_with_oracle(&sources, &[card]).unwrap();
    for &(name, source, checks) in fixtures {
        let native = run(native_case(source).as_bytes(), name, ExecutionPath::Native);
        let recipient = run(source, name, ExecutionPath::PlayerView);
        for outcome in [&native, &recipient] {
            assert_eq!(
                outcome.code,
                u8::from(checks.is_none()),
                "{name}: {}",
                String::from_utf8_lossy(&outcome.output)
            );
        }
        if let Some(checks) = checks {
            assert_eq!(native.output, recipient.output, "{name}");
            let observation = std::str::from_utf8(&native.output).unwrap();
            for fact in checks.lines().skip(1) {
                assert!(
                    crate::player_view_retained_cost_tests::private_fact_matches(observation, fact),
                    "{name}: {fact}\n{observation}"
                );
            }
        }
    }
}

#[test]
fn generic_energy_additional_cast_cost_matches_both_recipients() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "energy additional cast",
            include_bytes!("testdata/generic-energy-additional-cast.mtg"),
            include_str!("testdata/generic-energy-additional-cast.check"),
        ),
        (
            "energy additional cast shortfall",
            include_bytes!("testdata/generic-energy-additional-cast-short.mtg"),
            "illegal;\n",
        ),
    ]);
}

#[test]
fn generic_fixed_energy_resolution_payment_matches_both_recipients() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "paid",
            include_bytes!("testdata/generic-energy-resolution-paid.mtg"),
            include_str!("testdata/generic-energy-resolution-paid.check"),
        ),
        (
            "declined",
            include_bytes!("testdata/generic-energy-resolution-declined.mtg"),
            include_str!("testdata/generic-energy-resolution-declined.check"),
        ),
        (
            "short",
            include_bytes!("testdata/generic-energy-resolution-short.mtg"),
            include_str!("testdata/generic-energy-resolution-short.check"),
        ),
    ]);
}
