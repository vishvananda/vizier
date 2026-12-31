//! The facts that a condition can read (rules 604.1 and 613.1).

use crate::gather::Gather as _;
use vizier_content_magic::DefinitionCatalog;
use vizier_rules::{IntegerComparison, ObjectPredicate, Operation, QueryKind, SelectorKind};

use super::CompilePath;

fn compile(type_line: &str, text: &str) -> Result<crate::CompiledCard, String> {
    let source = super::tests::probe_source(type_line, text);
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    if path == CompilePath::Node {
        result.map_err(|error| format!("{error:?}"))
    } else {
        Err(format!("{path:?}: {result:?}"))
    }
}

fn catalog(text: &str) -> DefinitionCatalog {
    typed_catalog("Creature", text)
}

fn typed_catalog(type_line: &str, text: &str) -> DefinitionCatalog {
    let card = compile(type_line, text).unwrap_or_else(|error| panic!("{text}: {error}"));
    let rules = crate::default_ruleset().unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    catalog
}

/// The operations of every condition program of a static ability.
fn static_conditions(catalog: &DefinitionCatalog) -> Vec<Operation> {
    catalog
        .abilities
        .iter()
        .filter_map(|ability| ability.programs.condition)
        .flat_map(|program| catalog.program(program).unwrap().operations.clone())
        .gather()
}

#[test]
fn a_static_condition_counts_counters_of_every_kind() {
    let catalog = catalog(
        "As long as this creature has three or more counters on it, it has flying and vigilance.",
    );
    let wanted = ObjectPredicate::CounterCount {
        kind: None,
        comparison: IntegerComparison::GreaterThanOrEqual,
        value: 3,
    };
    assert!(static_conditions(&catalog).iter().any(|operation| matches!(
        operation,
        Operation::SelectMatching { predicate, .. } if *predicate == wanted
    )));
}

#[test]
fn a_restriction_reads_the_parity_of_counters() {
    let catalog = catalog(
        "This creature can't attack or block unless it has an even number of counters on it.",
    );
    assert!(static_conditions(&catalog).iter().any(|operation| matches!(
        operation,
        Operation::Query {
            kind: QueryKind::ObjectReferenceCounterCount,
            ..
        }
    )));
}

/// The post-placement count is evaluated after the counter proposal commits.
#[test]
fn a_parity_after_a_counter_change_reads_all_kinds() {
    let catalog = catalog(
        "At the beginning of your first main phase, put a +1/+1 counter on this creature. Then if it has an odd number of counters on it, draw two cards.",
    );
    let program = catalog
        .abilities
        .iter()
        .filter_map(|ability| ability.programs.resolution)
        .map(|id| catalog.program(id).unwrap())
        .find(|program| {
            program.operations.iter().any(|operation| {
                matches!(
                    operation,
                    Operation::Query {
                        kind: QueryKind::ObjectReferenceCounterCount,
                        ..
                    }
                )
            })
        })
        .expect("post-placement parity query");
    let (query_index, tag) = program
        .operations
        .iter()
        .enumerate()
        .find_map(|(index, operation)| {
            if let Operation::Query {
                kind: QueryKind::ObjectReferenceCounterCount,
                inputs,
                ..
            } = operation
            {
                Some((index, inputs[1]))
            } else {
                None
            }
        })
        .unwrap();
    assert!(
        program.operations[..query_index]
            .iter()
            .any(|operation| matches!(operation,
        Operation::ConstInt { out, value: 0 } if *out == tag))
    );
    assert!(program.operations[..query_index].iter().any(|operation| matches!(operation,
        Operation::If { then_operations, .. } if then_operations.iter().any(|operation| matches!(operation,
            Operation::ProposeEvent { kind: vizier_rules::ProposalKind::CounterChange, .. })))));
}

#[test]
fn parity_after_an_unrelated_counter_placement_still_refuses() {
    let error = compile(
        "Creature",
        "At the beginning of your first main phase, put a +1/+1 counter on target creature. Then if this creature has an odd number of counters on it, draw two cards.",
    ).unwrap_err();
    assert!(error.contains("count after counter change"), "{error}");
}

#[test]
fn a_static_condition_reads_the_top_card_of_a_library() {
    for text in [
        "As long as the top card of your library is a creature card, this creature gets +3/+3.",
        "As long as the top card of your library is a land card, this creature has \"{T}: Add two mana of any one color.\"",
    ] {
        let catalog = catalog(text);
        assert!(
            static_conditions(&catalog).iter().any(|operation| matches!(
                operation,
                Operation::Select {
                    selector: SelectorKind::TopObjectsInRegion,
                    ..
                }
            )),
            "{text}"
        );
    }
}

