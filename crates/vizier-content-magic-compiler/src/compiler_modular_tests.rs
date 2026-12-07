use crate::{CoverageStatus, ReminderPolicy, RulesTextRenderer};

fn source(text: &str) -> String {
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000f043", "name": "Generic Modular Subject",
        "layout": "normal", "type_line": "Artifact Creature — Construct", "mana_cost": "{2}",
        "power": "0", "toughness": "0", "oracle_text": text, "keywords": ["Modular"],
    });
    source.to_string()
}

fn compile(text: &str) -> Result<crate::CompiledCard, Box<crate::CardCoverage>> {
    crate::compile_json_line(&source(text), &crate::default_ruleset().unwrap())
}

fn modular_numbers_instances_and_reminders_compile_and_render() {
    for text in [
        "Modular 0",
        "Modular 1",
        "Modular 3",
        "Modular 42",
        "Modular 2 (This creature enters with two +1/+1 counters on it. When it dies, you may put its +1/+1 counters on target artifact creature.)",
        "Modular 1\nModular 2",
    ] {
        let card = compile(text).unwrap();
        assert_eq!(card.coverage.status, CoverageStatus::Parsed);
        let base = crate::default_ruleset().unwrap();
        let linked = crate::ruleset_for_cards(&base, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        let report = RulesTextRenderer::new(&catalog, ReminderPolicy::Standard)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{text}: {:?}", report.errors);
        let rendered = report.plain_text(&catalog).unwrap();
        assert_eq!(
            crate::normalize_oracle_for_comparison(&rendered, &["Modular".into()]).unwrap(),
            crate::normalize_oracle_for_comparison(text, &["Modular".into()]).unwrap()
        );
        let transfers = catalog
            .programs
            .iter()
            .filter(|program| {
                vizier_content_magic::source_counter_transfer::decode(program).is_some()
            })
            .count();
        assert_eq!(
            transfers,
            if text.contains("Modular 1\nModular 2") {
                2
            } else {
                1
            }
        );
    }
}

fn modular_rejects_malformed_and_metadata_only() {
    for text in [
        "Modular",
        "Modular -1",
        "Modular X",
        "Modular 2 extra",
        "Modular 4294967296",
        "",
    ] {
        assert!(compile(text).is_err(), "{text}");
    }
}

fn modular_transfer_decoder_rejects_wrong_source_and_counter() {
    let (ast, _, _) = super::modular(2).remove(1);
    let spec = crate::AbilitySpec::from_ast(&ast);
    let crate::TargetSpecPredicate::PermanentCharacteristics { required_types, .. } =
        &spec.targets[0].predicate
    else {
        panic!("modular requires both artifact and creature types");
    };
    assert_eq!(
        required_types,
        &[
            crate::PermanentType::Artifact,
            crate::PermanentType::Creature
        ]
    );
    let mut program = crate::compiler_counter_placement::lower(&spec).unwrap();
    assert_eq!(
        vizier_content_magic::source_counter_transfer::decode(&program),
        Some(crate::CounterKind::PlusOnePlusOne)
    );
    let original = program.clone();
    let vizier_rules::Operation::ConstInt { value, .. } = &mut program.operations[1] else {
        panic!("kind");
    };
    *value = 999;
    assert!(vizier_content_magic::source_counter_transfer::decode(&program).is_none());
    program = original;
    program.parameters.swap(0, 1);
    assert!(vizier_content_magic::source_counter_transfer::decode(&program).is_none());
}

fn modular_artifact_roundtrip_preserves_typed_rule_and_refuses_mutant_rendering() {
    let source = source("Modular 3");
    let card = compile("Modular 3").unwrap();
    // Authoring semantics must hash the new effect, not only its lowered program.
    let ast = &card.abilities[1].ast;
    let mut hash = vizier_core::CanonicalHasher::new(b"modular-authoring-test");
    crate::hash::hash_ability_ast(&mut hash, ast);
    let evidence = crate::draft_evidence(&[card]).unwrap();
    let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
    let loaded = crate::load_cardpack(&bytes).unwrap();
    assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
    let mut catalog = loaded.catalog;
    let card = catalog.cards[0].id;
    let render = |catalog: &crate::DefinitionCatalog| {
        RulesTextRenderer::new(catalog, ReminderPolicy::None).render_card(card)
    };
    assert_eq!(render(&catalog).plain_text(&catalog).unwrap(), "Modular 3");
    let death = catalog
        .abilities
        .iter()
        .position(|a| a.kind == crate::AbilityKind::Triggered)
        .unwrap();
    let original = catalog.abilities[death].clone();
    catalog.abilities[death]
        .traits
        .remove(&crate::AbilityTrait::OptionalResolution);
    assert!(!render(&catalog).is_complete());
    catalog.abilities[death] = original.clone();
    catalog.abilities[death].targets[0].predicate = crate::TargetPredicate::PermanentTypes(vec![
        catalog.registries.card_types.id_for("Creature").unwrap(),
    ]);
    assert!(!render(&catalog).is_complete());
    catalog.abilities[death] = original;
    catalog.abilities[death].trigger.as_mut().unwrap().to_zone = Some(crate::AbilityZone::Exile);
    assert!(!render(&catalog).is_complete());
}

pub(crate) fn assert_modular_support() {
    modular_numbers_instances_and_reminders_compile_and_render();
    modular_rejects_malformed_and_metadata_only();
    modular_transfer_decoder_rejects_wrong_source_and_counter();
    modular_artifact_roundtrip_preserves_typed_rule_and_refuses_mutant_rendering();
}
