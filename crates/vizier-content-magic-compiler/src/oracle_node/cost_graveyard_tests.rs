use crate::oracle_node::{NodeAbility, tests::audit};
use crate::{AbilityZone, AdditionalCostSpec, PermanentType, TargetSpecPredicate};

#[test]
fn singleton_creature_card_uses_existing_graveyard_payment() {
    let rows = audit(
        "Creature — Bird",
        "{T}, Exile a creature card from your graveyard: You gain 1 life.",
    );
    let Some(NodeAbility::Activated(ability)) = &rows[0].lowered else {
        panic!("{:?}", rows[0].refusals)
    };
    assert!(ability.activation.taps_source);
    assert_eq!(
        ability.activation.additional_costs,
        [AdditionalCostSpec::Exile(
            TargetSpecPredicate::SourceControllerZoneCards {
                zone: AbilityZone::Graveyard,
                card_types: vec![PermanentType::Creature]
            }
        )]
    );
}

#[test]
fn unsupported_count_owner_and_type_are_refused() {
    use super::exile_graveyard_card;
    use oracle_ir_grammar::model::{ir, mtg_types::CardType};
    let make = |count, players, kind| ir::CostObjectSelection {
        choose: Some(ir::Count::Exactly(ir::Expr::Constant(count))),
        objects: ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Players {
                players,
                zone: ir::EventZone::Graveyard,
            },
            kind: ir::ObjectKind::Card,
            filter: ir::ObjectFilter::CardType(kind),
        },
    };
    let own = || ir::PlayerSet::One(ir::PlayerRef::AbilityController);
    let exile = ir::MovementDestination::Exile {
        visibility: ir::ExileVisibility::FaceUp,
        arrival: ir::ExileArrival::default(),
    };
    for selection in [
        make(0, own(), CardType::Creature),
        make(1, own(), CardType::Kindred),
        make(1, ir::PlayerSet::All, CardType::Creature),
    ] {
        assert!(exile_graveyard_card(&[selection], &exile).is_none());
    }
    let facedown = ir::MovementDestination::Exile {
        visibility: ir::ExileVisibility::FaceDown,
        arrival: ir::ExileArrival::default(),
    };
    assert!(exile_graveyard_card(&[make(1, own(), CardType::Creature)], &facedown).is_none());
}

#[test]
fn arbitrary_card_and_instant_or_sorcery_use_existing_costs() {
    use crate::AdditionalCostExtension;
    for (text, expected) in [
        (
            "{0}, Exile a card from your graveyard: You gain 1 life.",
            AdditionalCostSpec::Extension(AdditionalCostExtension::ExileCardsFromYourGraveyard {
                count: 1,
                card_types: Vec::new(),
                exclude_source: false,
            }),
        ),
        (
            "{0}, Exile an instant or sorcery card from your graveyard: You gain 1 life.",
            AdditionalCostSpec::Exile(TargetSpecPredicate::SourceControllerZoneCardTypes {
                zone: AbilityZone::Graveyard,
                card_types: vec!["Instant".into(), "Sorcery".into()],
            }),
        ),
    ] {
        let rows = audit("Creature — Bird", text);
        let Some(NodeAbility::Activated(ability)) = &rows[0].lowered else {
            panic!("{text}: {:?}", rows[0].refusals)
        };
        assert_eq!(ability.activation.additional_costs, [expected]);
        let source = serde_json::from_value(serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-00000000e810", "name":"Exile Probe", "layout":"normal", "mana_cost":"{0}", "type_line":"Creature — Bird", "power":"1", "toughness":"1", "oracle_text": text
        })).unwrap();
        let rules = crate::default_ruleset().unwrap();
        let (path, result) = crate::OracleGrammarCompiler::shared()
            .unwrap()
            .compile_with_path(&source, &rules);
        assert_eq!(path, crate::oracle_node::CompilePath::Node, "{result:?}");
        let compiled = result.unwrap();
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
        let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn top_graveyard_exile_preserves_order_and_refuses_other_selections() {
    use super::exile_graveyard_card;
    use oracle_ir_grammar::model::ir;
    let destination = ir::MovementDestination::Exile {
        visibility: ir::ExileVisibility::FaceUp,
        arrival: ir::ExileArrival::default(),
    };
    let selection = |end, count, filter, choose| ir::CostObjectSelection {
        choose,
        objects: ir::ObjectSet::Take {
            objects: Box::new(ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Players {
                    players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                    zone: ir::EventZone::Graveyard,
                },
                kind: ir::ObjectKind::Card,
                filter,
            }),
            count: ir::Expr::Constant(count),
            from: end,
        },
    };
    let top = || selection(ir::SequenceEnd::Top, 1, ir::ObjectFilter::Any, None);
    assert_eq!(
        exile_graveyard_card(&[top()], &destination),
        Some(AdditionalCostSpec::Extension(
            crate::AdditionalCostExtension::ExileTopCardOfYourGraveyard
        ))
    );
    for invalid in [
        selection(ir::SequenceEnd::Bottom, 1, ir::ObjectFilter::Any, None),
        selection(ir::SequenceEnd::Top, 2, ir::ObjectFilter::Any, None),
        selection(ir::SequenceEnd::Top, 1, ir::ObjectFilter::Token, None),
        selection(
            ir::SequenceEnd::Top,
            1,
            ir::ObjectFilter::Any,
            Some(ir::Count::Exactly(ir::Expr::Constant(1))),
        ),
    ] {
        assert!(exile_graveyard_card(&[invalid], &destination).is_none());
    }
}

