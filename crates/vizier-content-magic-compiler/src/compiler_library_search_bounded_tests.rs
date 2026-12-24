use crate::{
    ReminderPolicy, RulesTextRenderer, TargetSpecPredicate, compile_oracle_fixture, default_ruleset,
};

fn source(subject: &str, limit: u32, cost: &str) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000c142",
        "name": "Generic Recruiter", "layout": "normal", "mana_cost": "{2}{B}",
        "type_line": "Creature — Human", "power": "2", "toughness": "2",
        "oracle_text": format!("{cost}: Search your library for a {subject} card with mana value {limit} or less, put it onto the battlefield, then shuffle.")
    }).to_string()
}

#[test]
fn printed_unbounded_subtype_recruitment_keeps_permanent_card_type_gate() {
    use vizier_content_magic::RegionCardType;
    use vizier_rules::{ActionKind, Operation, SelectorKind};

    let base = default_ruleset().unwrap();
    for (name, id, mana_cost, type_line, article, subtype) in [
        (
            "Moggcatcher",
            "4845dc21-7534-4896-b298-4d44cd7a3b27",
            "{2}{R}{R}",
            "Creature — Human Mercenary",
            "a",
            "Goblin",
        ),
        (
            "Skyshroud Poacher",
            "4f5921c1-b932-4d6b-bb8e-01992578abdc",
            "{2}{G}{G}",
            "Creature — Human Rebel",
            "an",
            "Elf",
        ),
    ] {
        let oracle_text = format!(
            "{{3}}, {{T}}: Search your library for {article} {subtype} permanent card, put it onto the battlefield, then shuffle."
        );
        let source = serde_json::json!({
            "oracle_id": id, "name": name, "layout": "normal", "mana_cost": mana_cost,
            "type_line": type_line, "power": "2", "toughness": "2", "oracle_text": oracle_text,
        })
        .to_string();
        let compiled = compile_oracle_fixture(&source, &base).unwrap();
        let [ability] = compiled.abilities.as_slice() else {
            panic!("{name}: expected one ability");
        };
        assert!(ability.spec.activation.as_ref().unwrap().taps_source);
        let [
            Operation::ResolveRegion {
                out: library,
                kind: vizier_rules::RegionKind::Library,
                ..
            },
            Operation::ConstInt { out: mask, value },
            Operation::Select {
                out: cards,
                selector: SelectorKind::ObjectsInRegionByCardType,
                inputs: types,
                ..
            },
            Operation::ConstSubtype {
                out: kind,
                value: name,
            },
            Operation::Select {
                out: candidates,
                selector: SelectorKind::ObjectsInSetWithSubtype,
                inputs: subtypes,
                ..
            },
            Operation::ConstInt {
                out: count,
                value: 1,
            },
            Operation::ApplyAction {
                kind: ActionKind::BindLibrarySelection,
                inputs,
                item_bound: 1,
                ..
            },
            Operation::LoadCapture {
                out: chosen,
                capture_tag: vizier_rules::SELECTED_OBJECTS_CAPTURE,
            },
            Operation::Simultaneous { operations, .. },
            Operation::ApplyAction {
                kind: ActionKind::ShuffleLibrary,
                ..
            },
            Operation::Return,
        ] = ability.program.operations.as_slice()
        else {
            panic!("expected a typed library selection followed by a move and shuffle");
        };
        assert_eq!(*value, i64::from(RegionCardType::PERMANENT_MASK));
        assert_eq!(types, &[*library, *mask]);
        assert_eq!(name, subtype);
        assert_eq!(subtypes, &[*cards, *kind]);
        let player = ability.program.parameters[0];
        assert_eq!(inputs, &[player, *candidates, *count]);
        assert!(matches!(operations.as_slice(), [
            Operation::ResolveRegion { out, kind: vizier_rules::RegionKind::Battlefield, .. },
            Operation::ForEach { collection, operations: body, maximum: 1, .. },
        ] if collection == chosen && matches!(body.as_slice(), [
            Operation::AsTarget { out: target, .. },
            Operation::ProposeEvent { kind: vizier_rules::ProposalKind::ZoneMove, inputs },
        ] if inputs == &[*target, *out, player])));

        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
        let rendered = RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id);
        assert!(rendered.is_complete(), "{name}: {:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&loaded.catalog).unwrap(), oracle_text);
    }
}

