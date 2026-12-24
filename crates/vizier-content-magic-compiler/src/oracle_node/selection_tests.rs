//! Search choices retain one bounded set until its move and shuffle.

fn source(name: &str, kind: &str, text: &str) -> crate::CardSource {
    serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000f801", "name": name,
        "layout": "normal", "mana_cost": "", "type_line": kind,
        "oracle_text": text, "keywords": [],
        "power": kind.contains("Creature").then_some("1"),
        "toughness": kind.contains("Creature").then_some("1"),
    }))
    .expect("source")
}

fn assert_entry_trigger(ability: &crate::CompiledAbility) {
    let trigger = ability.spec.trigger.as_ref().unwrap();
    assert_eq!(trigger.event, crate::TriggerEventKind::ZoneChange);
    assert_eq!(trigger.subject, crate::TriggerSubject::Source);
    assert_eq!(trigger.to_zone, Some(crate::AbilityZone::Battlefield));
}

fn assert_reveal_shuffle_top(
    ability: &crate::CompiledAbility,
    predicate: &crate::TargetSpecPredicate,
) {
    use vizier_rules::{ActionKind, Operation, ProposalKind};
    assert_entry_trigger(ability);
    let choice = ability.spec.resolution_object_choice.as_ref().unwrap();
    assert_eq!(
        (choice.minimum, choice.maximum, choice.reveal),
        (0, 1, false)
    );
    assert_eq!(
        choice.source_player,
        crate::TriggerPlayer::AbilityController
    );
    assert_eq!(choice.chooser, crate::TriggerPlayer::AbilityController);
    assert_eq!(&choice.predicate, predicate);
    let operations = &ability.program.operations;
    let reveal = operations
        .iter()
        .position(|op| {
            matches!(
                op,
                Operation::ProposeEvent {
                    kind: ProposalKind::Reveal,
                    ..
                }
            )
        })
        .unwrap();
    let shuffle = operations
        .iter()
        .position(|op| {
            matches!(
                op,
                Operation::ApplyAction {
                    kind: ActionKind::ShuffleLibrary,
                    ..
                }
            )
        })
        .unwrap();
    let reorder = operations
        .iter()
        .position(|op| {
            matches!(
                op,
                Operation::ApplyAction {
                    kind: ActionKind::ReorderLibraryObjects,
                    ..
                }
            )
        })
        .unwrap();
    assert!(reveal < shuffle && shuffle < reorder);
    let Operation::ApplyAction { inputs, .. } = &operations[reorder] else {
        unreachable!()
    };
    let edge = inputs.last().unwrap();
    assert!(operations.iter().any(|op| matches!(op,
        Operation::ConstBool { out, value: false } if out == edge
    )));
}

fn contains_zone_move_with_tapped(operations: &[vizier_rules::Operation], tapped: bool) -> bool {
    use vizier_rules::{Operation, ProposalKind, Register};
    fn moves(ops: &[Operation], tapped: bool, inherited: Option<Register>) -> bool {
        let mut arrival = inherited;
        for op in ops {
            if let Operation::ConstBool { out, value: true } = op {
                arrival = Some(*out);
            } else if let Operation::ProposeEvent {
                kind: ProposalKind::ZoneMove,
                inputs,
            } = op
            {
                if matches!(inputs.as_slice(), [_, _, _] if !tapped)
                    || matches!(inputs.as_slice(), [_, _, _, flag] if tapped && Some(*flag) == arrival)
                {
                    return true;
                }
            } else if let Operation::ForEach { operations, .. }
            | Operation::Simultaneous { operations, .. } = op
                && moves(operations, tapped, arrival)
            {
                return true;
            }
        }
        false
    }
    moves(operations, tapped, None)
}

fn contains_region(
    operations: &[vizier_rules::Operation],
    expected: vizier_rules::RegionKind,
) -> bool {
    use vizier_rules::Operation;
    operations.iter().any(|op| {
        if let Operation::ResolveRegion { kind, .. } = op {
            *kind == expected
        } else if let Operation::ForEach { operations, .. }
        | Operation::Simultaneous { operations, .. } = op
        {
            contains_region(operations, expected)
        } else if let Operation::If {
            then_operations,
            else_operations,
            ..
        } = op
        {
            contains_region(then_operations, expected) || contains_region(else_operations, expected)
        } else {
            false
        }
    })
}

