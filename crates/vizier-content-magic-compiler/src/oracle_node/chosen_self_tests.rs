//! A resolving spell that moves itself (CR 608.2n), a value chosen by the
//! resolution that reads it (CR 608.2d) and an entry choice that a later
//! ability reads (CR 607.2d).

use super::CompilePath;
use super::tests::probe_source;
use crate::{TargetSpecPredicate, TargetSpecPredicateInput};
use vizier_rules::{
    DecisionKind, EntryValueKind, ObjectPredicate, Operation, Program, ResolvingSpellExit,
    SelectorKind, resolving_spell_exit,
};

fn program(type_line: &str, text: &str) -> Program {
    let source = probe_source(type_line, text);
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{text}: {:?}",
        compiler.audit_nodes(&source)
    );
    let card = card.unwrap_or_else(|error| {
        panic!("{text}: {error:?} {:?}", compiler.audit_nodes(&source));
    });
    let program = card.abilities[0].program.clone();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    program
}

fn refused(type_line: &str, text: &str) {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = probe_source(type_line, text);
    let (_, card) = compiler.compile_with_path(&source, &rules);
    assert!(card.is_err(), "{text}");
}

#[test]
fn a_final_move_of_the_spell_names_its_destination() {
    for (text, expected) in [
        (
            "Draw two cards. Exile Node Probe.",
            ResolvingSpellExit::Exile {
                counters: 0,
                kind: vizier_rules::CounterKind::Time,
            },
        ),
        (
            "Draw two cards. Exile Node Probe with three time counters on it.",
            ResolvingSpellExit::Exile {
                counters: 3,
                kind: vizier_rules::CounterKind::Time,
            },
        ),
        (
            "You gain 5 life. Put Node Probe on the bottom of its owner's library.",
            ResolvingSpellExit::LibraryBottom,
        ),
        (
            "Draw two cards. Shuffle Node Probe into its owner's library.",
            ResolvingSpellExit::LibraryShuffle,
        ),
        // No later instruction can tell that the spell has not left yet.
        (
            "Exile Node Probe. Draw two cards.",
            ResolvingSpellExit::Exile {
                counters: 0,
                kind: vizier_rules::CounterKind::Time,
            },
        ),
    ] {
        let program = program("Sorcery", text);
        assert_eq!(resolving_spell_exit(&program), Ok(Some(expected)), "{text}");
    }
}

/// Rule 608.2n: the last instruction can move the spell in a branch.
#[test]
fn a_last_instruction_moves_the_spell_under_a_condition() {
    program(
        "Sorcery",
        "Draw a card. If you control a white permanent, exile Node Probe.",
    );
}

#[test]
fn other_self_moves_stay_refused() {
    for text in [
        "Node Probe deals 2 damage to any target. Return Node Probe to its owner's hand, then discard a card at random.",
        // No program exit returns a card to a hand.
        "You gain 5 life. Return Node Probe to its owner's hand.",
    ] {
        refused("Sorcery", text);
    }
}

#[test]
fn a_chosen_creature_type_is_asked_before_the_effect() {
    for text in [
        "Choose a creature type. Draw a card for each permanent you control of that type.",
        "Destroy all creatures of the creature type of your choice.",
    ] {
        let program = program("Sorcery", text);
        let choose = program
            .operations
            .iter()
            .position(|operation| {
                matches!(
                    operation,
                    Operation::Choose {
                        kind: DecisionKind::CreatureType,
                        ..
                    }
                )
            })
            .unwrap_or_else(|| panic!("{text}: {program:?}"));
        assert!(
            program.operations[..choose]
                .iter()
                .all(vizier_rules::choice_prefix::read_only),
            "{text}: {program:?}"
        );
        assert!(
            program.operations[..choose]
                .iter()
                .any(|operation| matches!(
                    operation,
                    Operation::Select {
                        selector: SelectorKind::CreatureTypeOptions,
                        ..
                    }
                )),
            "{text}"
        );
    }
}

#[test]
fn a_chosen_color_is_read_from_its_register() {
    let program = program(
        "Sorcery",
        "Choose a color. Destroy all creatures of the chosen color.",
    );
    assert!(
        program.operations.iter().any(|operation| matches!(
            operation,
            Operation::Choose {
                kind: DecisionKind::Color,
                ..
            }
        )),
        "{program:?}"
    );
    assert!(
        program.operations.iter().any(|operation| matches!(
            operation,
            Operation::SelectMatching { predicate, .. }
                if reads(predicate, |atom| matches!(atom, ObjectPredicate::HasColorInput(_)))
        )),
        "{program:?}"
    );
}

