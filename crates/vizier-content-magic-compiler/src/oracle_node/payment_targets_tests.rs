use super::{ActionKind, admits_targets};
use crate::{CardSource, OracleGrammarCompiler, default_ruleset};
use vizier_rules::ProgramKind;

#[test]
fn colored_cast_payment_target_compiles_normally() {
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let rules = default_ruleset().unwrap();
    for (name, color) in [
        ("red", crate::ManaColor::Red),
        ("blue", crate::ManaColor::Blue),
        ("green", crate::ManaColor::Green),
        ("white", crate::ManaColor::White),
        ("black", crate::ManaColor::Black),
    ] {
        let text = format!(
            "Whenever a player casts a {name} spell, you may pay {{3}}. If you do, untap target permanent."
        );
        let source: CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000f371",
            "name": "Payment Target Probe", "layout": "normal", "mana_cost": "{2}",
            "type_line": "Artifact", "oracle_text": text,
        }))
        .unwrap();
        let (path, card) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, crate::oracle_node::CompilePath::Node, "{name}");
        let card = card.unwrap();
        let ability = &card.abilities[0];
        let trigger = ability.spec.trigger.as_ref().unwrap();
        assert_eq!(
            trigger.object_filter,
            Some(crate::TargetSpecPredicate::spell_color(color))
        );
        assert_eq!(trigger.controller_scope, crate::TriggerControllerScope::Any);
        assert_eq!(
            ability.spec.targets,
            [crate::ability_spec::one(
                crate::TargetSpecPredicate::Permanent
            )]
        );
        let payment = ability.spec.resolution_payment.as_ref().unwrap();
        assert!(admits_targets(payment));
        assert!(
            matches!(&payment.cost, crate::ResolutionPaymentCostSpec::Fixed(cost) if cost.symbols == [crate::ManaSymbol::Generic(3)])
        );
        assert_eq!(
            ability.program,
            crate::compiler_effects::target_bool_action_program(
                ActionKind::SetObjectTapped,
                false,
                ProgramKind::TriggerResolution
            )
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&catalog).unwrap(), text);
    }
}

#[test]
fn colored_cast_payment_target_accepts_fixed_mana_operands() {
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let rules = default_ruleset().unwrap();
    for (cost, symbols) in [
        ("{1}", vec![crate::ManaSymbol::Generic(1)]),
        (
            "{1}{U}",
            vec![
                crate::ManaSymbol::Generic(1),
                crate::ManaSymbol::Kind(crate::ManaKind::Blue),
            ],
        ),
    ] {
        let text = format!(
            "Whenever a player casts a red spell, you may pay {cost}. If you do, untap target permanent."
        );
        let source: CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000f372",
            "name": "Payment Operand Probe", "layout": "normal", "mana_cost": "{2}",
            "type_line": "Artifact", "oracle_text": text,
        }))
        .unwrap();
        let (path, card) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, crate::oracle_node::CompilePath::Node, "{cost}");
        let card = card.unwrap();
        let payment = card.abilities[0].spec.resolution_payment.as_ref().unwrap();
        assert!(
            matches!(&payment.cost, crate::ResolutionPaymentCostSpec::Fixed(actual) if actual.symbols == symbols)
        );
    }
}

#[test]
fn payment_targets_admit_only_costs_without_a_later_selection() {
    let fixed = |symbols| crate::ResolutionPaymentCostSpec::Fixed(crate::ManaCostExpr { symbols });
    let mut payment = crate::ResolutionPaymentSpec {
        cost: fixed(vec![crate::ManaSymbol::Generic(3)]),
        payer: crate::TriggerPlayer::SubjectController,
        effect_on: crate::ResolutionPaymentOutcome::Declined,
        repetition: crate::ResolutionPaymentRepetition::Once,
        preparation_effects: vec![],
        alternate_effects: vec![],
    };
    assert!(admits_targets(&payment));
    payment.cost = crate::ResolutionPaymentCostSpec::Life { amount: 2 };
    assert!(admits_targets(&payment));
    payment.cost = fixed(vec![]);
    assert!(!admits_targets(&payment));
    payment.cost = crate::ResolutionPaymentCostSpec::AnyAmount;
    assert!(!admits_targets(&payment));
    payment.cost = crate::ResolutionPaymentCostSpec::AnyLife { optional: false };
    assert!(!admits_targets(&payment));
    payment.cost = crate::ResolutionPaymentCostSpec::MoveSelectedPermanents {
        mandatory: false,
        destination: crate::AbilityZone::Graveyard,
        selection: crate::ability_spec::ResolutionPermanentSelectionSpec {
            permanent_types: vec![crate::PermanentType::Artifact],
            required_subtypes: vec![],
            color: None,
            tapped: None,
            excluded_keywords: vec![],
            controller: Some(crate::TriggerPlayer::AbilityController),
            creator: None,
            object: None,
        },
        quantity_variable: 0,
        minimum: 1,
        maximum: 1,
        exact_source_counter: None,
    };
    assert!(admits_targets(&payment));
    payment.cost = crate::ResolutionPaymentCostSpec::DiscardCards { count: 1 };
    assert!(!admits_targets(&payment));
}