#[test]
fn selected_basic_lands_keep_quantity_filter_and_activation() {
    let source = source(
        "Selection Probe",
        "Land",
        "{T}, Sacrifice this land: Search your library for up to two basic land cards, put them onto the battlefield tapped, then shuffle.",
    );
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, node) = compiler.compile_with_path(&source, &ruleset);
    assert_eq!(path, super::CompilePath::Node);
    let node = node.unwrap();
    assert_eq!(node.abilities.len(), 1);
    let ability = &node.abilities[0];
    let activation = ability.spec.activation.as_ref().unwrap();
    assert!(activation.taps_source);
    assert_eq!(
        activation.source_disposition,
        crate::ActivationSourceDisposition::Sacrifice
    );
    let choice = ability.spec.resolution_object_choice.as_ref().unwrap();
    assert_eq!(
        (choice.minimum, choice.maximum, choice.reveal),
        (0, 2, false)
    );
    assert_eq!(
        choice.source_player,
        crate::TriggerPlayer::AbilityController
    );
    assert_eq!(choice.chooser, crate::TriggerPlayer::AbilityController);
    assert_eq!(
        choice.predicate,
        crate::TargetSpecPredicate::ZoneCards {
            zone: crate::AbilityZone::Library,
            card_types: vec![crate::PermanentType::Land],
            required_supertypes: vec!["Basic".into()],
            required_subtypes: Vec::new(),
        }
    );
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        vizier_rules::Operation::ApplyAction {
            kind: vizier_rules::ActionKind::ShuffleLibrary,
            ..
        }
    )));
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&node)).unwrap();
    let catalog = crate::build_catalog(vec![node], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn selected_subtype_search_is_node_lowered() {
    let source = source(
        "Selection Elf",
        "Creature — Elf",
        "When this creature enters, search your library for a Forest card, put that card onto the battlefield, then shuffle.",
    );
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, node) = compiler.compile_with_path(&source, &ruleset);
    assert_eq!(path, super::CompilePath::Node);
    let node = node.unwrap();
    let ability = &node.abilities[0];
    let trigger = ability.spec.trigger.as_ref().unwrap();
    assert_eq!(trigger.event, crate::TriggerEventKind::ZoneChange);
    assert_eq!(trigger.subject, crate::TriggerSubject::Source);
    assert_eq!(trigger.to_zone, Some(crate::AbilityZone::Battlefield));
    let choice = ability.spec.resolution_object_choice.as_ref().unwrap();
    assert_eq!(
        (choice.minimum, choice.maximum, choice.reveal),
        (0, 1, false)
    );
    assert_eq!(
        choice.predicate,
        crate::TargetSpecPredicate::ZoneCards {
            zone: crate::AbilityZone::Library,
            card_types: Vec::new(),
            required_supertypes: Vec::new(),
            required_subtypes: vec!["Forest".into()],
        }
    );
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        vizier_rules::Operation::ApplyAction {
            kind: vizier_rules::ActionKind::ShuffleLibrary,
            ..
        }
    )));
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&node)).unwrap();
    let catalog = crate::build_catalog(vec![node], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn selected_library_choices_preserve_quantity_filter_and_arrival() {
    use crate::{AbilityZone, PermanentType, TargetSpecPredicate};
    use vizier_rules::{RegionKind, SelectorKind};
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let zone_cards = |types, supertypes, subtypes| TargetSpecPredicate::ZoneCards {
        zone: AbilityZone::Library,
        card_types: types,
        required_supertypes: supertypes,
        required_subtypes: subtypes,
    };
    let expectations = [
        (
            Some(zone_cards(vec![PermanentType::Creature], vec![], vec![])),
            None,
            2,
            RegionKind::Hand,
            true,
            false,
        ),
        (
            Some(zone_cards(
                vec![PermanentType::Land],
                vec!["Basic".into()],
                vec![],
            )),
            None,
            2,
            RegionKind::Battlefield,
            false,
            false,
        ),
        (
            Some(zone_cards(vec![], vec![], vec!["Forest".into()])),
            None,
            1,
            RegionKind::Battlefield,
            false,
            false,
        ),
        (
            None,
            Some(SelectorKind::ObjectsInRegion),
            1,
            RegionKind::Hand,
            true,
            false,
        ),
        (
            Some(
                TargetSpecPredicate::SourceControllerZoneCardsWithAnySubtype {
                    zone: AbilityZone::Library,
                    subtypes: vec!["Forest".into(), "Plains".into()],
                },
            ),
            None,
            1,
            RegionKind::Hand,
            true,
            false,
        ),
        (
            None,
            Some(SelectorKind::ObjectsInSetWithoutSupertype),
            1,
            RegionKind::Graveyard,
            false,
            false,
        ),
        (
            None,
            Some(SelectorKind::ObjectsInRegionWithoutCardType),
            vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            RegionKind::Exile,
            false,
            false,
        ),
        (
            None,
            Some(SelectorKind::ObjectsInSetByManaValue),
            1,
            RegionKind::Battlefield,
            false,
            true,
        ),
        (
            None,
            Some(SelectorKind::ObjectsInRegion),
            vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            RegionKind::Hand,
            false,
            true,
        ),
        (
            None,
            Some(SelectorKind::ObjectsInRegion),
            1,
            RegionKind::Hand,
            false,
            false,
        ),
    ];
    for ((kind, text), (predicate, selector, maximum, destination, revealed, variable)) in [
        (
            "Artifact",
            "{T}: Search your library for up to two creature cards, reveal them, put them into your hand, then shuffle.",
        ),
        (
            "Sorcery",
            "Search your library for up to two basic land cards, put them onto the battlefield tapped, then shuffle.",
        ),
        (
            "Sorcery",
            "Search your library for a Forest card, put it onto the battlefield tapped, then shuffle.",
        ),
        (
            "Sorcery",
            "Search your library for a card, reveal it, put it into your hand, then shuffle.",
        ),
        (
            "Sorcery",
            "Search your library for a Forest or Plains card, reveal it, put it into your hand, then shuffle.",
        ),
        (
            "Sorcery",
            "Search your library for a nonlegendary card, put that card into your graveyard, then shuffle.",
        ),
        (
            "Sorcery",
            "Search your library for any number of nonland cards, exile them, then shuffle.",
        ),
        (
            "Sorcery",
            "Search your library for a creature card with mana value X or less, put it onto the battlefield, then shuffle.",
        ),
        (
            "Sorcery",
            "Search your library for up to X cards, put those cards into your hand, then shuffle.",
        ),
        (
            "Creature — Demon",
            "When this creature enters, search your library for a card, put that card into your hand, then shuffle.",
        ),
    ].into_iter().zip(expectations) {
        let mut card = source("Selection Probe", kind, text);
        if variable {
            card.mana_cost = Some("{X}{G}".to_owned());
        }
        let (path, node) = compiler.compile_with_path(&card, &ruleset);
        assert_eq!(path, super::CompilePath::Node, "{text}");
        let node = node.unwrap_or_else(|why| panic!("{text}: {why:?}"));
        let ability = &node.abilities[0];
        if let Some(predicate) = predicate {
            let choice = ability.spec.resolution_object_choice.as_ref().unwrap();
            assert_eq!((choice.minimum, choice.maximum, choice.reveal), (0, maximum, false), "{text}");
            assert_eq!(choice.predicate, predicate, "{text}");
        } else {
            assert!(ability.spec.resolution_object_choice.is_none(), "{text}");
            assert!(ability.program.operations.iter().any(|op| matches!(op,
                vizier_rules::Operation::ApplyAction { kind: vizier_rules::ActionKind::BindLibrarySelection, item_bound, .. } if *item_bound == maximum
            )), "{text}");
            assert!(ability.program.operations.iter().any(|op| matches!(op,
                vizier_rules::Operation::Select { selector: actual, .. } if Some(*actual) == selector
            )), "{text}");
        }
        assert_eq!(ability.program.required_capabilities.contains(&vizier_rules::Capability::RevealProposal), revealed, "{text}");
        assert!(contains_region(&ability.program.operations, destination), "{text}");
        assert!(ability.program.operations.iter().any(|op| matches!(op,
            vizier_rules::Operation::ApplyAction { kind: vizier_rules::ActionKind::ShuffleLibrary, .. }
        )), "{text}");
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&node)).unwrap();
        let catalog = crate::build_catalog(vec![node], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn nonbasic_land_search_excludes_the_basic_supertype() {
    let text = "{T}: Search your library for a nonbasic land card, put it onto the battlefield, then shuffle.";
    let source = source("Selection Relic", "Artifact", text);
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = grammar.compile_with_path(&source, &crate::default_ruleset().unwrap());
    assert_eq!(path, super::CompilePath::Node);
    let compiled = result.unwrap();
    let program = &compiled.abilities[0].program;
    assert!(program.operations.windows(2).any(|ops| matches!(ops, [
        vizier_rules::Operation::ConstInt {out, value},
        vizier_rules::Operation::Select {selector: vizier_rules::SelectorKind::ObjectsInSetWithoutSupertype, inputs, ..},
    ] if *value == crate::Supertype::Basic.runtime_tag() && inputs.get(1) == Some(out))));
}

#[test]
fn single_land_activated_search_binds_its_choice() {
    let source = source(
        "Selection Land",
        "Land",
        "{T}, Sacrifice this land: Search your library for a basic land card, put it onto the battlefield tapped, then shuffle.",
    );
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &ruleset);
    assert_eq!(path, super::CompilePath::Node);
    let node = result.unwrap();
    let ability = &node.abilities[0];
    let choice = ability.spec.resolution_object_choice.as_ref().unwrap();
    assert_eq!(
        (choice.minimum, choice.maximum, choice.reveal),
        (0, 1, false)
    );
    assert_eq!(
        choice.predicate,
        crate::TargetSpecPredicate::ZoneCards {
            zone: crate::AbilityZone::Library,
            card_types: vec![crate::PermanentType::Land],
            required_supertypes: vec!["Basic".into()],
            required_subtypes: Vec::new(),
        }
    );
    assert_eq!(
        ability.spec.activation.as_ref().unwrap().source_disposition,
        crate::ActivationSourceDisposition::Sacrifice
    );
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&node)).unwrap();
    let catalog = crate::build_catalog(vec![node], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let ability = &catalog.abilities[0];
    let program = catalog
        .program(ability.programs.resolution.unwrap())
        .unwrap();
    // The choice is supplied at resolution. The program must check the
    // selected incarnation in its original library before moving it.
    assert!(program.operations.iter().any(|op| matches!(op,
        vizier_rules::Operation::Simultaneous{operations,..} if matches!(operations.as_slice(),
            [vizier_rules::Operation::ForEach{operations,..}] if matches!(operations.as_slice(),[
                vizier_rules::Operation::Query{kind:vizier_rules::QueryKind::ObjectInRegion,out,..},
                vizier_rules::Operation::If{condition,else_operations,..}
            ] if condition==out && else_operations.is_empty())))));
    assert!(program.operations.iter().any(|op| matches!(
        op,
        vizier_rules::Operation::ApplyAction {
            kind: vizier_rules::ActionKind::ShuffleLibrary,
            ..
        }
    )));
}

