use crate::{
    AbilityAst, CardSource, CompiledCard, CounterKind, EffectSpec, ResolutionNumberExpression,
    ResolutionPaymentCostSpec, StructuredAbility,
};
use vizier_rules::{Operation, ProposalKind, ValueType};

const SOURCE: &str = include_str!("../../../fixtures/cards/counter-payment-quantity.jsonl");

#[test]
fn token_counter_conversion_compiles_both_costs_and_owned_token_rules() {
    let source = include_str!("../../../fixtures/cards/token-counter-conversion.jsonl");
    for source in [
        source.to_owned(),
        source.replace("Tetravus", "Orbital Assembly").replace(
            "85255c26-4e74-4cf0-91a6-78ddba5abdc6",
            "00000000-0000-4000-8000-000000000955",
        ),
    ] {
        let ruleset = crate::default_ruleset().expect("ruleset");
        let card =
            crate::compile_oracle_fixture(&source, &ruleset).expect("complete conversion source");
        assert_eq!(card.coverage.status, crate::CoverageStatus::Parsed);
        let evidence = crate::draft_evidence(&[card]).expect("evidence");
        let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).expect("artifact");
        let pack = crate::load_cardpack(&bytes).expect("pack");
        assert_eq!(crate::encode_cardpack(&pack).expect("round trip"), bytes);
        let rendered = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id)
            .plain_text(&pack.catalog)
            .expect("render all clauses");
        let source: CardSource = serde_json::from_str(&source).expect("source");
        assert_eq!(rendered, source.oracle_text.expect("Oracle"));
        assert_eq!(
            pack.catalog
                .abilities
                .iter()
                .filter(|ability| ability.resolution_payment.is_some())
                .count(),
            2
        );
    }
}

#[test]
fn object_payment_quantities_compile_round_trip_and_render_from_typed_facts() {
    let source = include_str!("../../../fixtures/cards/object-payment-quantity.jsonl");
    let ruleset = crate::default_ruleset().expect("ruleset");
    let card = crate::compile_oracle_fixture(source, &ruleset).expect("object cost source");
    let evidence = crate::draft_evidence(&[card]).expect("evidence");
    let bytes = crate::compile_oracle_fixture_artifact(source, &evidence).expect("artifact");
    let pack = crate::load_cardpack(&bytes).expect("pack");
    assert_eq!(crate::encode_cardpack(&pack).expect("round trip"), bytes);
    let rendered = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
        .render_card(pack.catalog.cards[0].id)
        .plain_text(&pack.catalog)
        .expect("render");
    let parsed: CardSource = serde_json::from_str(source).expect("source");
    assert_eq!(Some(rendered), parsed.oracle_text);
    let payment_index = pack
        .catalog
        .abilities
        .iter()
        .position(|ability| {
            matches!(
                ability
                    .resolution_payment
                    .as_ref()
                    .map(|payment| &payment.cost),
                Some(crate::ResolutionPaymentCost::MoveSelectedPermanents { .. })
            )
        })
        .expect("object cost");
    for destination in [
        crate::AbilityZone::Battlefield,
        crate::AbilityZone::Stack,
        crate::AbilityZone::Any,
    ] {
        let mut invalid = pack.catalog.clone();
        let crate::ResolutionPaymentCost::MoveSelectedPermanents {
            destination: value, ..
        } = &mut invalid.abilities[payment_index]
            .resolution_payment
            .as_mut()
            .expect("cost")
            .cost
        else {
            panic!("cost");
        };
        *value = destination;
        assert!(crate::validate::catalog_ability_shapes(&invalid).is_err());
    }
    for unsupported in [
        "tokens created by another permanent",
        "creatures created with this artifact",
        "tokens created with target artifact",
    ] {
        assert!(
            crate::compile_oracle_fixture(
                &source.replace("tokens created with this artifact", unsupported),
                &ruleset
            )
            .is_err()
        );
    }
}

#[test]
fn counter_rewards_compile_from_typed_clause_parts_and_render_the_bound_amount() {
    let source = include_str!("../../../fixtures/cards/counter-payment-reward.jsonl");
    let ruleset = crate::default_ruleset().expect("ruleset");
    let card = crate::compile_oracle_fixture(source, &ruleset).expect("counter reward clauses");
    let evidence = crate::draft_evidence(&[card]).expect("evidence");
    let bytes = crate::compile_oracle_fixture_artifact(source, &evidence).expect("artifact");
    let pack = crate::load_cardpack(&bytes).expect("pack");
    assert_eq!(crate::encode_cardpack(&pack).expect("round trip"), bytes);
    let rendered = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
        .render_card(pack.catalog.cards[0].id)
        .plain_text(&pack.catalog)
        .expect("render");
    let source: CardSource = serde_json::from_str(source).expect("source");
    assert_eq!(Some(rendered), source.oracle_text);
}