#[test]
fn top_graveyard_cost_compiles_through_normal_node_path() {
    let source = serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-00000000e811", "name":"Exile Probe", "layout":"normal", "mana_cost":"{1}", "type_line":"Artifact", "oracle_text":"{1}, Exile the top card of your graveyard: You gain 1 life."
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&source, &rules);
    assert_eq!(path, crate::oracle_node::CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    assert_eq!(
        card.abilities[0].spec.additional_costs,
        [AdditionalCostSpec::Extension(
            crate::AdditionalCostExtension::ExileTopCardOfYourGraveyard
        )]
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn activated_controlled_permanent_exile_keeps_the_pool_and_count() {
    use oracle_ir_grammar::model::{ir, mtg_types::CardType};
    let selection = |count, controller| ir::CostObjectSelection {
        choose: Some(ir::Count::Exactly(ir::Expr::Constant(count))),
        objects: ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            kind: ir::ObjectKind::Permanent,
            filter: ir::ObjectFilter::AllOf(vec![
                ir::ObjectFilter::CardType(CardType::Creature),
                ir::ObjectFilter::ControlledBy(controller),
            ]),
        },
    };
    let destination = ir::MovementDestination::Exile {
        visibility: ir::ExileVisibility::FaceUp,
        arrival: ir::ExileArrival::default(),
    };
    let own = || ir::PlayerSet::One(ir::PlayerRef::AbilityController);
    for (count, players, accepted) in [
        (1, own(), true),
        (2, own(), false),
        (1, ir::PlayerSet::All, false),
    ] {
        let part = ir::CostPart::Move {
            selections: vec![selection(count, players)],
            destination: destination.clone(),
        };
        if let ir::CostPart::Move {
            selections,
            destination,
        } = &part
        {
            let actual = super::activation_move(
                &mut crate::oracle_node::context::Lowering::default(),
                &part,
                selections,
                destination,
            );
            if accepted {
                assert_eq!(
                    actual.unwrap(),
                    AdditionalCostSpec::Exile(TargetSpecPredicate::SourceControllerPermanentTypes(
                        vec![PermanentType::Creature]
                    ))
                );
            } else {
                assert!(actual.is_err());
            }
        } else {
            panic!("expected movement cost");
        }
    }
}

#[test]
fn constrained_single_graveyard_cost_compiles_with_token_program() {
    use crate::oracle_node::CompilePath;
    use vizier_rules::{Operation, ProposalKind};
    let source = serde_json::from_value(serde_json::json!({
        "oracle_id":"3165fe8f-52d7-40f7-bb14-8f4300a564e6", "name":"Night Soil", "layout":"normal", "mana_cost":"{2}{G}", "type_line":"Enchantment",
        "oracle_text":"{1}, Exile two creature cards from a single graveyard: Create a 1/1 green Saproling creature token."
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let ability = &card.abilities[0];
    assert!(matches!(ability.spec.additional_costs.as_slice(),
        [AdditionalCostSpec::Extension(crate::AdditionalCostExtension::ExileCardsFromSingleGraveyard { count: 2, permanent_types })] if permanent_types == &[PermanentType::Creature]));
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        Operation::ProposeEvent {
            kind: ProposalKind::CreateToken,
            ..
        }
    )));
    assert_eq!(card.tokens[0].spec.subtypes, ["Saproling"]);
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn constrained_graveyard_cost_rejects_wrong_operands() {
    use oracle_ir_grammar::model::ir;
    let parse = |value| serde_json::from_value::<ir::CostPart>(value).unwrap();
    let good = serde_json::json!({"Constrained":{"constraints":[{"CommonProperty":"Owners"}],"part":{"Move":{"destination":{"Exile":{"arrival":{"counters":[],"states":[]},"visibility":"FaceUp"}},"selections":[{"choose":{"Exactly":{"kind":"Constant","args":2}},"objects":{"kind":"Matching","args":{"filter":{"kind":"OwnedBy","args":{"kind":"All"}},"objects":{"kind":"Zone","args":{"kind":"Card","scope":{"Players":{"players":{"kind":"All"},"zone":"Graveyard"}},"filter":{"kind":"CardType","args":"Creature"}}}}}}]}}}});
    let lower = |value| {
        let part = parse(value);
        if let ir::CostPart::Constrained {
            constraints,
            part: inner,
        } = &part
        {
            super::constrained_graveyard_exile(
                &mut crate::oracle_node::context::Lowering::default(),
                &part,
                constraints,
                inner,
            )
            .is_ok()
        } else {
            false
        }
    };
    assert!(lower(good.clone()));
    for pointer in [
        "/Constrained/constraints/0/CommonProperty",
        "/Constrained/part/Move/selections/0/objects/args/objects/args/scope/Players/zone",
        "/Constrained/part/Move/destination/Exile/visibility",
    ] {
        let mut invalid = good.clone();
        *invalid.pointer_mut(pointer).unwrap() = match pointer {
            "/Constrained/constraints/0/CommonProperty" => serde_json::json!("Controllers"),
            "/Constrained/part/Move/destination/Exile/visibility" => serde_json::json!("FaceDown"),
            _ => serde_json::json!("Hand"),
        };
        assert!(!lower(invalid));
    }
}