#[test]
fn an_effect_can_precede_a_library_choice() {
    let text = "{T}: Draw a card, then search your library for up to two basic land cards, put them onto the battlefield tapped, then shuffle.";
    let audited = super::tests::audit("Artifact", text);
    assert!(
        audited.iter().all(super::AbilityAudit::admitted),
        "{audited:?}"
    );
}

#[test]
fn hand_zone_typecycling_keeps_the_single_object_search_contract() {
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    for (label, keyword, types, supertypes, subtypes) in [
        (
            "Plains",
            "Plainscycling",
            vec![],
            vec![],
            vec!["Plains".into()],
        ),
        (
            "Basic land",
            "Basic landcycling",
            vec![crate::PermanentType::Land],
            vec!["Basic".into()],
            vec![],
        ),
    ] {
        let text = format!("{label}cycling {{2}}");
        let mut card = source("Typecycler", "Creature — Wizard", &text);
        card.keywords = vec![keyword.to_owned(), "Typecycling".to_owned()];
        let (path, node) = compiler.compile_with_path(&card, &ruleset);
        assert_eq!(path, super::CompilePath::Node, "{text}");
        let node = node.unwrap();
        let ability = &node.abilities[0];
        assert_eq!(ability.spec.active_zones, [crate::AbilityZone::Hand]);
        let activation = ability.spec.activation.as_ref().unwrap();
        assert_eq!(
            activation.source_disposition,
            crate::ActivationSourceDisposition::Cycle
        );
        assert!(activation.mana_cost.is_some());
        let choice = ability.spec.resolution_object_choice.as_ref().unwrap();
        assert_eq!(
            (choice.minimum, choice.maximum, choice.reveal),
            (0, 1, true)
        );
        assert_eq!(
            choice.predicate,
            crate::TargetSpecPredicate::ZoneCards {
                zone: crate::AbilityZone::Library,
                card_types: types,
                required_supertypes: supertypes,
                required_subtypes: subtypes,
            }
        );
        assert!(ability.program.operations.iter().any(|op| matches!(
            op,
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::SearchRegion,
                ..
            }
        )));
        assert!(ability.program.operations.iter().any(|op| matches!(
            op,
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::ShuffleLibrary,
                ..
            }
        )));
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&node)).unwrap();
        let catalog = crate::build_catalog(vec![node], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn basic_subtype_alternatives_keep_the_instruction_choice() {
    let source = source(
        "Panorama Probe",
        "Land",
        "{1}, {T}, Sacrifice this land: Search your library for a basic Forest, Plains, or Island card, put it onto the battlefield tapped, then shuffle.",
    );
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, node) = compiler.compile_with_path(&source, &ruleset);
    assert_eq!(
        path,
        super::CompilePath::Node,
        "{:?}",
        super::tests::audit("Land", source.oracle_text.as_deref().unwrap())
    );
    let node = node.unwrap();
    let ability = &node.abilities[0];
    let activation = ability.spec.activation.as_ref().unwrap();
    assert!(activation.taps_source);
    assert_eq!(
        activation.source_disposition,
        crate::ActivationSourceDisposition::Sacrifice
    );
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        vizier_rules::Operation::Select {
            selector: vizier_rules::SelectorKind::ObjectsInSetWithSupertype,
            ..
        }
    )));
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        vizier_rules::Operation::Select {
            selector: vizier_rules::SelectorKind::ObjectsInSetWithAnySubtype,
            ..
        }
    )));
    assert!(ability.program.operations.iter().any(|op| matches!(op,
        vizier_rules::Operation::ConstSubtype { value, .. } if value == "Forest"
    )));
    assert!(ability.program.operations.iter().any(|op| matches!(op,
        vizier_rules::Operation::ConstSubtype { value, .. } if value == "Plains"
    )));
    assert!(ability.program.operations.iter().any(|op| matches!(op,
        vizier_rules::Operation::ConstSubtype { value, .. } if value == "Island"
    )));
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        vizier_rules::Operation::ApplyAction {
            kind: vizier_rules::ActionKind::BindLibrarySelection,
            item_bound: 1,
            ..
        }
    )));
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        vizier_rules::Operation::ApplyAction {
            kind: vizier_rules::ActionKind::ShuffleLibrary,
            ..
        }
    )));
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&node)).unwrap();
    let catalog = crate::build_catalog(vec![node], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn optional_mana_value_search_keeps_instruction_and_trigger() {
    use vizier_rules::IntegerComparison::{Equal, GreaterThanOrEqual, LessThanOrEqual};
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    for (quality, card_mask, any, comparisons) in [
        (
            "an artifact card with mana value 3",
            crate::PermanentType::Artifact.runtime_bit(),
            false,
            vec![(Equal, 3)],
        ),
        (
            "an artifact card with mana value 6 or greater",
            crate::PermanentType::Artifact.runtime_bit(),
            false,
            vec![(GreaterThanOrEqual, 6)],
        ),
        (
            "an instant or sorcery card with mana value 2 or less",
            vizier_content_magic::RegionCardType::Instant.runtime_bit()
                | vizier_content_magic::RegionCardType::Sorcery.runtime_bit(),
            false,
            vec![(LessThanOrEqual, 2)],
        ),
        (
            "an artifact card with mana value 4 or 5",
            crate::PermanentType::Artifact.runtime_bit(),
            true,
            vec![(Equal, 4), (Equal, 5)],
        ),
    ] {
        let text = format!(
            "When this creature enters, you may search your library for {quality}, reveal it, put it into your hand, then shuffle."
        );
        let source = source("Search Mage", "Creature — Human Wizard", &text);
        let (path, node) = compiler.compile_with_path(&source, &ruleset);
        assert_eq!(
            path,
            super::CompilePath::Node,
            "{quality}: {:?}",
            super::tests::audit("Creature — Human Wizard", &text)
        );
        let node = node.unwrap();
        let ability = &node.abilities[0];
        assert_entry_trigger(ability);
        let ops = &ability.program.operations;
        let type_inputs = ops
            .iter()
            .find_map(|op| {
                if let vizier_rules::Operation::Select {
                    selector: vizier_rules::SelectorKind::ObjectsInRegionByCardType,
                    inputs,
                    ..
                } = op
                {
                    Some(inputs)
                } else {
                    None
                }
            })
            .unwrap();
        assert!(ops.iter().any(|op| matches!(op, vizier_rules::Operation::ConstInt { out, value } if *out == type_inputs[1] && *value == i64::from(card_mask))));
        let inputs = ops
            .iter()
            .find_map(|op| {
                if let vizier_rules::Operation::Select {
                    selector: vizier_rules::SelectorKind::ObjectsInSetByManaValue,
                    inputs,
                    ..
                } = op
                {
                    Some(inputs)
                } else {
                    None
                }
            })
            .unwrap();
        assert_eq!(inputs.len(), 2 + 2 * comparisons.len());
        assert!(ops.iter().any(|op| matches!(op, vizier_rules::Operation::ConstBool { out, value } if *out == inputs[1] && *value == any)));
        for (index, (comparison, bound)) in comparisons.iter().enumerate() {
            assert!(ops.iter().any(|op| matches!(op, vizier_rules::Operation::ConstInt { out, value } if *out == inputs[2 + index * 2] && *value == i64::from(comparison.tag()))));
            assert!(ops.iter().any(|op| matches!(op, vizier_rules::Operation::ConstInt { out, value } if *out == inputs[3 + index * 2] && *value == *bound)));
        }
        assert!(ops.iter().any(|op| matches!(
            op,
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::BindLibrarySelection,
                item_bound: 1,
                ..
            }
        )));
        assert!(ops.iter().any(|op| matches!(
            op,
            vizier_rules::Operation::ProposeEvent {
                kind: vizier_rules::ProposalKind::Reveal,
                ..
            }
        )));
        assert!(ops.iter().any(|op| matches!(
            op,
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::ShuffleLibrary,
                ..
            }
        )));
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&node)).unwrap();
        let catalog = crate::build_catalog(vec![node], &linked).unwrap();
        assert!(
            catalog.abilities[0]
                .traits
                .contains(&crate::AbilityTrait::OptionalResolution),
            "{quality}"
        );
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn optional_search_qualities_compose_without_changing_the_choice() {
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    for (quality, card_type, named, nonlegendary, subtype, mana) in [
        ("a card named Ornithopter", None, true, false, None, None),
        (
            "an artifact card named Ornithopter",
            Some(crate::PermanentType::Artifact),
            true,
            false,
            None,
            None,
        ),
        (
            "a nonlegendary artifact card with mana value 3",
            Some(crate::PermanentType::Artifact),
            false,
            true,
            None,
            Some(3),
        ),
        (
            "an Equipment card with mana value 2",
            None,
            false,
            false,
            Some("Equipment"),
            Some(2),
        ),
    ] {
        let text = format!(
            "When this creature enters, you may search your library for {quality}, reveal it, put it into your hand, then shuffle."
        );
        let source = source("Composition Probe", "Creature — Human Wizard", &text);
        let (path, node) = compiler.compile_with_path(&source, &ruleset);
        assert_eq!(
            path,
            super::CompilePath::Node,
            "{quality}: {:?}",
            super::tests::audit("Creature — Human Wizard", &text)
        );
        let node = node.unwrap();
        let ability = &node.abilities[0];
        assert_entry_trigger(ability);
        let ops = &ability.program.operations;
        if let Some(card_type) = card_type {
            let inputs = ops
                .iter()
                .find_map(|op| {
                    if let vizier_rules::Operation::Select {
                        selector: vizier_rules::SelectorKind::ObjectsInRegionByCardType,
                        inputs,
                        ..
                    } = op
                    {
                        Some(inputs)
                    } else {
                        None
                    }
                })
                .unwrap();
            assert!(ops.iter().any(|op| matches!(op, vizier_rules::Operation::ConstInt { out, value } if *out == inputs[1] && *value == i64::from(card_type.runtime_bit()))));
        }
        if named {
            let inputs = ops
                .iter()
                .find_map(|op| {
                    if let vizier_rules::Operation::Select {
                        selector: vizier_rules::SelectorKind::ObjectsInSetByCardNames,
                        inputs,
                        ..
                    } = op
                    {
                        Some(inputs)
                    } else {
                        None
                    }
                })
                .unwrap();
            let hash = vizier_content_magic::semantic_descriptor_hash(
                vizier_rules::SemanticNamespace::CardName,
                "Ornithopter",
            );
            for (register, word) in inputs[2..].iter().zip(hash.0.as_chunks::<8>().0) {
                assert!(ops.iter().any(|op| matches!(op, vizier_rules::Operation::ConstInt { out, value } if out == register && *value == i64::from_le_bytes(*word))));
            }
            assert_eq!(inputs.len(), 2 + vizier_rules::CARD_NAME_HASH_WORDS);
        }
        if nonlegendary {
            assert!(ops.windows(2).any(|pair| matches!(pair, [
                vizier_rules::Operation::ConstInt { out, value },
                vizier_rules::Operation::Select { selector: vizier_rules::SelectorKind::ObjectsInSetWithoutSupertype, inputs, .. },
            ] if *value == crate::Supertype::Legendary.runtime_tag() && inputs.get(1) == Some(out))));
        }
        if let Some(subtype) = subtype {
            assert!(ops.iter().any(|op| matches!(op, vizier_rules::Operation::ConstSubtype { value, .. } if value == subtype)));
            assert!(ops.iter().any(|op| matches!(
                op,
                vizier_rules::Operation::Select {
                    selector: vizier_rules::SelectorKind::ObjectsInSetWithSubtype,
                    ..
                }
            )));
        }
        if let Some(mana) = mana {
            let inputs = ops
                .iter()
                .find_map(|op| {
                    if let vizier_rules::Operation::Select {
                        selector: vizier_rules::SelectorKind::ObjectsInSetByManaValue,
                        inputs,
                        ..
                    } = op
                    {
                        Some(inputs)
                    } else {
                        None
                    }
                })
                .unwrap();
            assert_eq!(inputs.len(), 4);
            assert!(ops.iter().any(|op| matches!(op, vizier_rules::Operation::ConstInt { out, value } if *out == inputs[2] && *value == i64::from(vizier_rules::IntegerComparison::Equal.tag()))));
            assert!(ops.iter().any(|op| matches!(op, vizier_rules::Operation::ConstInt { out, value } if *out == inputs[3] && *value == mana)));
        }
        assert!(ops.iter().any(|op| matches!(
            op,
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::BindLibrarySelection,
                item_bound: 1,
                ..
            }
        )));
        assert!(ops.iter().any(|op| matches!(
            op,
            vizier_rules::Operation::ProposeEvent {
                kind: vizier_rules::ProposalKind::Reveal,
                ..
            }
        )));
        assert!(ops.iter().any(|op| matches!(
            op,
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::ShuffleLibrary,
                ..
            }
        )));
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&node)).unwrap();
        let catalog = crate::build_catalog(vec![node], &linked).unwrap();
        assert!(
            catalog.abilities[0]
                .traits
                .contains(&crate::AbilityTrait::OptionalResolution)
        );
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn optional_search_reveal_shuffle_top_preserves_order_and_choice() {
    let text = "When this creature enters, you may search your library for an Elf card, reveal it, then shuffle and put that card on top.";
    let source = source("Top Searcher", "Creature — Elf", text);
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, node) = compiler.compile_with_path(&source, &ruleset);
    assert_eq!(path, super::CompilePath::Node);
    let node = node.unwrap();
    assert_reveal_shuffle_top(
        &node.abilities[0],
        &crate::TargetSpecPredicate::ZoneCards {
            zone: crate::AbilityZone::Library,
            card_types: Vec::new(),
            required_supertypes: Vec::new(),
            required_subtypes: vec!["Elf".into()],
        },
    );
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&node)).unwrap();
    let catalog = crate::build_catalog(vec![node], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn nonoptional_basic_land_union_retains_the_decision() {
    let text = "When this artifact enters, search your library for a basic Island, Mountain, or Plains card, reveal it, put it into your hand, then shuffle.";
    let source = source("Monument Probe", "Artifact", text);
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, node) = compiler.compile_with_path(&source, &ruleset);
    assert_eq!(
        path,
        super::CompilePath::Node,
        "{:?}",
        super::tests::audit("Artifact", text)
    );
    let node = node.unwrap();
    let ability = &node.abilities[0];
    assert_entry_trigger(ability);
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        vizier_rules::Operation::Select {
            selector: vizier_rules::SelectorKind::ObjectsInSetWithSupertype,
            ..
        }
    )));
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        vizier_rules::Operation::Select {
            selector: vizier_rules::SelectorKind::ObjectsInSetWithAnySubtype,
            ..
        }
    )));
    assert!(ability.program.operations.iter().any(|op| matches!(op,
        vizier_rules::Operation::ConstSubtype { value, .. } if value == "Island"
    )));
    assert!(ability.program.operations.iter().any(|op| matches!(op,
        vizier_rules::Operation::ConstSubtype { value, .. } if value == "Mountain"
    )));
    assert!(ability.program.operations.iter().any(|op| matches!(op,
        vizier_rules::Operation::ConstSubtype { value, .. } if value == "Plains"
    )));
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        vizier_rules::Operation::ApplyAction {
            kind: vizier_rules::ActionKind::BindLibrarySelection,
            item_bound: 1,
            ..
        }
    )));
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        vizier_rules::Operation::ApplyAction {
            kind: vizier_rules::ActionKind::ShuffleLibrary,
            ..
        }
    )));
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&node)).unwrap();
    let catalog = crate::build_catalog(vec![node], &linked).unwrap();
    assert!(
        !catalog.abilities[0]
            .traits
            .contains(&crate::AbilityTrait::OptionalResolution)
    );
}