pub(crate) fn bounded_recruitment_compiles_renders_and_roundtrips() {
    let base = default_ruleset().unwrap();
    for (subject, subtype, limit, cost) in [
        ("Mercenary permanent", "Mercenary", 0, "{T}"),
        ("Mercenary permanent", "Mercenary", 1, "{1}, {T}"),
        ("Rebel permanent", "Rebel", 4, "{3}, {T}"),
        ("Wizard creature", "Wizard", 7, "{2}{U}, {T}"),
    ] {
        let source = source(subject, limit, cost);
        let compiled = compile_oracle_fixture(&source, &base).unwrap();
        let ability = &compiled.abilities[0];
        let activation = ability
            .spec
            .activation
            .as_ref()
            .expect("recruitment activation");
        assert!(activation.taps_source);
        let choice = ability.spec.resolution_object_choice.as_ref().unwrap();
        assert!(matches!(&choice.predicate,
            TargetSpecPredicate::SourceControllerZoneCardsWithSubtypesAndManaValue {
                zone: crate::AbilityZone::Library, card_types, required_subtypes, maximum_mana_value,
            } if required_subtypes == &[subtype] && *maximum_mana_value == limit
                && *card_types == if subject.ends_with("creature") {
                    crate::BoundedZoneCardTypes::Specific(vec![crate::PermanentType::Creature])
                } else { crate::BoundedZoneCardTypes::Permanent }));
        assert_eq!(
            (choice.minimum, choice.maximum, choice.reveal),
            (0, 1, true)
        );
        assert_checked_move_and_shuffle(&ability.program);
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
        let rendered = RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        let expected: serde_json::Value = serde_json::from_str(&source).unwrap();
        assert_eq!(
            rendered.plain_text(&loaded.catalog).unwrap(),
            expected["oracle_text"].as_str().unwrap()
        );
    }
}

pub(crate) fn bounded_recruitment_does_not_erase_distinct_clauses() {
    let base = default_ruleset().unwrap();
    let good = source("Mercenary permanent", 2, "{2}, {T}");
    let control = compile_oracle_fixture(&good, &base).unwrap();
    for (before, after) in [
        ("or less", "or greater"),
        ("mana value 2", "mana value X"),
        ("Mercenary permanent", "Mercenary instant"),
        ("Mercenary permanent", "unknown permanent"),
        ("then shuffle.", "then draw a card."),
        (", then shuffle.", "."),
        ("Mercenary permanent", "non-Mercenary permanent"),
        ("onto the battlefield", "onto the battlefield tapped"),
        ("onto the battlefield", "into your hand"),
        ("your library", "target player's library"),
    ] {
        let candidate = good.replace(before, after);
        if let Ok(compiled) = compile_oracle_fixture(&candidate, &base) {
            assert_ne!(
                compiled.abilities[0].spec, control.abilities[0].spec,
                "{after}"
            );
        }
    }
}

use crate::CoverageStatus;

fn packet_source(text: &str) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000513a",
        "name": "Generic Recruiter", "layout": "normal", "mana_cost": "{W}",
        "type_line": "Creature — Rebel", "power": "1", "toughness": "1",
        "oracle_text": text,
    })
    .to_string()
}

