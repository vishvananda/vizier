use crate::{
    CoverageStatus, NumberExpr, NumberVariable, PermanentType, ReminderPolicy, RulesTextRenderer,
    TargetSpecComparison, TargetSpecNumericComparison, TargetSpecNumericValue,
    TargetSpecObjectRole, TargetSpecPredicate, compile_cardpack_artifact, default_ruleset,
    draft_evidence, encode_cardpack, load_cardpack,
};

fn source(text: &str, activated: bool) -> String {
    let (kind, stats, cost) = if activated {
        ("Creature", r#", "power":"1", "toughness":"1""#, "{X}{B}")
    } else {
        ("Instant", "", "{X}{B}")
    };
    format!(
        r#"{{"oracle_id":"00000000-0000-4000-8000-00000000d301","name":"Generic Power Removal","layout":"normal","mana_cost":"{cost}","type_line":"{kind}","oracle_text":"{text}"{stats}}}"#
    )
}

pub(in crate::compiler_destruction) fn power_bounds_compile_render_and_round_trip() {
    use TargetSpecComparison::{GreaterThanOrEqual, LessThanOrEqual};
    let base = default_ruleset().expect("ruleset");
    let chosen_x = NumberExpr::Variable(NumberVariable::ChosenX);
    for (text, operand, comparison, activated, regenerate) in [
        (
            "Destroy target creature with power 2 or less.",
            NumberExpr::Constant(2),
            LessThanOrEqual,
            false,
            true,
        ),
        (
            "{T}: Destroy target creature with power 4 or greater.",
            NumberExpr::Constant(4),
            GreaterThanOrEqual,
            true,
            true,
        ),
        (
            "Destroy target creature with power X or less.",
            chosen_x,
            LessThanOrEqual,
            false,
            true,
        ),
        (
            "Destroy target creature with power 2 or less. It can't be regenerated.",
            NumberExpr::Constant(2),
            LessThanOrEqual,
            false,
            false,
        ),
    ] {
        let json = source(text, activated);
        let card = crate::compiler::compile_oracle_fixture(&json, &base)
            .expect("power-bounded destruction");
        assert_eq!(card.coverage.status, CoverageStatus::Parsed);
        let expected = match operand.clone() {
            NumberExpr::Constant(value) => TargetSpecPredicate::ObjectMatching {
                domain: vizier_content_magic::TargetObjectDomain::Permanent,
                predicate: vizier_rules::ObjectPredicate::All(vec![
                    vizier_rules::ObjectPredicate::CardTypes(PermanentType::Creature.runtime_bit()),
                    vizier_rules::ObjectPredicate::Compare {
                        number: vizier_rules::ObjectNumber::Power,
                        comparison: match comparison {
                            LessThanOrEqual => vizier_rules::IntegerComparison::LessThanOrEqual,
                            GreaterThanOrEqual => {
                                vizier_rules::IntegerComparison::GreaterThanOrEqual
                            }
                            other => panic!("unexpected comparison: {other:?}"),
                        },
                        value,
                    },
                ]),
                inputs: Vec::new(),
            },
            operand => TargetSpecPredicate::ObjectNumericComparison(TargetSpecNumericComparison {
                role: TargetSpecObjectRole::Permanent,
                required_types: vec![PermanentType::Creature],
                value: TargetSpecNumericValue::Power,
                comparison,
                operand,
            }),
        };
        assert_eq!(card.abilities[0].spec.targets[0].predicate, expected);
        assert!(
            card.abilities[0]
                .program
                .operations
                .iter()
                .all(|op| !matches!(op, vizier_rules::Operation::NativeCall { .. }))
        );
        assert!(card.abilities[0].program.operations.iter().any(|op| matches!(op, vizier_rules::Operation::ConstBool { value, .. } if *value == regenerate)));
        let evidence = draft_evidence(std::slice::from_ref(&card)).expect("evidence");
        let bytes = compile_cardpack_artifact(&json, &evidence).expect("artifact");
        let loaded = load_cardpack(&bytes).expect("decode");
        assert_eq!(encode_cardpack(&loaded).expect("encode"), bytes);
        let catalog = &loaded.catalog;
        let rendered =
            RulesTextRenderer::new(catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(rendered.plain_text(catalog).expect("text"), text);
    }
}