fn reward_ast() -> AbilityAst {
    let card = crate::compile_oracle_fixture(SOURCE, &crate::default_ruleset().expect("ruleset"))
        .expect("counter cost source");
    let mut ast = card.abilities[1].ast.clone();
    let AbilityAst::TriggeredEffects {
        trigger, effects, ..
    } = &mut ast
    else {
        panic!("trigger");
    };
    let ResolutionPaymentCostSpec::SourceCounters { amount, .. } =
        &mut trigger.resolution_payment.as_mut().expect("payment").cost
    else {
        panic!("counter cost");
    };
    *amount = ResolutionNumberExpression::ResolutionVariable { variable: 19 };
    *effects = vec![EffectSpec::ChangeSourceCounters {
        counter: CounterKind::Vitality,
        amount: amount.clone(),
        maximum: None,
    }];
    ast
}

fn compile(ast: AbilityAst) -> Result<CompiledCard, Box<crate::CardCoverage>> {
    let mut source: CardSource = serde_json::from_str(SOURCE).expect("source");
    source.oracle_text = None;
    crate::compile_structured_card(
        source,
        &[StructuredAbility {
            face_index: 0,
            ordinal: 0,
            ast,
        }],
        &crate::default_ruleset().expect("ruleset"),
    )
}

fn amount_mut(ast: &mut AbilityAst) -> &mut ResolutionNumberExpression {
    let AbilityAst::TriggeredEffects { effects, .. } = ast else {
        panic!("trigger");
    };
    let [EffectSpec::ChangeSourceCounters { amount, .. }] = effects.as_mut_slice() else {
        panic!("counter reward");
    };
    amount
}

#[test]
fn counter_rewards_lower_bound_quantities_to_the_shared_counter_proposal() {
    let ast = reward_ast();
    let card = compile(ast.clone()).expect("bound counter quantity");
    let program = &card.abilities[0].program;
    assert_eq!(
        program
            .parameters
            .iter()
            .map(|value| value.value_type)
            .collect::<Vec<_>>(),
        [ValueType::Target, ValueType::Int]
    );
    assert!(
        program
            .operations
            .iter()
            .any(|operation| matches!(operation,
                Operation::ProposeEvent { kind: ProposalKind::CounterChange, inputs }
                    if inputs.last().is_some_and(|input| *input == program.parameters[1])
            ))
    );
    crate::default_ruleset()
        .expect("ruleset")
        .verify(program)
        .expect("verified program");
    let mut fixed = ast.clone();
    *amount_mut(&mut fixed) = ResolutionNumberExpression::Constant(19);
    assert_ne!(
        crate::hash::ability_ast_hash(&ast),
        crate::hash::ability_ast_hash(&fixed)
    );
    let fixed = compile(fixed).expect("fixed counter quantity");
    assert_eq!(fixed.abilities[0].program.parameters.len(), 1);
    assert!(
        fixed.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| matches!(operation, Operation::ConstInt { value: 19, .. }))
    );
}

#[test]
fn counter_reward_quantities_reject_unbound_values_and_undeclared_expression_kinds() {
    let ast = reward_ast();
    for amount in [
        ResolutionNumberExpression::ResolutionVariable { variable: 20 },
        ResolutionNumberExpression::ActivationVariable { variable: 0 },
        ResolutionNumberExpression::SourceCounterCount {
            counter: CounterKind::Vitality,
        },
        ResolutionNumberExpression::ObjectManaValue { object_index: 0 },
        ResolutionNumberExpression::SubtractFloorZero {
            minuend: Box::new(ResolutionNumberExpression::Constant(2)),
            subtrahend: Box::new(ResolutionNumberExpression::Constant(1)),
        },
    ] {
        let mut invalid = ast.clone();
        *amount_mut(&mut invalid) = amount;
        assert!(compile(invalid).is_err());
    }
    let mut missing = ast;
    let AbilityAst::TriggeredEffects { trigger, .. } = &mut missing else {
        panic!("trigger");
    };
    trigger.resolution_payment = None;
    assert!(compile(missing).is_err());
}