/// "Historic" names a supertype, a card type and a subtype (rule 700.6).
#[test]
fn a_static_condition_counts_historic_cards_in_a_graveyard() {
    let catalog = catalog(
        "This creature has indestructible as long as there are four or more historic cards in your graveyard.",
    );
    assert!(static_conditions(&catalog).iter().any(|operation| matches!(
        operation,
        Operation::SelectMatching {
            predicate: ObjectPredicate::Any(_),
            ..
        }
    )));
}

/// The grammar names the defending player as a controller in the filter.
#[test]
fn a_static_condition_counts_what_the_defending_player_controls() {
    let catalog = catalog(
        "This creature can't be blocked as long as defending player controls three or more artifacts.",
    );
    assert!(static_conditions(&catalog).iter().any(|operation| matches!(
        operation,
        Operation::Select {
            selector: SelectorKind::RelatedObjectsOfObject,
            ..
        }
    )));
}

#[test]
fn a_static_condition_counts_the_equipment_on_the_equipped_creature() {
    let catalog = typed_catalog(
        "Artifact — Equipment",
        "Equipped creature has double strike as long as two or more Equipment are attached to it.",
    );
    assert!(static_conditions(&catalog).iter().any(|operation| matches!(
        operation,
        Operation::Query {
            kind: QueryKind::AttachedObject,
            ..
        }
    )));
}

/// The guard of a change is read while layers apply, so it has no power or
/// toughness to compare (rule 613.1). A rule of a declaration is asked after
/// every layer, so its guard can compare them (rules 508.1c and 509.1b).
#[test]
fn a_static_condition_that_counts_by_power_guards_only_a_declaration() {
    for text in [
        "This creature gets +1/+1 as long as you control another creature with power 4 or greater.",
        "This creature has flying as long as you control a creature with power 4 or greater.",
    ] {
        assert!(compile("Creature", text).is_err(), "{text}");
    }
    for text in [
        "This creature can't attack unless you control another creature with power 4 or greater.",
        "This creature can't attack unless you control a creature with power 4 or greater.",
        "This creature can't be blocked as long as you control a creature with power 4 or greater.",
        "This creature can't be blocked as long as its power is 2 or less.",
    ] {
        let catalog = catalog(text);
        let guards = catalog
            .abilities
            .iter()
            .filter_map(|ability| ability.programs.condition)
            .map(|program| catalog.program(program).unwrap())
            .gather::<Vec<_>>();
        assert!(!guards.is_empty(), "{text}");
        assert!(
            guards.iter().all(|guard| {
                vizier_content_magic::guards_declared_rule(guard)
                    && !vizier_content_magic::guards_static_ability(guard)
            }),
            "{text}: {guards:?}"
        );
    }
}

/// The condition reads the permanent that the return put onto the
/// battlefield, after that move (rules 400.7 and 608.2c).
#[test]
fn a_resolving_condition_tests_the_object_that_a_move_made() {
    let card = compile(
        "Sorcery",
        "Return target creature card from your graveyard to the battlefield. If it's an Angel, put two +1/+1 counters on it.",
    )
    .unwrap();
    assert!(vizier_rules::choice_prefix::tests_after_effect(
        &card.abilities[0].program
    ));
}

/// A state of a player is one player fact, in a resolving instruction as in
/// every other frame.
#[test]
fn resolving_conditions_read_player_states() {
    use vizier_rules::PlayerFact;
    for (text, fact) in [
        (
            "If you have a full party, draw three cards. Otherwise, draw a card.",
            PlayerFact::FullParty,
        ),
        (
            "If you've completed a dungeon, draw a card.",
            PlayerFact::CompletedDungeons,
        ),
        (
            "If it's your main phase, draw a card.",
            PlayerFact::MainPhase,
        ),
        (
            "Counter target spell if its controller is poisoned.",
            PlayerFact::PoisonCounters,
        ),
        (
            "If you've committed a crime this turn, draw a card.",
            PlayerFact::CrimesCommitted,
        ),
    ] {
        let card = compile("Instant", text).unwrap();
        let program = format!("{:?}", card.abilities[0].program);
        assert!(program.contains("PlayerFact"), "{text}: {program}");
        let value = format!("value: {} }}", fact.tag());
        assert!(program.contains(&value), "{text}: {program}");
    }
}
