//! Subtype edits keep typed card type domains (rules 205.1a, 205.1b, 205.3d).
use std::collections::BTreeSet;

use oracle_ir_grammar::model::{
    ir,
    mtg_types::{SubType, SubtypeDomain},
};
use vizier_content_magic::{
    CardTypeChangeMode, StaticOperation, characteristic_subtype_name, characteristic_subtype_tag,
};

use super::context::{Lowering, NodeCapability};
use super::subtype_change::{Edit, contributions, lower};
use super::tests::{audit, probe_source};

#[test]
fn every_subtype_tag_names_one_subtype_in_both_directions() {
    let mut names = BTreeSet::new();
    let mut tag = 1;
    while let Some(name) = characteristic_subtype_name(tag) {
        assert_eq!(characteristic_subtype_tag(name), Some(tag), "{name}");
        assert!(names.insert(name), "{name} occurs twice");
        tag += 1;
    }
    for name in vizier_content_magic::CREATURE_SUBTYPES.lines() {
        assert!(names.contains(name), "{name} has no tag");
    }
    for name in ["Equipment", "Aura", "Food", "Treasure", "Blood", "Desert"] {
        assert!(names.contains(name), "{name} has no tag");
    }
    for land in crate::BasicLandType::ALL {
        assert!(names.contains(land.oracle_name()));
    }
    // Program hashes hold these values.
    for (name, tag) in [("Golem", 1), ("Treasure", 18), ("Elk", 34)] {
        assert_eq!(characteristic_subtype_tag(name), Some(tag));
    }
    assert_eq!(characteristic_subtype_name(0), None);
    assert_eq!(characteristic_subtype_name(-1), None);
}

fn edit(value: &ir::SubtypeEdit) -> Option<Edit> {
    lower(&mut Lowering::default(), value).ok()
}

#[test]
fn an_edit_names_creature_artifact_or_land_types_only() {
    assert!(matches!(
        edit(&ir::SubtypeEdit::Add(vec![SubType::Knight])),
        Some(Edit::Creature {
            mode: CardTypeChangeMode::RetainExisting,
            names,
        }) if names == ["Knight"]
    ));
    assert!(matches!(
        edit(&ir::SubtypeEdit::Add(vec![SubType::Clue])),
        Some(Edit::Added(names)) if names == ["Clue"]
    ));
    assert!(matches!(
        edit(&ir::SubtypeEdit::Add(vec![SubType::Swamp])),
        Some(Edit::Added(names)) if names == ["Swamp"]
    ));
    assert!(matches!(
        edit(&ir::SubtypeEdit::Add(vec![SubType::Aura])),
        Some(Edit::Added(names)) if names == ["Aura"]
    ));
    for value in [
        ir::SubtypeEdit::Replace(ir::SubtypeReplacement::Creature(Vec::new())),
        ir::SubtypeEdit::Clear(SubtypeDomain::Creature),
    ] {
        assert!(matches!(edit(&value), Some(Edit::ClearCreatureTypes)));
    }
    for (domain, card_type) in [
        (SubtypeDomain::Land, crate::PermanentType::Land),
        (SubtypeDomain::Artifact, crate::PermanentType::Artifact),
    ] {
        assert!(matches!(
            edit(&ir::SubtypeEdit::Clear(domain)),
            Some(Edit::ReplaceOf(of, names)) if of == card_type && names.is_empty()
        ));
    }
    for value in [
        ir::SubtypeEdit::Add(Vec::new()),
        ir::SubtypeEdit::Add(vec![SubType::Knight, SubType::Saga]),
        ir::SubtypeEdit::Remove(vec![SubType::Aura]),
        ir::SubtypeEdit::Clear(SubtypeDomain::Enchantment),
        ir::SubtypeEdit::Replace(ir::SubtypeReplacement::Enchantment(Vec::new())),
    ] {
        assert!(edit(&value).is_none(), "{value:?}");
    }
}

#[test]
fn removals_and_clears_add_card_types_in_separate_contributions() {
    let creature = crate::PermanentType::Creature.runtime_bit();
    let removed = edit(&ir::SubtypeEdit::Remove(vec![SubType::Equipment])).unwrap();
    let equipment = characteristic_subtype_tag("Equipment").unwrap();
    assert_eq!(
        contributions(Some(&removed), creature).unwrap(),
        [[i64::from(creature), 1, -1], [0, 5, equipment]]
    );
    assert_eq!(
        contributions(Some(&Edit::ClearCreatureTypes), 0).unwrap(),
        [[0, 4, -1]]
    );
}

#[test]
fn selected_additions_link_and_register_their_subtypes() {
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (type_line, text, subtype) in [
        (
            "Artifact",
            "Creatures you control are Slivers in addition to their other creature types.",
            "Sliver",
        ),
        (
            "Enchantment",
            "Artifacts you control are Foods in addition to their other types.",
            "Food",
        ),
        (
            "Enchantment",
            "Each land is a Swamp in addition to its other land types.",
            "Swamp",
        ),
    ] {
        let compiled = grammar
            .compile(&probe_source(type_line, text), &rules)
            .unwrap_or_else(|error| panic!("{text}: {error:?}"));
        let operations =
            vizier_content_magic::decode_static_operations(&compiled.abilities[0].program).unwrap();
        assert!(
            matches!(
                operations.as_slice(),
                [StaticOperation::ChangeSelectedCardTypes {
                    subtype: Some(name),
                    type_change: CardTypeChangeMode::RetainExisting,
                    ..
                }] if *name == subtype
            ),
            "{text}: {operations:?}"
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
        let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
        assert!(catalog.registries.subtypes.id_for(subtype).is_some());
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn losing_all_creature_types_names_no_subtype() {
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let text = "Target creature loses all creature types until end of turn.";
    let compiled = grammar
        .compile(&probe_source("Instant", text), &rules)
        .unwrap_or_else(|error| panic!("{text}: {error:?}"));
    let operations: Vec<_> = compiled.abilities[0]
        .continuous_programs
        .iter()
        .map(|program| vizier_content_magic::decode_static_operation(program).unwrap())
        .collect();
    assert!(
        matches!(
            operations.as_slice(),
            [StaticOperation::ChangeCapturedCardTypes {
                subtype: None,
                type_change: CardTypeChangeMode::ClearCreatureSubtypes,
                ..
            }]
        ),
        "{operations:?}"
    );
}

#[test]
fn a_permanent_does_not_gain_a_subtype_of_a_card_type_it_can_lack() {
    for text in [
        "Creatures you control are Clues in addition to their other types.",
        "Creatures you control are Swamps in addition to their other types.",
        "Lands you control are Clues in addition to their other types.",
    ] {
        let audits = audit("Enchantment", text);
        let [ability] = audits.as_slice() else {
            panic!("{audits:?}");
        };
        assert!(ability.lowered.is_none(), "{text}");
        assert!(
            ability.refusals.iter().any(|refusal| refusal.capability
                == NodeCapability::Engine("subtype change of this recipient")),
            "{text}: {audits:?}"
        );
    }
}
