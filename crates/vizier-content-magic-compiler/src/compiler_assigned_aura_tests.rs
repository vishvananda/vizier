use crate::{ManaColor, ReminderPolicy, RulesTextRenderer, compile_json_line, default_ruleset};

pub(crate) fn assigned_auras_compile_and_render_every_oracle_clause() {
    crate::compiler_aura_trigger_support_tests::assigned_aura_cards_compile_and_render_from_oracle_text();
    crate::compiler_aura_trigger_support_tests::assert_aura_damage_destroy_contracts();
    crate::compiler_assigned_corpus_aura_tests::imprison_oracle_compiles_and_renders();
    crate::compiler_assigned_corpus_aura_tests::quiet_disrepair_oracle_compiles_and_renders();
    crate::compiler_assigned_corpus_aura_tests::paroxysm_oracle_compiles_and_renders();
    crate::compiler_assigned_corpus_aura_tests::artificers_hex_oracle_compiles_and_renders();
    crate::compiler_assigned_corpus_aura_tests::generic_shapes_round_trip_and_reject_changed_subjects();
    let ruleset = default_ruleset().expect("ruleset");
    for (oracle_id, name, mana_cost, type_line, oracle_text) in [
        (
            "2df3187b-4b91-4de9-9b26-d48a30700cec",
            "Splinter Twin",
            "{2}{R}{R}",
            "Enchantment — Aura",
            "Enchant creature\nEnchanted creature has \"{T}: Create a token that's a copy of this creature, except it has haste. Exile that token at the beginning of the next end step.\"",
        ),
        (
            "10fe402e-8d6f-4058-9f42-86f229055359",
            "Friendly Neighborhood",
            "{3}{W}",
            "Enchantment — Aura",
            "Enchant land\nWhen this Aura enters, create three 1/1 green and white Human Citizen creature tokens.\nEnchanted land has \"{1}, {T}: Target creature gets +1/+1 until end of turn for each creature you control. Activate only as a sorcery.\"",
        ),
        (
            "29fede1b-e379-46d4-93e9-a589c896add6",
            "Tarmogoyf Nest",
            "{2}{G}",
            "Kindred Enchantment — Lhurgoyf Aura",
            "Enchant land\nEnchanted land has \"{1}{G}, {T}: Create a Tarmogoyf token.\" (It's a {1}{G} Lhurgoyf creature with \"Tarmogoyf's power is equal to the number of card types among cards in all graveyards and its toughness is equal to that number plus 1.\")",
        ),
        (
            "5cd35d18-115b-4d7c-8d05-3d4c8303f46e",
            "Genju of the Fields",
            "{W}",
            "Enchantment — Aura",
            "Enchant Plains\n{2}: Until end of turn, enchanted Plains becomes a 2/5 white Spirit creature with \"Whenever this creature deals damage, its controller gains that much life.\" It's still a land.\nWhen enchanted Plains is put into a graveyard, you may return this card from your graveyard to your hand.",
        ),
    ] {
        let source = serde_json::json!({
            "oracle_id": oracle_id,
            "name": name,
            "layout": "normal",
            "mana_cost": mana_cost,
            "type_line": type_line,
            "oracle_text": oracle_text,
            "keywords": ["Enchant"],
        })
        .to_string();
        let compiled = compile_json_line(&source, &ruleset)
            .unwrap_or_else(|error| panic!("{name}: {error:#?}"));
        if name == "Tarmogoyf Nest" {
            let [token] = compiled.tokens.as_slice() else {
                panic!("Tarmogoyf Nest defines one token");
            };
            assert_eq!(token.spec.name, "Tarmogoyf");
            assert_eq!(token.spec.colors, [ManaColor::Green]);
            assert_eq!(token.spec.subtypes, ["Lhurgoyf"]);
            assert_eq!(token.spec.power, 0);
            assert_eq!(token.spec.toughness, 0);
            assert_eq!(token.spec.abilities.len(), 1);
            assert!(token.spec.mana_cost.is_some());
        }
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
        let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
        let catalog = loaded.catalog;
        let rendered =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{name}: {:?}", rendered.errors);
        // Attributed Oracle templates omit parenthetical reminders.
        // The full token definition lives in the catalog checked above.
        let expected = if name == "Tarmogoyf Nest" {
            oracle_text.split_once(" (").unwrap().0
        } else {
            oracle_text
        };
        assert_eq!(rendered.plain_text(&catalog).unwrap(), expected, "{name}");
    }
}

pub(crate) fn activated_copy_preserves_alternate_keyword_cost_and_timing() {
    let text = "{2}{U}, {T}, Discard a card: Create a token that's a copy of this creature, except it has flying. Exile that token at the beginning of the next end step. Activate only as a sorcery.";
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000ac01",
        "name": "Generic Costed Copy Source", "layout": "normal",
        "mana_cost": "{0}", "type_line": "Creature", "power": "2", "toughness": "3",
        "oracle_text": text,
    })
    .to_string();
    let compiled = compile_json_line(&source, &default_ruleset().unwrap()).unwrap();
    let evidence = crate::draft_evidence(&[compiled]).unwrap();
    let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
    let catalog = crate::load_cardpack(&bytes).unwrap().catalog;
    let rendered =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(rendered.plain_text(&catalog).unwrap(), text);
}