#[test]
fn optional_entry_basic_land_to_battlefield_keeps_choice_and_arrival() {
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    for (arrival, tapped) in [("tapped", true), ("", false)] {
        let space = if arrival.is_empty() { "" } else { " " };
        let text = format!(
            "When this creature enters, you may search your library for a basic land card, put it onto the battlefield{space}{arrival}, then shuffle."
        );
        let source = source("Land Searcher", "Creature — Elf", &text);
        let (path, node) = compiler.compile_with_path(&source, &ruleset);
        assert_eq!(
            path,
            super::CompilePath::Node,
            "{text}: {:?}",
            super::tests::audit("Creature — Elf", &text)
        );
        let node = node.unwrap();
        let ability = &node.abilities[0];
        assert_entry_trigger(ability);
        let choice = ability.spec.resolution_object_choice.as_ref().unwrap();
        assert_eq!(
            (choice.minimum, choice.maximum, choice.reveal),
            (0, 1, false)
        );
        assert_eq!(
            choice.predicate,
            crate::TargetSpecPredicate::ZoneCards {
                zone: crate::AbilityZone::Library,
                card_types: vec![crate::PermanentType::Land],
                required_supertypes: vec!["Basic".into()],
                required_subtypes: Vec::new(),
            }
        );
        assert!(contains_region(
            &ability.program.operations,
            vizier_rules::RegionKind::Battlefield
        ));
        assert!(contains_zone_move_with_tapped(
            &ability.program.operations,
            tapped
        ));
        assert!(ability.program.operations.iter().any(|op| matches!(
            op,
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::ShuffleLibrary,
                ..
            }
        )));
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&node)).unwrap();
        let catalog = crate::build_catalog(vec![node], &linked).unwrap();
        assert!(
            catalog.abilities[0]
                .traits
                .contains(&crate::AbilityTrait::OptionalResolution)
        );
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn optional_entry_searches_keep_registered_subtype_choices() {
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    for (quality, subtype) in [
        ("an Aura card", "Aura"),
        ("an Equipment card", "Equipment"),
        ("a Forest card", "Forest"),
    ] {
        let text = format!(
            "When this creature enters, you may search your library for {quality}, reveal it, put it into your hand, then shuffle."
        );
        let source = source("Subtype Searcher", "Creature — Elf", &text);
        let (path, node) = compiler.compile_with_path(&source, &ruleset);
        assert_eq!(
            path,
            super::CompilePath::Node,
            "{text}: {:?}",
            super::tests::audit("Creature — Elf", &text)
        );
        let node = node.unwrap();
        let ability = &node.abilities[0];
        assert_entry_trigger(ability);
        let choice = ability.spec.resolution_object_choice.as_ref().unwrap();
        assert_eq!(
            (choice.minimum, choice.maximum, choice.reveal),
            (0, 1, false)
        );
        assert_eq!(
            choice.predicate,
            crate::TargetSpecPredicate::ZoneCards {
                zone: crate::AbilityZone::Library,
                card_types: Vec::new(),
                required_supertypes: Vec::new(),
                required_subtypes: vec![subtype.to_owned()],
            }
        );
        assert!(ability.program.operations.iter().any(|op| matches!(
            op,
            vizier_rules::Operation::ProposeEvent {
                kind: vizier_rules::ProposalKind::Reveal,
                ..
            }
        )));
        assert!(ability.program.operations.iter().any(|op| matches!(
            op,
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::ShuffleLibrary,
                ..
            }
        )));
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&node)).unwrap();
        let catalog = crate::build_catalog(vec![node], &linked).unwrap();
        assert!(
            catalog.abilities[0]
                .traits
                .contains(&crate::AbilityTrait::OptionalResolution)
        );
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn optional_basic_land_search_reveal_shuffle_top_keeps_choice_and_order() {
    let text = "When this creature enters, you may search your library for a basic land card, reveal it, then shuffle and put that card on top.";
    let source = source("Top Land Searcher", "Creature — Insect", text);
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, node) = compiler.compile_with_path(&source, &ruleset);
    assert_eq!(
        path,
        super::CompilePath::Node,
        "{:?}",
        super::tests::audit("Creature — Insect", text)
    );
    let node = node.unwrap();
    assert_reveal_shuffle_top(
        &node.abilities[0],
        &crate::TargetSpecPredicate::ZoneCards {
            zone: crate::AbilityZone::Library,
            card_types: vec![crate::PermanentType::Land],
            required_supertypes: vec!["Basic".into()],
            required_subtypes: Vec::new(),
        },
    );
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&node)).unwrap();
    let catalog = crate::build_catalog(vec![node], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn observed_library_choices_keep_selection_and_remainder_separate() {
    use vizier_rules::{ActionKind, Capability, Operation, SelectorKind};
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    for (kind, text, should_order, triggered) in [
        (
            "Sorcery",
            "Look at the top two cards of your library. Put one of them into your hand and the other on the bottom of your library.",
            true,
            false,
        ),
        (
            "Creature — Spirit",
            "When this creature enters, look at the top two cards of your library. Put one of them into your hand and the other into your graveyard.",
            true,
            true,
        ),
        (
            "Sorcery",
            "Look at the top five cards of your library. Put two of them into your hand and the rest on the bottom of your library in any order.",
            true,
            false,
        ),
        (
            "Instant",
            "Look at the top six cards of your library. Put up to two creature cards with mana value 3 or less from among them onto the battlefield. Put the rest on the bottom of your library in any order.",
            true,
            false,
        ),
        (
            "Sorcery",
            "Look at the top card of target player's library. You may put that card into their graveyard.",
            false,
            false,
        ),
        (
            "Creature — Rogue",
            "When this creature enters, look at the top card of target player's library. You may put that card into their graveyard.",
            false,
            true,
        ),
    ] {
        let card = source("Inspection Probe", kind, text);
        let (path, node) = compiler.compile_with_path(&card, &ruleset);
        assert_eq!(path, super::CompilePath::Node, "{text}");
        let node = node.unwrap_or_else(|why| panic!("{text}: {why:?}"));
        let ability = &node.abilities[0];
        if ability.spec.resolution_object_choice.is_some() {
            assert!(
                ability
                    .program
                    .required_capabilities
                    .contains(&Capability::CoreAction(
                        ActionKind::InspectedLibraryCardToHand
                    ))
            );
        } else {
            assert!(
                ability
                    .program
                    .required_capabilities
                    .contains(&Capability::CoreAction(ActionKind::InspectLibraryTop))
            );
            let operations = &ability.program.operations;
            assert_eq!(
                operations
                    .iter()
                    .filter(|op| matches!(
                        op,
                        Operation::ApplyAction {
                            kind: ActionKind::BindLibrarySelection,
                            ..
                        }
                    ))
                    .count(),
                if should_order { 2 } else { 1 },
                "{text}"
            );
            assert_eq!(
                operations.iter().any(|op| matches!(
                    op,
                    Operation::Select {
                        selector: SelectorKind::ObjectsInSetInRegion,
                        ..
                    }
                )),
                should_order
            );
        }
        if should_order {
            assert!(ability.spec.targets.is_empty(), "{text}");
        } else {
            assert_eq!(ability.spec.targets.len(), 1, "{text}");
            assert_eq!(
                ability.spec.targets[0].predicate,
                crate::TargetSpecPredicate::Player
            );
        }
        if triggered {
            let trigger = ability.spec.trigger.as_ref().unwrap();
            assert_eq!(trigger.event, crate::TriggerEventKind::ZoneChange);
            assert_eq!(trigger.subject, crate::TriggerSubject::Source);
            assert_eq!(trigger.to_zone, Some(crate::AbilityZone::Battlefield));
        } else {
            assert!(ability.spec.trigger.is_none());
        }
        let rules = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&node)).unwrap();
        let catalog = crate::build_catalog(vec![node], &rules).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &rules).unwrap();
    }
}

