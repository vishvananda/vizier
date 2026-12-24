use crate::{
    CoverageStatus, EffectRecipient, EffectSpec, ReminderPolicy, RulesTextRenderer,
    TargetSpecPredicate, compile_json_line, default_ruleset,
};

fn assert_compiles_and_renders(text: &str, type_line: &str) {
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000de57",
        "name": "Generic Union Removal", "layout": "normal", "mana_cost": "{1}{B}",
        "type_line": type_line, "oracle_text": text,
        "keywords": if text.starts_with("Convoke") { vec!["Convoke", "Surveil"] } else { vec![] },
    })
    .to_string();
    let card = compile_json_line(&source, &default_ruleset().expect("ruleset"))
        .unwrap_or_else(|error| panic!("{text}: {error:?}"));
    assert_eq!(card.coverage.status, CoverageStatus::Parsed);
    let ability = card
        .abilities
        .iter()
        .find(|ability| !ability.spec.targets.is_empty())
        .expect("targeted ability");
    assert_eq!(ability.spec.targets.len(), 1);
    if crate::catalog_builder::display::is_node_lowered(ability) {
        // Node lowering names the general type union; the program carries the
        // destruction and the template carries the text.
        assert_eq!(
            ability.spec.targets[0].predicate,
            TargetSpecPredicate::PermanentTypes(vec![
                crate::PermanentType::Creature,
                crate::PermanentType::Planeswalker,
            ])
        );
    } else {
        assert_eq!(
            ability.spec.targets[0].predicate,
            TargetSpecPredicate::CreatureOrPlaneswalker
        );
        assert!(matches!(
            ability.spec.effects.first(),
            Some(EffectSpec::DestroyObject {
                recipient: EffectRecipient::Target,
                regeneration_allowed,
            }) if *regeneration_allowed != text.contains("can't be regenerated")
        ));
    }
    assert!(card.abilities.iter().all(|ability| {
        ability
            .program
            .operations
            .iter()
            .all(|operation| !matches!(operation, vizier_rules::Operation::NativeCall { .. }))
    }));
    let evidence = crate::draft_evidence(std::slice::from_ref(&card)).expect("evidence");
    let bytes = crate::compile_cardpack_artifact(&source, &evidence).expect("artifact");
    let pack = crate::load_cardpack(&bytes).expect("roundtrip");
    let report = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None)
        .render_card(pack.catalog.cards[0].id);
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    let rendered = report
        .blocks
        .iter()
        .map(|block| block.plain_text(&pack.catalog).expect("text"))
        .collect::<Vec<_>>()
        .join("\n");
    assert_eq!(rendered, text);
}

pub(super) fn union_destruction_compiles_lowers_and_roundtrips() {
    for type_line in ["Instant", "Sorcery"] {
        assert_compiles_and_renders("Destroy target creature or planeswalker.", type_line);
    }
    assert_compiles_and_renders(
        "Destroy target creature or planeswalker. It can't be regenerated.",
        "Instant",
    );
    assert_compiles_and_renders(
        "{2}, {T}: Destroy target creature or planeswalker.",
        "Artifact",
    );
}

pub(super) fn union_destruction_composes_with_convoke_and_surveil() {
    assert_compiles_and_renders(
        "Convoke\nDestroy target creature or planeswalker. Surveil 2.",
        "Instant",
    );
}
