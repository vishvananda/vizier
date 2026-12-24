//! Fixed mana splice binds the face and retains the copied spell program.
use super::CompilePath;

fn source(name: &str, cost: &str, text: &str) -> crate::CardSource {
    serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-00000000f501", "name":name,
        "layout":"normal", "mana_cost":cost, "type_line":"Instant — Arcane",
        "oracle_text":text, "keywords":["Splice"]
    }))
    .unwrap()
}

#[test]
fn fixed_mana_splice_binds_arcane_cost_and_spell_program() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (name, cost, text) in [
        (
            "Vital Surge",
            "{1}{G}",
            "You gain 3 life.\nSplice onto Arcane {1}{G}",
        ),
        (
            "Desperate Ritual",
            "{1}{R}",
            "Add {R}{R}{R}.\nSplice onto Arcane {1}{R}",
        ),
    ] {
        let mut card = source(name, cost, text);
        if cost.is_empty() {
            card.mana_cost = None;
        }
        let (path, result) = compiler.compile_with_path(&card, &rules);
        assert_eq!(path, CompilePath::Node, "{name}: {result:?}");
        let node = result.unwrap();
        assert_eq!(node.abilities.len(), 1);
        assert!(node.abilities[0].spec.effects.is_empty());
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
        let catalog = crate::build_catalog(vec![node], &linked).unwrap();
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{name}: {:?}", report.errors);
        assert_eq!(report.plain_text(&catalog).unwrap(), text);
    }
}

#[test]
fn splice_refuses_other_qualifications_costs_and_invalid_combinations() {
    use oracle_ir_grammar::model::{ir, mtg_types::SubType};
    let ability = |filter, parts| ir::Ability::Mechanic {
        mechanic: ir::Mechanic::SpliceOnto,
        cost: Some(ir::Cost { parts }),
        amount: None,
        filter: Some(filter),
    };
    let accepts = |value| super::lower(0, &value, std::slice::from_ref(&value)).is_ok();
    let mana = || vec![ir::CostPart::Mana(vec![ir::ManaSymbol::Generic(1)])];
    assert!(accepts(ability(
        ir::ObjectFilter::Subtype(SubType::Arcane),
        mana()
    )));
    assert!(!accepts(ability(ir::ObjectFilter::Any, mana())));
    assert!(!accepts(ability(
        ir::ObjectFilter::Subtype(SubType::Arcane),
        vec![ir::CostPart::Life(ir::Expr::Constant(1))]
    )));
    assert!(!accepts(ability(
        ir::ObjectFilter::Subtype(SubType::Arcane),
        vec![ir::CostPart::Mana(vec![ir::ManaSymbol::X])]
    )));
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    {
        let text = "You gain 3 life.\nSplice onto Arcane {1}{G}\nSplice onto Arcane {1}{G}";
        let (path, result) =
            compiler.compile_with_path(&source("Splice Probe", "{1}{G}", text), &rules);
        assert!(result.is_err(), "{text}: {path:?}");
    }
}

#[test]
fn splice_binds_targeted_and_absent_mana_cost_spell_programs() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (name, cost, text, targets) in [
        (
            "Splice Probe",
            "{1}{U}",
            "Return target creature to its owner's hand.\nSplice onto Arcane {3}{U}",
            1,
        ),
        (
            "Splice Probe",
            "{1}{U}",
            "Splice Probe deals 2 damage to any target.\nSplice onto Arcane {1}{R}",
            1,
        ),
        (
            "Splice Probe",
            "",
            "Draw a card.\nSplice onto Arcane {1}{U}",
            0,
        ),
    ] {
        let mut card = source(name, cost, text);
        if cost.is_empty() {
            card.mana_cost = None;
        }
        let (path, result) = compiler.compile_with_path(&card, &rules);
        assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
        let card = result.unwrap();
        assert_eq!(card.card.faces[0].splice.len(), 1);
        assert_eq!(card.abilities.len(), 1);
        assert_eq!(card.abilities[0].spec.targets.len(), targets);
        assert!(!card.abilities[0].program.operations.is_empty());
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        crate::build_catalog(vec![card], &linked).unwrap();
    }
}

#[test]
fn nonmana_splice_binds_typed_payments_and_spell_program() {
    use crate::{AdditionalCostExtension as Ext, AdditionalCostSpec as Cost, TargetSpecPredicate};
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (text, expected) in [
        (
            "You gain 3 life.\nSplice onto Arcane—Sacrifice two Mountains.",
            Cost::Extension(Ext::SacrificePermanents {
                predicate: TargetSpecPredicate::PermanentCharacteristics {
                    required_types: vec![],
                    required_colors: vec![],
                    required_subtypes: vec!["Mountain".into()],
                    required_keywords: vec![],
                    required_supertypes: vec![],
                    excluded_types: vec![],
                    excluded_colors: vec![],
                    excluded_supertypes: vec![],
                    excluded_subtypes: vec![],
                    excluded_keywords: vec![],
                    controller: crate::TargetSpecControllerRelation::Any,
                    owner: crate::TargetSpecOwnerRelation::Any,
                    nontoken: false,
                    attacking: None,
                    exclude_source: false,
                    comparisons: vec![],
                },
                count: 2,
            }),
        ),
        (
            "You gain 3 life.\nSplice onto Arcane—Exile four cards from your graveyard.",
            Cost::Extension(Ext::ExileCardsFromYourGraveyard {
                count: 4,
                card_types: Vec::new(),
                exclude_source: false,
            }),
        ),
    ] {
        let (path, result) =
            compiler.compile_with_path(&source("Splice Probe", "{1}{G}", text), &rules);
        assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
        let node = result.unwrap();
        let splice = &node.card.faces[0].splice[0];
        assert!(splice.mana_cost.symbols.is_empty());
        assert_eq!(splice.additional_costs, [expected]);
        assert_eq!(node.abilities.len(), 1);
        assert!(!node.abilities[0].program.operations.is_empty());
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
        let catalog = crate::build_catalog(vec![node], &linked).unwrap();
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(report.plain_text(&catalog).unwrap(), text);
    }
}