#[test]
fn library_owner_searcher_and_destination_player_bind_independently() {
    use vizier_rules::{ActionKind, Operation, QueryKind, ValueType};
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    for (kind, text, target_chooses, predicate) in [
        (
            "Sorcery",
            "Search target player's library for a card and exile it. Then that player shuffles.",
            false,
            crate::TargetSpecPredicate::Player,
        ),
        (
            "Sorcery",
            "Search target opponent's library for a creature card and put that card onto the battlefield under your control. Then that player shuffles.",
            false,
            crate::TargetSpecPredicate::OpponentPlayer,
        ),
        (
            "Creature — Elemental",
            "{1}{G}, Remove a +1/+1 counter from this creature: Target player searches their library for a basic land card, puts it onto the battlefield tapped, then shuffles.",
            true,
            crate::TargetSpecPredicate::Player,
        ),
    ] {
        let card = source("Search Probe", kind, text);
        let (path, node) = compiler.compile_with_path(&card, &ruleset);
        assert_eq!(path, super::CompilePath::Node, "{text}");
        let node = node.unwrap_or_else(|why| panic!("{text}: {why:?}"));
        let ability = &node.abilities[0];
        let [target, controller] = ability.program.parameters.as_slice() else {
            panic!("player and controller")
        };
        assert_eq!(target.value_type, ValueType::Target);
        let [
            Operation::ValidateTarget {
                target: validated,
                target_spec: 1,
            },
            Operation::Query {
                out: player,
                kind: QueryKind::TargetController,
                inputs,
            },
            ..,
        ] = ability.program.operations.as_slice()
        else {
            panic!("validated target")
        };
        assert_eq!(target, validated);
        assert_eq!(inputs, &[*validated]);
        for op in &ability.program.operations {
            if let Operation::ApplyAction {
                kind: ActionKind::BindLibrarySelection,
                inputs,
                ..
            } = op
            {
                assert!(inputs.contains(player));
                assert_eq!(inputs.contains(controller), !target_chooses);
            }
            if let Operation::ApplyAction {
                kind: ActionKind::ShuffleLibrary,
                inputs,
                ..
            } = op
            {
                assert_eq!(inputs, &[*player]);
            }
        }
        assert_eq!(ability.spec.targets.len(), 1);
        assert_eq!(ability.spec.targets[0].predicate, predicate);
        let rules = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&node)).unwrap();
        let catalog = crate::build_catalog(vec![node], &rules).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &rules).unwrap();
    }
}

