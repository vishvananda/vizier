pub(crate) const DEATH: &str = "When enchanted creature dies, that creature's controller chooses a creature that this card could enchant. If the player does, return this card to the battlefield under your control attached to that creature. If they don't, return this card to the battlefield under your control as a non-Aura enchantment. It loses \"enchant creature\" and gains \"At the beginning of that player's upkeep, this enchantment deals 1 damage to that player.\"";

#[test]
fn takklemaggot_return_program_and_granted_upkeep_are_linked() {
    use vizier_rules::{Operation, ProposalKind, ValueType};

    let text = format!(
        "Enchant creature\nAt the beginning of the upkeep of enchanted creature's controller, put a -0/-1 counter on that creature.\n{DEATH}"
    );
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id": "31d01633-86f8-4a3f-9c28-f6968e056ba3",
        "name": "Takklemaggot", "layout": "normal", "mana_cost": "{2}{B}{B}",
        "type_line": "Enchantment — Aura", "oracle_text": text, "keywords": ["Enchant"]
    }))
    .unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (_, result) = compiler.compile_with_path(&source, &rules);
    let card = result.unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();

    let (ability, ordinal) = catalog
        .abilities
        .iter()
        .find_map(|ability| {
            let program = catalog.program(ability.programs.resolution?)?;
            vizier_content_magic::aura_reincarnation::decode(program)
                .map(|ordinal| (ability, ordinal))
        })
        .expect("return program");
    let trigger = ability.trigger.as_ref().unwrap();
    assert_eq!(trigger.subject, crate::TriggerSubject::AttachedObject);
    assert_eq!(trigger.from_zone, Some(crate::AbilityZone::Battlefield));
    assert_eq!(trigger.to_zone, Some(crate::AbilityZone::Graveyard));
    assert_eq!(
        trigger.captures,
        [crate::TriggerCapture::ZoneChangePredecessor]
    );
    let granted = catalog
        .ability(catalog.ability_on_owner(ability.owner, ordinal).unwrap())
        .unwrap();
    let trigger = granted.trigger.as_ref().unwrap();
    assert_eq!(trigger.step, Some(crate::TriggerStep::Upkeep));
    assert_eq!(
        trigger.controller_scope,
        crate::TriggerControllerScope::ChosenPlayer
    );
    let program = catalog
        .program(granted.programs.resolution.unwrap())
        .unwrap();
    let [player] = program.parameters.as_slice() else {
        panic!("upkeep player parameter")
    };
    assert_eq!(player.value_type, ValueType::Player);
    let [
        Operation::ConstInt { out, value: 1 },
        Operation::ProposeEvent {
            kind: ProposalKind::Damage,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        panic!("upkeep damage program")
    };
    assert_eq!(inputs.as_slice(), [*player, *out]);
}

pub(crate) fn assert_contract() {
    let rules = crate::default_ruleset().unwrap();
    for (name, damage) in [
        ("Generic Reincarnating Aura", 1),
        ("Different Returning Curse", 3),
    ] {
        let death = DEATH.replace("deals 1 damage", &format!("deals {damage} damage"));
        let text = format!(
            "Enchant creature\nAt the beginning of the upkeep of enchanted creature's controller, put a -0/-1 counter on that creature.\n{death}"
        );
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000cd05", "name": name, "layout": "normal",
            "mana_cost": "{2}{B}{B}", "type_line": "Enchantment — Aura", "oracle_text": text,
            "keywords": ["Enchant"],
        })
        .to_string();
        let compiled = crate::compile_oracle_fixture(&source, &rules).expect("reincarnating Aura");
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
        let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&catalog).unwrap(), text);
        crate::catalog_ability_shapes(&catalog).expect("reincarnation typed decode");
        let evidence =
            crate::draft_evidence(&[crate::compile_oracle_fixture(&source, &rules).unwrap()])
                .unwrap();
        crate::compile_oracle_fixture_artifact(&source, &evidence)
            .expect("serialized typed program");
    }
}
