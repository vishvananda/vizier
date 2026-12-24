use crate::{
    AdditionalCostSpec, PermanentType, TargetSpecPredicate, compile_oracle_fixture, default_ruleset,
};

#[test]
fn soul_exchange_exiled_cost_and_post_entry_counter() {
    use crate::oracle_node::CompilePath;
    use vizier_rules::{Operation, ProposalKind, SelectorKind};

    let ruleset = default_ruleset().expect("ruleset");
    let source: crate::CardSource = serde_json::from_str(r#"{"oracle_id":"366ea3b4-5e7e-4693-9f4b-1e549972609e","name":"Soul Exchange","layout":"normal","mana_cost":"{B}{B}","type_line":"Sorcery","oracle_text":"As an additional cost to cast this spell, exile a creature you control.\nReturn target creature card from your graveyard to the battlefield. Put a +2/+2 counter on that creature if the exiled creature was a Thrull."}"#).unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, spell) = compiler.compile_with_path(&source, &ruleset);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let spell = spell.expect("exchange spell");
    let ability = &spell.abilities[0];
    assert!(matches!(ability.spec.additional_costs.as_slice(),
        [AdditionalCostSpec::Exile(TargetSpecPredicate::SourceControllerPermanentTypes(types))]
        if types == &[PermanentType::Creature]));
    assert!(
        matches!(ability.spec.targets.as_slice(), [target] if target.predicate == TargetSpecPredicate::SourceControllerZoneCards {
            zone: crate::AbilityZone::Graveyard, card_types: vec![PermanentType::Creature],
        })
    );
    let operations = &ability.program.operations;
    let movement = operations
        .iter()
        .position(|op| {
            matches!(
                op,
                Operation::ProposeEventWithResult {
                    kind: ProposalKind::ZoneMove,
                    ..
                }
            )
        })
        .expect("committed move");
    let subtype = operations
        .iter()
        .position(|op| {
            matches!(
                op,
                Operation::Select {
                    selector: SelectorKind::ObjectsInSetWithSubtype,
                    ..
                }
            )
        })
        .expect("paid-object subtype");
    let conditional = operations
        .iter()
        .position(|op| matches!(op, Operation::If { .. }))
        .expect("conditional counter");
    assert!(movement < subtype && subtype < conditional);
    if let Operation::If {
        then_operations, ..
    } = &operations[conditional]
    {
        assert!(then_operations.iter().any(
            |op| matches!(op, Operation::Simultaneous { operations, .. }
            if operations.iter().any(|nested| matches!(nested, Operation::ForEach { operations, .. }
                if operations.iter().any(|effect| matches!(effect, Operation::ProposeEvent {
                    kind: ProposalKind::CounterChange, ..
                })))))
        ));
    } else {
        panic!("expected conditional");
    }
    let cards = vec![spell];
    let linked = crate::ruleset_for_cards(&ruleset, &cards).expect("linked ruleset");
    let catalog = crate::build_catalog(cards, &linked).expect("catalog");
    vizier_content_magic::validate_catalog(&catalog, &linked).expect("valid catalog");
    let linked_ability = &catalog.abilities[0];
    let decoded = catalog
        .program(linked_ability.programs.resolution.unwrap())
        .unwrap();
    assert!(decoded.operations.iter().any(|op| matches!(
        op,
        Operation::ProposeEventWithResult {
            kind: ProposalKind::ZoneMove,
            ..
        }
    )));
}

pub(crate) fn assert_night_soil_exiles_two_creature_cards_from_one_graveyard() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000902","name":"Generic Night Soil","layout":"normal","mana_cost":"{2}{G}","type_line":"Enchantment","oracle_text":"{1}, Exile two creature cards from a single graveyard: Create a 1/1 green Saproling creature token."}"#;
    let compiled = compile_oracle_fixture(source, &ruleset).expect("night soil activation");
    let ability = &compiled.abilities[0];
    assert!(matches!(
        ability.spec.additional_costs.as_slice(),
        [AdditionalCostSpec::Extension(crate::AdditionalCostExtension::ExileCardsFromSingleGraveyard {
            count: 2,
            permanent_types,
        })] if permanent_types == &[crate::PermanentType::Creature]
    ));
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        vizier_rules::Operation::ProposeEvent {
            kind: vizier_rules::ProposalKind::CreateToken,
            ..
        }
    )));
    assert_eq!(compiled.tokens[0].spec.name, "Saproling Token");
}

pub(crate) fn assert_night_soil_and_orcish_spy_support() {
    assert_night_soil_exiles_two_creature_cards_from_one_graveyard();
    crate::compiler_library_top_tests::assert_orcish_spy_looks_at_target_library_without_reordering(
    );
}