#[test]
fn bound_search_permanent_and_any_number_graveyard() {
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    for (kind, text) in [
        (
            "Artifact",
            "{8}, {T}: Search your library for a permanent card, put it onto the battlefield, then shuffle.",
        ),
        (
            "Creature — Spirit",
            "When this creature enters, you may search your library for any number of Spirit cards, put them into your graveyard, then shuffle.",
        ),
    ] {
        let card = source("Search Probe", kind, text);
        let (path, compiled) = grammar.compile_with_path(&card, &rules);
        assert_eq!(
            path,
            super::CompilePath::Node,
            "{:?}",
            super::tests::audit(kind, text)
        );
        let compiled = compiled.unwrap();
        let program = &compiled.abilities[0].program;
        assert!(program.operations.iter().any(|op| matches!(
            op,
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::BindLibrarySelection,
                ..
            }
        )));
        assert!(program.operations.iter().any(|op| matches!(
            op,
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::ShuffleLibrary,
                ..
            }
        )));
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
        let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        if kind.starts_with("Creature") {
            assert!(
                catalog.abilities[0]
                    .traits
                    .contains(&crate::AbilityTrait::OptionalResolution)
            );
        } else {
            assert!(
                !catalog.abilities[0]
                    .traits
                    .contains(&crate::AbilityTrait::OptionalResolution)
            );
        }
    }
}