pub(crate) fn bounded_search_compiles_shared_moves_and_roundtrips_without_source() {
    let rules = crate::default_ruleset().unwrap();
    for (subtype, limit, cost) in [
        ("Rebel", 2, "{3}, {T}"),
        ("Mercenary", 5, "{6}, {T}"),
        ("Rebel", 0, "{W}"),
    ] {
        let text = format!(
            "{cost}: Search your library for a {subtype} permanent card with mana value {limit} or less, put it onto the battlefield, then shuffle."
        );
        let source = packet_source(&text);
        let mut card = crate::compile_oracle_fixture(&source, &rules).unwrap();
        assert_eq!(card.coverage.status, CoverageStatus::Parsed);
        let ability = &card.abilities[0];
        let choice = ability.spec.resolution_object_choice.as_ref().unwrap();
        assert!(matches!(&choice.predicate,
            TargetSpecPredicate::SourceControllerZoneCardsWithSubtypesAndManaValue {
                zone: crate::AbilityZone::Library, card_types, required_subtypes, maximum_mana_value,
            } if *card_types == crate::BoundedZoneCardTypes::Permanent
                && required_subtypes == &[subtype] && *maximum_mana_value == limit));
        assert_eq!(
            (choice.minimum, choice.maximum, choice.reveal),
            (0, 1, true)
        );
        assert_checked_move_and_shuffle(&ability.program);
        let actions: Vec<_> = ability
            .program
            .operations
            .iter()
            .filter_map(|op| match op {
                vizier_rules::Operation::ApplyAction { kind, .. } => Some(*kind),
                _ => None,
            })
            .collect();
        assert_eq!(actions, [vizier_rules::ActionKind::ShuffleLibrary]);
        assert!(
            ability
                .program
                .required_capabilities
                .contains(&vizier_rules::Capability::ZoneMoveProposal)
        );
        assert!(
            ability
                .program
                .parameters
                .iter()
                .any(|parameter| parameter.value_type == vizier_rules::ValueType::ObjectSet)
        );
        let evidence = crate::draft_evidence(std::slice::from_ref(&card)).unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
        card.abilities[0].source.clear();
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        let choice = catalog.abilities[0]
            .resolution_object_choice
            .as_ref()
            .unwrap();
        let crate::TargetPredicate::SourceControllerZoneCardsWithSubtypesAndManaValue {
            card_types,
            ..
        } = &choice.predicate
        else {
            panic!("bounded recruitment choice");
        };
        assert_eq!(
            card_types.len(),
            vizier_content_magic::MAGIC_PERMANENT_CARD_TYPES.len()
        );
        for name in vizier_content_magic::MAGIC_PERMANENT_CARD_TYPES {
            let id = catalog.registries.card_types.id_for(name).unwrap();
            assert!(
                card_types.contains(&id),
                "missing {name} from permanent search"
            );
        }
        let report =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(report.plain_text(&catalog).unwrap(), text);
    }
}

fn assert_checked_move_and_shuffle(program: &vizier_rules::Program) {
    use vizier_rules::{ActionKind, Operation, ProposalKind, QueryKind, RegionKind};
    let [player, chosen] = program.parameters.as_slice() else {
        panic!("expected the searcher and chosen set");
    };
    let [
        Operation::ResolveRegion {
            out: library,
            kind: RegionKind::Library,
            owner: Some(owner),
        },
        Operation::ResolveRegion {
            out: destination,
            kind: RegionKind::Battlefield,
            owner: None,
        },
        Operation::Simultaneous { operations, .. },
        Operation::ApplyAction {
            kind: ActionKind::ShuffleLibrary,
            inputs,
            ..
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        panic!("expected a library move followed by a shuffle");
    };
    assert_eq!(owner, player);
    assert_eq!(inputs, &[*player]);
    let [
        Operation::ForEach {
            collection,
            item,
            operations,
            ..
        },
    ] = operations.as_slice()
    else {
        panic!("expected a move of the chosen set");
    };
    assert_eq!(chosen, collection);
    assert!(matches!(operations.as_slice(), [
        Operation::Query { out, kind: QueryKind::ObjectInRegion, inputs, .. },
        Operation::If { condition, then_operations, else_operations },
    ] if inputs == &[*item, *library] && condition == out && else_operations.is_empty() && matches!(then_operations.as_slice(), [
        Operation::AsTarget { out: target, input },
        Operation::ProposeEvent { kind: ProposalKind::ZoneMove, inputs },
    ] if input == item && inputs == &[*target, *destination, *player])));
}
