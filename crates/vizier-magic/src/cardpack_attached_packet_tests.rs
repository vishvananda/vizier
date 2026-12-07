pub(super) fn assert_admission() {
    assert_operand_refusal();
    for (name, text) in [
        (
            "Generic Discard Death Aura",
            "Enchant creature\nWhen enchanted creature dies, target player discards two cards.",
        ),
        (
            "Generic Threshold Aura",
            "Enchant creature\nWhenever enchanted creature attacks, put a +1/+1 counter on it. Then if it has three or more +1/+1 counters on it, sacrifice this Aura.\nWhen you sacrifice this Aura, draw two cards.",
        ),
        (
            "Generic Random Upkeep Aura",
            "Enchant creature\nEnchanted creature doesn't untap during its controller's untap step.\nAt the beginning of the upkeep of enchanted creature's controller, that player may discard a card at random. If the player does, untap that creature.",
        ),
        (
            "Generic Discard Casting Aura",
            "Enchant creature\nEnchanted creature gets +1/+1, has menace, and is a Symbiote in addition to its other types.\nYou may cast this card from your graveyard by discarding a card in addition to paying its other costs.",
        ),
    ] {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000ab91",
            "name": name, "layout": "normal", "mana_cost": "{0}",
            "type_line": "Enchantment — Aura", "oracle_text": text, "keywords": ["Enchant"],
        })
        .to_string();
        let rules = vizier_content_magic_compiler::default_ruleset().unwrap();
        let grammar = vizier_content_magic_compiler::OracleGrammarCompiler::shared().unwrap();
        let compiled = grammar.compile_json_line(&source, &rules).unwrap();
        let evidence = vizier_content_magic_compiler::draft_evidence(&[compiled]).unwrap();
        let bytes = grammar
            .compile_cardpack_artifact(&source, &evidence)
            .unwrap();
        let pack = crate::CardPack::from_artifact(&bytes)
            .unwrap_or_else(|error| panic!("{name}: {error}"));
        let card = pack.id_for_name(name).unwrap();
        let rendered = vizier_content_magic::RulesTextRenderer::new(
            pack.catalog(),
            vizier_content_magic::ReminderPolicy::None,
        )
        .render_card(card);
        assert!(rendered.is_complete(), "{name}: {:?}", rendered.errors);
        assert_eq!(rendered.plain_text(pack.catalog()).unwrap(), text);
    }
}

// Damaged operands cannot be rendered as a valid counter or optional-discard rule.
fn assert_operand_refusal() {
    use vizier_rules::Operation;
    let mut counter = vizier_content_magic::attached_counter_threshold::program(3);
    let Operation::ProposeEvent { inputs, .. } = &mut counter.operations[4] else {
        panic!("counter proposal");
    };
    inputs.swap(0, 1);
    assert!(vizier_content_magic::attached_counter_threshold::decode(&counter).is_none());
    let mut optional = vizier_content_magic::attached_upkeep_discard::program();
    optional.operations.swap(0, 1);
    assert!(!vizier_content_magic::attached_upkeep_discard::matches(
        &optional
    ));
}
