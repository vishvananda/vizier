use super::{Rule, lower, source_effects};
use crate::oracle_node::context::Lowering;
use oracle_ir_grammar::model::{ir, mtg_types::CardType};

#[test]
fn minimum_blockers_requires_the_complete_typed_pair() {
    let group = |participants, comparison, amount| ir::RuleChange::CombatGroup {
        role: ir::CombatRole::BlockedAttacker,
        participants,
        others_only: false,
        comparison,
        amount,
    };
    let creature = ir::ObjectFilter::CardType(CardType::Creature);
    let valid = group(
        creature.clone(),
        ir::Comparison::GreaterOrEqual,
        ir::Expr::Constant(3),
    );
    let minimum = lower(&mut Lowering::default(), &valid).unwrap();
    assert_eq!(minimum, Rule::AtLeastThreeBlockers);
    let selector = crate::compiler_static::land_selector(Vec::new(), false);
    for rules in [
        vec![Rule::BlockersMustBeCreatures, minimum],
        vec![minimum, Rule::BlockersMustBeCreatures],
    ] {
        assert!(source_effects(&rules, &selector, &selector).is_some());
    }
    for rules in [
        vec![minimum],
        vec![Rule::BlockersMustBeCreatures],
        vec![
            Rule::BlockersMustBeCreatures,
            Rule::CantBeBlockedByMoreThanOne,
        ],
    ] {
        assert!(source_effects(&rules, &selector, &selector).is_none());
    }
    for invalid in [
        group(
            creature.clone(),
            ir::Comparison::GreaterOrEqual,
            ir::Expr::Constant(2),
        ),
        group(creature, ir::Comparison::Greater, ir::Expr::Constant(3)),
        group(
            ir::ObjectFilter::Any,
            ir::Comparison::GreaterOrEqual,
            ir::Expr::Constant(3),
        ),
    ] {
        assert!(lower(&mut Lowering::default(), &invalid).is_err());
    }
}

#[test]
fn conflicting_blocker_rules_compile_through_nodes() {
    let source = crate::oracle_node::tests::probe_source(
        "Creature",
        "This creature can't be blocked except by three or more creatures.\nThis creature can't be blocked by more than one creature.\nAll creatures able to block this creature do so.",
    );
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, crate::oracle_node::CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    for restriction in [
        vizier_rules::RestrictionKind::CantBeBlockedExceptByThreeOrMore,
        vizier_rules::RestrictionKind::CantBeBlockedByMoreThanOne,
        vizier_rules::RestrictionKind::MustBeBlockedByAllAble,
    ] {
        assert!(card.abilities.iter().any(|ability| {
            ability.program.operations.iter().any(|operation| {
                matches!(operation, vizier_rules::Operation::EmitRestriction { kind, .. } if *kind == restriction)
            })
        }));
    }
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn all_defending_creatures_compiles_as_a_restriction() {
    use crate::{ReminderPolicy, RulesTextRenderer, StaticRestriction};
    use vizier_rules::RestrictionKind;

    let kind = RestrictionKind::BlockedOnlyByAll;
    assert_eq!(kind.tag(), 232);
    assert_eq!(RestrictionKind::from_tag(232), Some(kind));
    assert_eq!(RestrictionKind::from_tag(u8::MAX), None);
    assert!(kind.inputs().is_empty());
    let rule = ir::RuleChange::Unique(ir::UniqueObjectRule::BlockedOnlyByAll);
    assert_eq!(
        lower(&mut Lowering::default(), &rule).unwrap(),
        Rule::BlockedOnlyByAll
    );

    let text = "Tromokratis has hexproof unless it's attacking or blocking.\nTromokratis can't be blocked unless all creatures defending player controls block it. (If any creature that player controls doesn't block this creature, it can't be blocked.)";
    let source = serde_json::json!({
        "oracle_id": "9aa2f27b-4c00-44c1-8bc4-014350f05b6d",
        "name": "Tromokratis", "layout": "normal", "mana_cost": "{5}{U}{U}",
        "type_line": "Legendary Creature — Kraken", "oracle_text": text,
        "power": "8", "toughness": "8", "colors": ["U"], "keywords": []
    });
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let card = serde_json::from_value(source.clone()).unwrap();
    let (path, result) = compiler.compile_with_path(&card, &rules);
    assert_eq!(path, crate::oracle_node::CompilePath::Node, "{result:?}");
    let evidence = crate::draft_evidence(&[result.unwrap()]).unwrap();
    let bytes = compiler
        .compile_cardpack_artifact(&source.to_string(), &evidence)
        .unwrap();
    let pack = crate::load_cardpack(&bytes).unwrap();
    assert_eq!(crate::encode_cardpack(&pack).unwrap(), bytes);
    assert!(pack.catalog.programs.iter().any(|program| {
        crate::decode_static_restriction(program) == Ok(StaticRestriction::BlockedOnlyByAll)
    }));
    let report = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None)
        .render_card(pack.catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert!(
        report
            .plain_text(&pack.catalog)
            .unwrap()
            .contains("can't be blocked unless all creatures defending player controls block it.")
    );
}