#[test]
fn bound_search_refuses_mismatched_selection_and_shuffle_owner() {
    use oracle_ir_grammar::model::ir;
    let program: ir::Program = serde_json::from_value(serde_json::json!({"instructions": [
        {"kind":"Effect","args":{"result":0,"operation":{"kind":"Search","args":{
            "searcher":{"kind":"AbilityController"},"library_owner":{"kind":"AbilityController"},
            "top":null,"choices":[{"constraints":[],"count":{"UpTo":{"kind":"Constant","args":1}},
                "filter":{"kind":"CardType","args":"Artifact"}}],"also":[],"either":false,"outside":false}}}},
        {"kind":"Effect","args":{"result":u32::MAX,"operation":{"kind":"Move","args":{
            "objects":{"kind":"Selected","args":0},"destination":{"Battlefield":{"controller":{"Player":{"kind":"AbilityController"}},"arrival":{"controller":null,"counters":[],"states":[],"tapped":false}}},"qualifiers":[]}}}},
        {"kind":"Effect","args":{"result":u32::MAX-1,"operation":{"kind":"Shuffle","args":{"players":{"kind":"One","args":{"kind":"AbilityController"}},"excluding":null}}}}
    ]})).unwrap();
    let lowered = |changed: &ir::Program| {
        let mut scope = super::bindings::Scope {
            resolution: super::bindings::Resolution::Activated,
            ..Default::default()
        };
        super::body::lower_program(
            &mut super::context::Lowering::default(),
            &mut scope,
            changed,
        )
        .map(|()| scope.emitter.finish(vizier_rules::ProgramKind::Resolution))
    };
    // The owner of the changed instruction refuses it.
    let mut changed = program.clone();
    if let ir::Instruction::Effect {
        operation: ir::Operation::Move { objects, .. },
        ..
    } = &mut changed.instructions[1]
    {
        *objects = ir::ObjectSet::Selected(ir::ResultId(7));
    } else {
        panic!("move expected");
    }
    assert!(lowered(&changed).is_err());
    // A shuffle can name a found card to leave out (rule 701.24c).
    let mut changed = program.clone();
    if let ir::Instruction::Effect {
        operation: ir::Operation::Shuffle { excluding, .. },
        ..
    } = &mut changed.instructions[2]
    {
        *excluding = Some(ir::ObjectSet::Selected(ir::ResultId(0)));
    } else {
        panic!("shuffle expected");
    }
    let found = lowered(&changed).unwrap();
    assert!(found.operations.iter().any(|operation| matches!(
        operation,
        vizier_rules::Operation::ApplyAction {
            kind: vizier_rules::ActionKind::ShuffleLibrary,
            inputs,
            ..
        } if inputs.len() == 2
    )));
}
