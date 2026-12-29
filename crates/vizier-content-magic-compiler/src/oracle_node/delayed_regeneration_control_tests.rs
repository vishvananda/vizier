use crate::oracle_node::CompilePath;

#[test]
fn printed_regeneration_control_links_exactly_one_target_and_payload() {
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"7a5cfc97-89cf-43bc-8e48-f8bf7a0c5fcd",
        "name":"Debt of Loyalty", "layout":"normal", "mana_cost":"{1}{W}{W}",
        "type_line":"Instant", "keywords":["Regenerate"],
        "oracle_text":"Regenerate target creature. You gain control of that creature if it regenerates this way."
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = card.unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card.clone()], &linked).unwrap();
    crate::catalog_ability_shapes(&catalog).expect("complete linked rider");
    let mut ledger = crate::IdLedger::default();
    let (release, _) =
        crate::catalog_builder::build_release_catalog(vec![card.clone()], &linked, &mut ledger)
            .expect("release registration");
    assert_eq!(release, catalog);
    let (relinked, _) =
        crate::catalog_builder::build_release_catalog(vec![card], &linked, &mut ledger)
            .expect("repeat release registration");
    assert_eq!(release, relinked);
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(
        rendered.plain_text(&catalog).expect("text"),
        "Regenerate target creature. You gain control of that creature if it regenerates this way."
    );
    let parent = catalog
        .abilities
        .iter()
        .find(|ability| ability.kind == vizier_content_magic::AbilityKind::Spell)
        .unwrap();
    let child = vizier_content_magic::regeneration_shield_rider::linked_control(&catalog, parent)
        .expect("linked control child");
    assert!(vizier_content_magic::regeneration_shield_rider::is_control_child(&catalog, child));
    let mut wrong = parent.clone();
    wrong.targets[0].maximum = 2;
    assert!(
        vizier_content_magic::regeneration_shield_rider::linked_control(&catalog, &wrong).is_none()
    );
    wrong = parent.clone();
    wrong.targets[0].predicate = vizier_content_magic::TargetPredicate::Permanent;
    assert!(
        vizier_content_magic::regeneration_shield_rider::linked_control(&catalog, &wrong).is_none()
    );
    wrong = parent.clone();
    wrong.programs.resolution = None;
    assert!(
        vizier_content_magic::regeneration_shield_rider::linked_control(&catalog, &wrong).is_none()
    );
}

#[test]
fn linked_contributions_keep_separate_rows_and_reject_broken_links() {
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let mut cards = Vec::new();
    for (id, name) in [
        ("10000000-0000-4000-8000-000000000001", "First Shield"),
        ("10000000-0000-4000-8000-000000000002", "Second Shield"),
    ] {
        let source: crate::CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id":id, "name":name, "layout":"normal", "mana_cost":"{1}{W}{W}",
            "type_line":"Instant", "keywords":["Regenerate"],
            "oracle_text":"Regenerate target creature. You gain control of that creature if it regenerates this way."
        })).unwrap();
        cards.push(compiler.compile(&source, &rules).expect("lower shield"));
    }
    let linked = crate::ruleset_for_cards(&rules, &cards).unwrap();
    let catalog = crate::build_catalog(cards, &linked).expect("linked contributions registered");
    crate::catalog_ability_shapes(&catalog).expect("complete link pairs");
    let parents = catalog
        .abilities
        .iter()
        .filter(|ability| ability.kind == vizier_content_magic::AbilityKind::Spell)
        .collect::<Vec<_>>();
    assert_eq!(parents.len(), 2);
    let first =
        vizier_content_magic::regeneration_shield_rider::linked_control(&catalog, parents[0])
            .unwrap();
    let second =
        vizier_content_magic::regeneration_shield_rider::linked_control(&catalog, parents[1])
            .unwrap();
    assert_ne!(first.id, second.id);
    assert_ne!(first.programs.resolution, second.programs.resolution);
    assert_ne!(first.programs.continuous, second.programs.continuous);
    for child in [first, second] {
        let [contribution] = child.programs.continuous.as_slice() else {
            panic!("one contribution")
        };
        assert_eq!(
            catalog.program(*contribution),
            Some(&vizier_content_magic::regeneration_control_program::contribution())
        );
    }
    let first_id = first.id;
    let mut broken = catalog.clone();
    let position = broken
        .abilities
        .iter()
        .position(|ability| ability.id == first_id)
        .unwrap();
    broken.abilities[position].link = None;
    assert!(crate::catalog_ability_shapes(&broken).is_err());

    let mut broken = catalog.clone();
    broken.abilities[position].programs.continuous[0] = parents[0].programs.resolution.unwrap();
    assert!(crate::catalog_ability_shapes(&broken).is_err());
}
