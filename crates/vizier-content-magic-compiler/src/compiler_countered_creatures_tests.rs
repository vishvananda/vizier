use super::*;

fn roundtrip(text: &str) -> crate::LoadedCardPack {
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000cc01", "name": "Generic Counter Guide",
        "layout": "normal", "type_line": "Creature — Wizard", "mana_cost": "{2}{G}",
        "power": "2", "toughness": "3", "oracle_text": text,
    })
    .to_string();
    let ruleset = crate::default_ruleset().unwrap();
    let card = crate::compile_json_line(&source, &ruleset).unwrap();
    let evidence = crate::draft_evidence(&[card]).unwrap();
    let artifact = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
    let loaded = crate::load_cardpack(&artifact).unwrap();
    vizier_content_magic::validate_rules_text_coverage(&loaded.catalog).unwrap();
    let rendered = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
        .render_card(loaded.catalog.cards[0].id)
        .plain_text(&loaded.catalog)
        .unwrap();
    assert_eq!(rendered, text);
    assert_eq!(
        vizier_content_magic::encode_cardpack(&loaded).unwrap(),
        artifact
    );
    loaded
}

pub(crate) fn countered_keyword_checks_controller_and_counter() {
    use vizier_content_magic::StaticObjectFilter;
    let loaded = roundtrip("Each creature you control with a +1/+1 counter on it has flying.");
    let selector = &loaded.catalog.abilities[0].static_contributions[0].selector;
    assert_eq!(
        selector.object_filter,
        Some(StaticObjectFilter::Counter(CounterKind::PlusOnePlusOne))
    );
    let loaded = roundtrip("Creatures you control with counters on them have flying.");
    let selector = &loaded.catalog.abilities[0].static_contributions[0].selector;
    assert_eq!(selector.object_filter, Some(StaticObjectFilter::AnyCounter));
    for (text, filter) in [
        (
            "Creatures you control with flying get +1/+1.",
            StaticObjectFilter::HasKeyword(vizier_content_magic::GrantedKeyword::Flying),
        ),
        (
            "Modified creatures you control have lifelink.",
            StaticObjectFilter::Modified,
        ),
    ] {
        let loaded = roundtrip(text);
        let selected = &loaded.catalog.abilities[0].static_contributions[0].selector;
        assert_eq!(selected.object_filter, Some(filter));
    }
    assert_eq!(selector.controller, StaticControllerScope::SourceController);
}

pub(crate) fn countered_draw_is_a_typed_counted_proposal() {
    let loaded = roundtrip(
        "When this creature enters, draw a card for each creature you control with a +1/+1 counter on it.",
    );
    let program = loaded
        .catalog
        .program(loaded.catalog.abilities[0].programs.resolution.unwrap())
        .unwrap();
    let selected = program
        .operations
        .iter()
        .find_map(|operation| {
            let Operation::SelectMatching { predicate, out, .. } = operation else {
                return None;
            };
            let mut has_counter = false;
            predicate.visit(&mut |part| {
                has_counter |= matches!(
                    part,
                    vizier_rules::ObjectPredicate::CounterCount {
                        kind: Some(CounterKind::PlusOnePlusOne),
                        comparison: vizier_rules::IntegerComparison::GreaterThan,
                        value: 0,
                    }
                );
            });
            has_counter.then_some(*out)
        })
        .expect("selected creatures with a +1/+1 counter");
    assert!(program.operations.iter().any(|operation| matches!(
        operation,
        Operation::Query {
            kind: QueryKind::ObjectSetSize,
            inputs,
            ..
        } if inputs.as_slice() == [selected]
    )));
    vizier_rules::verify(program, &vizier_rules::NativeRegistry::default()).unwrap();
}
