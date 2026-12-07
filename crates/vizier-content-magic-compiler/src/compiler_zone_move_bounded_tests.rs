use crate::{
    AbilityAst, AbilityZone, EffectPrimitive, EffectSpec, PermanentType, TargetSpecPredicate,
};
use vizier_rules::{Operation, SelectorKind};

fn source(text: &str) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000b802",
        "name": "Generic Optional Graveyard Return",
        "layout": "normal",
        "mana_cost": "{1}{B}{B}",
        "type_line": "Sorcery",
        "oracle_text": text,
    })
    .to_string()
}

fn optional_graveyard_return_uses_one_distinct_legal_target_set() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let text = "Return up to two target creature cards from your graveyard to your hand.";
    let card = crate::compile_json_line(&source(text), &ruleset).expect("compile bounded return");
    assert!(
        matches!(&card.abilities[0].ast, AbilityAst::SpellEffects(spell)
        if matches!(spell.targets.as_slice(), [target]
            if target.minimum == 0 && target.maximum == 2 && target.distinct
                && target.predicate == TargetSpecPredicate::SourceControllerZoneCards {
                    zone: AbilityZone::Graveyard, card_types: vec![PermanentType::Creature],
                })
            && matches!(spell.effects.as_slice(), [EffectSpec::Primitive(EffectPrimitive::MoveTarget(move_spec))]
                if move_spec == &crate::ZoneMoveDestination::OwnerHand.into()))
    );
    assert!(matches!(card.abilities[0].program.operations.as_slice(), [
        Operation::Query { .. },
        Operation::Select { selector: SelectorKind::LegalTargets, maximum: 2, .. },
        Operation::Simultaneous { maximum: 2, operations },
        Operation::Return,
    ] if matches!(operations.as_slice(), [Operation::ForEach { maximum: 2, .. }])));
    let evidence = crate::draft_evidence(std::slice::from_ref(&card)).expect("evidence");
    let bytes = crate::compile_cardpack_artifact(&source(text), &evidence).expect("artifact");
    let loaded = crate::load_cardpack(&bytes).expect("load");
    let report = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
        .render_card(loaded.catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    let rendered = report.plain_text(&loaded.catalog).expect("render");
    assert_eq!(rendered, text);
}

fn activated_and_triggered_clauses_keep_the_optional_target_iteration() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let mut input: serde_json::Value = serde_json::from_str(&source(
        "{B}: Return up to two target creature cards from your graveyard to your hand.",
    ))
    .expect("source");
    input["type_line"] = "Artifact".into();
    let card = crate::compile_json_line(&input.to_string(), &ruleset).expect("activated return");
    assert!(matches!(
        card.abilities[0].program.operations.as_slice(),
        [
            Operation::Query { .. },
            Operation::Select { maximum: 2, .. },
            Operation::Simultaneous { maximum: 2, .. },
            Operation::Return
        ]
    ));
    let evidence = crate::draft_evidence(std::slice::from_ref(&card)).expect("activated evidence");
    let bytes = crate::compile_cardpack_artifact(&input.to_string(), &evidence)
        .expect("activated artifact");
    let loaded = crate::load_cardpack(&bytes).expect("load activated artifact");
    let rendered = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
        .render_card(loaded.catalog.cards[0].id)
        .plain_text(&loaded.catalog)
        .expect("render activation");
    assert_eq!(rendered, input["oracle_text"].as_str().expect("text"));
    input["type_line"] = "Creature".into();
    input["power"] = "2".into();
    input["toughness"] = "2".into();
    input["oracle_text"] = "When this creature enters, return up to two target creature cards from your graveyard to your hand.".into();
    let triggered =
        crate::compile_json_line(&input.to_string(), &ruleset).expect("triggered return");
    assert_eq!(
        triggered.abilities[0].spec.targets,
        card.abilities[0].spec.targets
    );
    assert_eq!(
        triggered.abilities[0].program.kind,
        vizier_rules::ProgramKind::TriggerResolution
    );
    let evidence = crate::draft_evidence(&[triggered]).expect("evidence");
    let bytes = crate::compile_cardpack_artifact(&input.to_string(), &evidence)
        .expect("triggered artifact");
    let loaded = crate::load_cardpack(&bytes).expect("load");
    let rendered = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
        .render_card(loaded.catalog.cards[0].id)
        .plain_text(&loaded.catalog)
        .expect("render trigger");
    assert_eq!(rendered, input["oracle_text"].as_str().expect("text"));
}

pub(crate) fn assert_bounded_return_contract() {
    activated_and_triggered_clauses_keep_the_optional_target_iteration();
    optional_graveyard_return_uses_one_distinct_legal_target_set();
}

#[test]
fn printed_blood_fountain_return_renders_complete_activation_cost() {
    let source = include_str!("testdata/blood-fountain-official-normalized.jsonl").trim();
    let compiler = crate::OracleGrammarCompiler::shared().expect("Oracle Grammar");
    let card = compiler
        .compile_json_line(source, &crate::default_ruleset().unwrap())
        .expect("official Blood Fountain");
    let evidence = crate::draft_evidence(std::slice::from_ref(&card)).expect("evidence");
    let bytes = compiler
        .compile_cardpack_artifact(source, &evidence)
        .expect("artifact");
    let pack = crate::load_cardpack(&bytes).expect("load artifact");
    let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::Standard)
        .render_card(pack.catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    let lines = report
        .blocks
        .iter()
        .map(|block| block.plain_text(&pack.catalog).unwrap())
        .collect::<Vec<_>>();
    assert_eq!(lines.len(), 2);
    assert_eq!(
        lines[1],
        "{3}{B}, {T}, Sacrifice this artifact: Return up to two target creature cards from your graveyard to your hand."
    );
    assert_eq!(
        report.plain_text(&pack.catalog).unwrap(),
        "When this artifact enters, create a Blood token. (It's an artifact with \"{1}, {T}, Discard a card, Sacrifice this token: Draw a card.\")\n{3}{B}, {T}, Sacrifice this artifact: Return up to two target creature cards from your graveyard to your hand."
    );
}
