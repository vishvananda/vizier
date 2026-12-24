use super::*;
use oracle_ir_grammar::model::mtg_types::{CardType, SubType};

fn subtype(kind: SubType) -> ir::ObjectFilter {
    ir::ObjectFilter::Subtype(kind)
}

#[test]
fn static_type_intersection_requires_all_positive_terms() {
    let artifact = ir::ObjectFilter::CardType(CardType::Artifact);
    let creature = ir::ObjectFilter::CardType(CardType::Creature);
    let mut atoms = Atoms::default();
    let mut lowering = Lowering::default();
    atoms.add(&mut lowering, &artifact, false).unwrap();
    atoms.add(&mut lowering, &artifact, false).unwrap();
    assert_eq!(atoms.type_match, crate::StaticTypeMatch::Any);
    assert_eq!(atoms.types, [PermanentType::Artifact]);
    atoms.add(&mut lowering, &creature, false).unwrap();
    assert_eq!(atoms.type_match, crate::StaticTypeMatch::All);
    assert!(atoms.add(&mut lowering, &creature, true).is_err());
    let audits = super::super::tests::audit(
        "Artifact Creature — Construct",
        "Other artifact creatures you control get +1/+1.",
    );
    let [ability] = audits.as_slice() else {
        panic!("{audits:?}")
    };
    let Some(super::super::NodeAbility::Static(node)) = &ability.lowered else {
        panic!("{audits:?}")
    };
    let selector = &node.contribution.as_ref().unwrap().selector;
    assert_eq!(selector.type_match, crate::StaticTypeMatch::All);
    assert_eq!(selector.permanent_types.len(), 2);
    assert!(selector.permanent_types.contains(&PermanentType::Artifact));
    assert!(selector.permanent_types.contains(&PermanentType::Creature));
    assert_eq!(selector.controller, StaticControllerScope::SourceController);
    assert_eq!(
        selector.object_relation,
        StaticObjectRelation::OtherThanSource
    );
}

#[test]
fn selector_accepts_only_a_single_nonempty_subtype_union() {
    let mut atoms = Atoms::default();
    atoms
        .add(
            &mut Lowering::default(),
            &ir::ObjectFilter::AnyOf(vec![
                subtype(SubType::Goblin),
                subtype(SubType::Orc),
                subtype(SubType::Goblin),
            ]),
            false,
        )
        .unwrap();
    assert_eq!(atoms.subtypes, ["Goblin", "Orc"]);
    assert!(
        atoms
            .add(&mut Lowering::default(), &subtype(SubType::Elf), false)
            .is_err()
    );
    for filter in [
        ir::ObjectFilter::AnyOf(Vec::new()),
        ir::ObjectFilter::AnyOf(vec![
            subtype(SubType::Elf),
            ir::ObjectFilter::CardType(CardType::Artifact),
        ]),
        ir::ObjectFilter::AllOf(vec![subtype(SubType::Elf), subtype(SubType::Goblin)]),
        ir::ObjectFilter::Not(Box::new(ir::ObjectFilter::AnyOf(vec![
            subtype(SubType::Elf),
            subtype(SubType::Goblin),
        ]))),
    ] {
        assert!(
            Atoms::default()
                .add(&mut Lowering::default(), &filter, false)
                .is_err(),
            "{filter:?}"
        );
    }
    let mut permanent = Atoms::default();
    permanent
        .add(
            &mut Lowering::default(),
            &ir::ObjectFilter::AnyOf(vec![subtype(SubType::Forest), subtype(SubType::Treasure)]),
            false,
        )
        .unwrap();
    assert_eq!(permanent.subtypes, ["Forest", "Treasure"]);
}