#[test]
fn splice_refuses_incomplete_or_ambiguous_nonmana_payments() {
    use oracle_ir_grammar::model::{ir, mtg_types::SubType};
    let ability = |parts| ir::Ability::Mechanic {
        mechanic: ir::Mechanic::SpliceOnto,
        cost: Some(ir::Cost { parts }),
        amount: None,
        filter: Some(ir::ObjectFilter::Subtype(SubType::Arcane)),
    };
    let accepts = |value| super::lower(0, &value, std::slice::from_ref(&value)).is_ok();
    let sacrifice = |choose, scope| ir::CostPart::Sacrifice {
        choose,
        objects: ir::ObjectSet::Zone {
            scope,
            kind: ir::ObjectKind::Permanent,
            filter: ir::ObjectFilter::Subtype(SubType::Mountain),
        },
    };
    let battlefield = || ir::ZoneScope::Shared(ir::EventZone::Battlefield);
    assert!(!accepts(ability(vec![sacrifice(None, battlefield())])));
    assert!(!accepts(ability(vec![sacrifice(
        Some(ir::Count::Exactly(ir::Expr::Constant(0))),
        battlefield()
    )])));
    assert!(!accepts(ability(vec![sacrifice(
        Some(ir::Count::Exactly(ir::Expr::Constant(2))),
        ir::ZoneScope::Shared(ir::EventZone::Exile)
    )])));
    assert!(!accepts(ability(vec![
        sacrifice(
            Some(ir::Count::Exactly(ir::Expr::Constant(2))),
            battlefield()
        ),
        ir::CostPart::Life(ir::Expr::Constant(1))
    ])));
}

#[test]
fn splice_instant_or_sorcery_preserves_host_qualification_and_program() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let mut card = source(
        "Everdream",
        "{2}{U}",
        "Draw a card.\nSplice onto instant or sorcery {2}{U}",
    );
    card.oracle_id = "5b17d3c5-6085-416e-9afd-8ed0639ae7d2".to_owned();
    card.type_line = Some("Instant".to_owned());
    let (path, result) = compiler.compile_with_path(&card, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let node = result.unwrap();
    assert_eq!(
        node.card.faces[0].splice[0].qualification,
        crate::SpliceQualificationSpec::CardTypes(vec!["Instant".into(), "Sorcery".into()])
    );
    assert_eq!(node.abilities.len(), 1);
    assert!(!node.abilities[0].program.operations.is_empty());
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
    crate::build_catalog(vec![node], &linked).unwrap();
}

#[test]
fn splice_keeps_mill_program_and_target() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let mut card = source(
        "Dampen Thought",
        "{1}{U}",
        "Target player mills four cards.\nSplice onto Arcane {1}{U} (As you cast an Arcane spell, you may reveal this card from your hand and pay its splice cost. If you do, add this card's effects to that spell.)",
    );
    card.keywords.push("Mill".to_owned());
    card.oracle_id = "fa0ef984-b4e0-4c48-978c-0648e49d53f5".to_owned();
    let (path, result) = compiler.compile_with_path(&card, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let node = result.unwrap();
    assert_eq!(node.card.faces[0].splice.len(), 1);
    assert_eq!(node.abilities.len(), 1);
    assert_eq!(node.abilities[0].spec.targets.len(), 1);
    let program = &node.abilities[0].program;
    assert!(
        program
            .operations
            .iter()
            .any(|op| matches!(op, vizier_rules::Operation::ConstInt { value: 4, .. }))
    );
    assert!(program.operations.iter().any(|op| matches!(
        op,
        vizier_rules::Operation::ResolveRegion {
            kind: vizier_rules::RegionKind::Library,
            ..
        }
    )));
    assert!(program.operations.iter().any(|op| matches!(
        op,
        vizier_rules::Operation::ResolveRegion {
            kind: vizier_rules::RegionKind::Graveyard,
            ..
        }
    )));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
    crate::build_catalog(vec![node], &linked).unwrap();
}

#[test]
fn splice_mill_with_multiple_declarations_keeps_price_order() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let card = source(
        "Splice Probe",
        "{1}{U}",
        "Target player mills four cards.\nSplice onto Arcane {1}{U}\nSplice onto Arcane {2}{U}",
    );
    let result = compiler.compile(&card, &rules).unwrap();
    let choices = &result.card.faces[0].splice;
    assert_eq!(choices.len(), 2);
    assert_eq!(choices[0].qualification, choices[1].qualification);
    for (choice, generic) in choices.iter().zip([1, 2]) {
        assert_eq!(
            choice.mana_cost.symbols,
            [
                crate::ManaSymbol::Generic(generic),
                crate::ManaSymbol::Kind(crate::ManaKind::Blue)
            ]
        );
    }
}
