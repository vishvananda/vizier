fn assert_paid_mana_ability_artifacts_round_trip() {
    for oracle_text in ["{R}: Add {B}.", "{G}: Add one mana of any color."] {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000327",
            "name": "Generic Mana Converter",
            "layout": "normal",
            "mana_cost": "{1}",
            "type_line": "Creature — Shaman",
            "oracle_text": oracle_text,
            "power": "1",
            "toughness": "1",
        })
        .to_string();
        let bytes = compile_oracle_fixture_artifact(&source, &evidence_for(&source))
            .expect("mana converter artifact");
        let loaded = load_cardpack(&bytes).expect("loaded mana converter");
        assert!(
            loaded.catalog.abilities[0]
                .activation
                .as_ref()
                .expect("mana activation")
                .mana_cost
                .is_some()
        );
        assert_eq!(encode_cardpack(&loaded).expect("re-encoded"), bytes);
    }
}