fn reads(predicate: &ObjectPredicate, test: fn(&ObjectPredicate) -> bool) -> bool {
    let mut found = false;
    predicate.visit(&mut |atom| found |= test(atom));
    found
}

fn compiled(
    type_line: &str,
    text: &str,
) -> (crate::CompiledCard, vizier_content_magic::DefinitionCatalog) {
    let source = probe_source(type_line, text);
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (_, card) = compiler.compile_with_path(&source, &rules);
    let card = card.unwrap_or_else(|error| {
        panic!("{text}: {error:?} {:?}", compiler.audit_nodes(&source));
    });
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card.clone()], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    (card, catalog)
}

#[test]
fn a_trigger_subject_reads_the_entry_choice_of_its_source() {
    for (text, expected) in [
        (
            "As this artifact enters, choose a creature type.\nWhenever a creature you control of the chosen type dies, draw a card.",
            EntryValueKind::CreatureType,
        ),
        (
            "As this artifact enters, choose a color.\nWhenever you cast a spell of the chosen color, you gain 1 life.",
            EntryValueKind::Color,
        ),
    ] {
        let (card, _) = compiled("Artifact", text);
        let filter = card
            .abilities
            .iter()
            .find_map(|ability| ability.spec.trigger.as_ref())
            .and_then(|trigger| trigger.object_filter.as_ref());
        let Some(TargetSpecPredicate::ObjectMatching {
            predicate, inputs, ..
        }) = filter
        else {
            panic!("{text}: {filter:?}");
        };
        let mut kinds = Vec::new();
        predicate.visit(&mut |atom| {
            if let ObjectPredicate::ChosenBySource { kind, source } = atom {
                assert_eq!(
                    inputs.get(usize::from(*source)),
                    Some(&TargetSpecPredicateInput::Source),
                    "{text}"
                );
                kinds.push(*kind);
            }
        });
        assert_eq!(kinds, [expected], "{text}");
    }
}

#[test]
fn a_static_rule_binds_its_source_for_the_entry_choice() {
    let (card, _) = compiled(
        "Artifact",
        "As this artifact enters, choose a creature type.\nCreature spells of the chosen type cost {2} less to cast.",
    );
    assert!(card.abilities.iter().any(|ability| matches!(
        vizier_content_magic::decode_static_cost_modifier(&ability.program),
        Ok(vizier_content_magic::StaticCostModifier::FilteredSpellAdjustment {
            predicate: Some(predicate),
            generic: 2,
            increase: false,
            ..
        }) if reads(predicate, |atom| matches!(
            atom,
            ObjectPredicate::ChosenBySource { kind: EntryValueKind::CreatureType, .. }
        ))
    )));

    let (card, _) = compiled(
        "Artifact",
        "As this artifact enters, choose a color.\nYour opponents can't cast spells of the chosen color.",
    );
    assert!(card.abilities.iter().any(|ability| matches!(
        vizier_content_magic::decode_static_restriction(&ability.program),
        Ok(vizier_content_magic::StaticRestriction::Prohibition {
            predicate: Some(predicate),
            ..
        }) if reads(&predicate, |atom| matches!(
            atom,
            ObjectPredicate::ChosenBySource { kind: EntryValueKind::Color, .. }
        ))
    )));
}

#[test]
fn a_static_group_can_have_the_chosen_color() {
    let (_, catalog) = compiled(
        "Artifact",
        "As this artifact enters, choose a color.\nCreatures you control of the chosen color get +1/+0.",
    );
    assert!(
        catalog
            .abilities
            .iter()
            .flat_map(|ability| &ability.static_contributions)
            .any(|contribution| contribution.selector.object_relation
                == vizier_content_magic::StaticObjectRelation::ChosenColor)
    );
}

#[test]
fn a_chosen_value_without_its_choice_stays_refused() {
    for text in [
        // No instruction and no entry replacement makes the choice.
        "{T}: Draw a card for each creature you control of the chosen type.",
        // The entry choice is of another kind.
        "As this artifact enters, choose a color.\n{T}: Draw a card for each creature you control of the chosen type.",
    ] {
        refused("Artifact", text);
    }
}