#[test]
fn chosen_creature_type_uses_the_unique_entry_choice_and_keeps_controller_scope() {
    for (text, controller, change) in [
        (
            "Creatures you control of the chosen type get +1/+1.",
            StaticControllerScope::SourceController,
            ContributionKind::ModifyPowerToughness,
        ),
        (
            "Creatures of the chosen type have shroud.",
            StaticControllerScope::Any,
            ContributionKind::GrantKeyword,
        ),
    ] {
        let audits = super::super::tests::audit(
            "Enchantment",
            &format!("As this enchantment enters, choose a creature type.\n{text}"),
        );
        let [entry, effect] = audits.as_slice() else {
            panic!("{audits:?}")
        };
        assert!(entry.lowered.is_some());
        let Some(super::super::NodeAbility::Static(node)) = &effect.lowered else {
            panic!("{audits:?}")
        };
        let selector = &node.contribution.as_ref().unwrap().selector;
        assert_eq!(selector.controller, controller);
        assert_eq!(
            selector.object_relation,
            StaticObjectRelation::ChosenCreatureType
        );
        assert_eq!(
            node.program
                .operations
                .iter()
                .filter_map(|op| {
                    if let Operation::EmitContribution { kind, .. } = op {
                        Some(*kind)
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>(),
            [change]
        );
    }
    for choice in [None, Some(crate::EntryValueKind::Color)] {
        let mut lowering = Lowering::default();
        lowering.entry_value = choice.map(super::super::replacement::EntryChoice::Single);
        assert!(
            Atoms::default()
                .add(
                    &mut lowering,
                    &ir::ObjectFilter::Chosen(ir::ValueKind::CreatureType),
                    false
                )
                .is_err()
        );
    }
}

#[test]
fn printed_union_lowers_to_one_static_contribution() {
    let audits = super::super::tests::audit(
        "Creature — Goblin",
        "Other Goblins and Orcs you control get +1/+1.",
    );
    let [ability] = audits.as_slice() else {
        panic!("{audits:?}")
    };
    let Some(super::super::NodeAbility::Static(node)) = &ability.lowered else {
        panic!("{audits:?}")
    };
    let selector = &node.contribution.as_ref().unwrap().selector;
    assert_eq!(selector.subtypes, ["Goblin", "Orc"]);
    assert_eq!(selector.controller, StaticControllerScope::SourceController);
    assert_eq!(
        selector.object_relation,
        StaticObjectRelation::OtherThanSource
    );
}

#[test]
fn static_type_union_preserves_controller_and_rejects_conjoined_type() {
    let union = ir::ObjectFilter::AnyOf(vec![
        ir::ObjectFilter::CardType(CardType::Artifact),
        ir::ObjectFilter::CardType(CardType::Enchantment),
    ]);
    let mut atoms = Atoms::default();
    atoms.add(&mut Lowering::default(), &union, false).unwrap();
    assert_eq!(atoms.type_match, crate::StaticTypeMatch::Any);
    assert_eq!(atoms.types.len(), 2);
    assert!(atoms.types.contains(&PermanentType::Artifact));
    assert!(atoms.types.contains(&PermanentType::Enchantment));
    assert!(
        atoms
            .add(
                &mut Lowering::default(),
                &ir::ObjectFilter::CardType(CardType::Artifact),
                false
            )
            .is_err()
    );
    let mut reverse = Atoms::default();
    reverse
        .add(
            &mut Lowering::default(),
            &ir::ObjectFilter::CardType(CardType::Creature),
            false,
        )
        .unwrap();
    assert!(
        reverse
            .add(&mut Lowering::default(), &union, false)
            .is_err()
    );
}

#[test]
fn fountain_watch_type_union_compiles_and_links() {
    use super::super::CompilePath;
    let source = serde_json::from_str(r#"{"oracle_id":"e6527ba3-3293-4a29-a2f9-7a81f8f27b7c","name":"Fountain Watch","layout":"normal","mana_cost":"{3}{W}{W}","type_line":"Creature — Human Cleric","oracle_text":"Artifacts and enchantments you control have shroud. (They can't be the targets of spells or abilities.)","power":"2","toughness":"4"}"#).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let ability = &card.abilities[0];
    let selector = ability.static_selector.as_ref().unwrap();
    assert_eq!(selector.type_match, crate::StaticTypeMatch::Any);
    assert_eq!(selector.permanent_types.len(), 2);
    assert!(selector.permanent_types.contains(&PermanentType::Artifact));
    assert!(
        selector
            .permanent_types
            .contains(&PermanentType::Enchantment)
    );
    assert_eq!(selector.controller, StaticControllerScope::SourceController);
    let operations = vizier_content_magic::decode_static_operations(&ability.program).unwrap();
    assert!(operations.iter().any(|op| matches!(
        op,
        vizier_content_magic::StaticOperation::ModifyPowerToughness {
            keyword: Some(GrantedKeyword::Shroud),
            ..
        } | vizier_content_magic::StaticOperation::GrantSelectedKeyword(GrantedKeyword::Shroud)
    )));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn a_union_of_one_subtype_each_keeps_the_shared_atoms_once() {
    let controlled =
        || ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController));
    let branch = |kind| ir::ObjectFilter::AllOf(vec![subtype(kind), controlled()]);
    let mut atoms = Atoms::default();
    atoms
        .add(
            &mut Lowering::default(),
            &ir::ObjectFilter::AnyOf(vec![branch(SubType::Goblin), branch(SubType::Elemental)]),
            false,
        )
        .unwrap();
    assert_eq!(atoms.subtypes, ["Goblin", "Elemental"]);
    assert_eq!(
        atoms.controller,
        Some(StaticControllerScope::SourceController)
    );
    // One branch alone is "other": no single selector states that union.
    let other = ir::ObjectFilter::AllOf(vec![
        subtype(SubType::Elemental),
        controlled(),
        ir::ObjectFilter::Not(Box::new(ir::ObjectFilter::SameObject(
            ir::ObjectRef::Source,
        ))),
    ]);
    for filter in [
        ir::ObjectFilter::AnyOf(vec![branch(SubType::Goblin), other]),
        ir::ObjectFilter::AnyOf(vec![branch(SubType::Goblin), subtype(SubType::Elemental)]),
    ] {
        assert!(
            Atoms::default()
                .add(&mut Lowering::default(), &filter, false)
                .is_err(),
            "{filter:?}"
        );
    }
}
