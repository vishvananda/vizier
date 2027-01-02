use vizier_rules::{ActionKind, Operation};

use super::CompilePath;

/// The catalog of one card whose node lowering is complete.
fn catalog(type_line: &str, text: &str) -> vizier_content_magic::DefinitionCatalog {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = super::tests::probe_source(type_line, text);
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{text}: {:?}",
        compiler.audit_nodes(&source)
    );
    let card = result.unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    catalog
}

fn refuses(type_line: &str, text: &str) {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = super::tests::probe_source(type_line, text);
    let (_, result) = compiler.compile_with_path(&source, &rules);
    assert!(result.is_err(), "{text}");
}

fn creates(operation: &Operation) -> bool {
    matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::CreateDelayedTriggeredAbility,
            ..
        }
    )
}

/// The creator and its linked reflexive ability.
fn pair(
    catalog: &vizier_content_magic::DefinitionCatalog,
) -> (
    &vizier_content_magic::AbilityDefinition,
    &vizier_content_magic::AbilityDefinition,
) {
    let creator = catalog.ability(catalog.faces[0].abilities[0]).unwrap();
    let child = catalog
        .linked_ability_with_role(creator.id, vizier_content_magic::REFLEXIVE_LINK_ROLE)
        .and_then(|id| catalog.ability(id))
        .expect("a linked reflexive ability");
    assert!(!catalog.faces[0].abilities.contains(&child.id));
    assert_eq!(
        child.trigger.as_ref().unwrap().event,
        crate::TriggerEventKind::Reflexive
    );
    (creator, child)
}

fn program<'a>(
    catalog: &'a vizier_content_magic::DefinitionCatalog,
    ability: &vizier_content_magic::AbilityDefinition,
) -> &'a [Operation] {
    &catalog
        .program(ability.programs.resolution.unwrap())
        .unwrap()
        .operations
}

#[test]
fn a_payment_and_its_reflexive_trigger_use_the_payment_stage() {
    for text in [
        "Whenever this creature attacks, you may pay {E}{E}. When you do, tap target creature.",
        "When this creature enters, you may pay 2 life. When you do, tap target creature.",
    ] {
        let catalog = catalog("Creature — Construct", text);
        let (creator, child) = pair(&catalog);
        assert!(creator.resolution_payment.is_some(), "{text}");
        assert!(program(&catalog, creator).iter().any(creates), "{text}");
        assert_eq!(child.targets.len(), 1, "{text}");
    }
}

#[test]
fn a_created_token_is_visited_without_a_test() {
    let catalog = catalog(
        "Creature — Halfling Peasant",
        "When this creature enters, create a Food token. When you do, tap target creature.",
    );
    let (creator, child) = pair(&catalog);
    assert!(program(&catalog, creator).iter().any(|operation| matches!(
        operation,
        Operation::ForEach { operations, .. } if operations.iter().any(creates)
    )));
    assert_eq!(child.targets.len(), 1);
}

#[test]
fn a_mill_creates_only_when_a_card_arrived() {
    let catalog = catalog(
        "Creature — Zombie",
        "When this creature enters, mill a card. When you do, tap target creature.",
    );
    let (creator, _) = pair(&catalog);
    let operations = program(&catalog, creator);
    assert!(!operations.iter().any(creates));
    assert!(operations.iter().any(|operation| matches!(
        operation,
        Operation::If { then_operations, else_operations, .. }
            if then_operations.iter().any(creates) && else_operations.is_empty()
    )));
}

/// Whether one operation, in any block, satisfies `test`.
fn any(operations: &[Operation], test: &impl Fn(&Operation) -> bool) -> bool {
    operations.iter().any(|operation| {
        test(operation)
            || matches!(
                operation,
                Operation::If { then_operations, else_operations, .. }
                    if any(then_operations, test) || any(else_operations, test)
            )
    })
}

fn loads(tag: u16) -> impl Fn(&Operation) -> bool {
    move |operation| matches!(operation, Operation::LoadCapture { capture_tag, .. } if *capture_tag == tag)
}

#[test]
fn a_discard_is_read_from_its_captures() {
    let counted = catalog(
        "Creature — Construct",
        "When this creature enters, draw a card, then discard a card. When you do, tap target creature.",
    );
    let (creator, _) = pair(&counted);
    assert!(any(
        program(&counted, creator),
        &loads(vizier_rules::DISCARDED_COUNT_CAPTURE)
    ));
    let filtered = catalog(
        "Creature — Construct",
        "When this creature enters, draw a card, then discard a card. When you discard a nonland card this way, this creature deals damage equal to that card's mana value to target creature.",
    );
    let (creator, _) = pair(&filtered);
    let operations = program(&filtered, creator);
    assert!(any(
        operations,
        &loads(vizier_rules::DISCARDED_CARDS_CAPTURE)
    ));
    assert!(any(operations, &|operation| matches!(
        operation,
        Operation::SelectMatching { .. }
    )));
}

#[test]
fn a_counter_instruction_publishes_its_change() {
    let catalog = catalog(
        "Creature — Construct",
        "When this creature enters, put a +1/+1 counter on this creature. When you do, tap target creature.",
    );
    let (creator, _) = pair(&catalog);
    assert!(any(program(&catalog, creator), &|operation| matches!(
        operation,
        Operation::ProposeEventWithResult {
            kind: vizier_rules::ProposalKind::CounterChange,
            ..
        }
    )));
}

#[test]
fn a_tap_reads_what_it_changes_before_it_taps() {
    let catalog = catalog(
        "Artifact — Vehicle",
        "When this Vehicle enters, you may tap it. When you do, destroy target creature with power 4 or less.",
    );
    let (creator, _) = pair(&catalog);
    let operations = program(&catalog, creator);
    let position = |test: &dyn Fn(&Operation) -> bool| operations.iter().position(test);
    let read = position(&|operation| matches!(operation, Operation::SelectMatching { .. }));
    let tap = position(&|operation| {
        matches!(
            operation,
            Operation::ProposeEvent {
                kind: vizier_rules::ProposalKind::TapState,
                ..
            }
        )
    });
    assert!(read.is_some() && read < tap);
}

#[test]
fn a_number_of_the_moved_card_is_captured_for_the_child() {
    let catalog = catalog(
        "Creature — Construct",
        "When this creature enters, draw a card, then discard a card. When you discard a nonland card this way, this creature deals damage equal to that card's mana value to target creature.",
    );
    let (creator, child) = pair(&catalog);
    let tag = vizier_rules::REFLEXIVE_VALUE_CAPTURE_BASE;
    assert!(any(program(&catalog, creator), &|operation| matches!(
        operation,
        Operation::Capture { capture_tag, .. } if *capture_tag == tag
    )));
    let parameters = &catalog
        .program(child.programs.resolution.unwrap())
        .unwrap()
        .parameters;
    let numbers = parameters
        .iter()
        .filter(|parameter| parameter.value_type == vizier_rules::ValueType::Int)
        .count();
    assert_eq!(numbers, 1);
}

/// Rule 603.12a: a reflexive trigger tests its own condition, takes the X of
/// the payment and counts the payments.
#[test]
fn a_reflexive_trigger_reads_a_condition_and_the_payment_of_its_creator() {
    for text in [
        "When this creature enters, create a Food token. When you do, if you control a Food, tap target creature.",
        "Whenever this creature attacks, you may pay {X}. When you do, this creature deals X damage to any target.",
        "When this creature enters, you may pay {1}{W} any number of times. When you pay this cost one or more times, put that many +1/+1 counters on this creature.",
    ] {
        catalog("Creature — Construct", text);
    }
}

#[test]
fn unproved_results_of_the_creator_are_refused() {
    // A partly possible removal is not a removal of two counters.
    refuses(
        "Creature — Construct",
        "Whenever this creature attacks, remove two +1/+1 counters from it. When you do, tap target creature.",
    );
}

/// The result is read in the branch that holds the instruction: the body of
/// an optional part, also in a spell or a loyalty ability (rule 603.12).
#[test]
fn an_optional_part_of_a_spell_arms_a_reflexive_trigger() {
    for (type_line, text) in [
        (
            "Instant",
            "Create a Treasure token. Then you may sacrifice an artifact. When you do, this spell deals 2 damage to each creature.",
        ),
        (
            "Instant",
            "Draw two cards. Then you may discard a nonland card. When you do, this spell deals 4 damage to target creature.",
        ),
        ("Sorcery", "Amass Orcs 2. When you do, draw a card."),
    ] {
        let catalog = catalog(type_line, text);
        pair(&catalog);
    }
    // Two instructions that discard share one count of the engine.
    refuses(
        "Instant",
        "Discard a card. Then you may discard a card. When you do, draw a card.",
    );
}

/// These instructions leave no receipt: a draw, damage to the controller, and
/// a choice that is then moved to a hidden zone or discarded (rule 118.12).
#[test]
fn an_action_that_the_player_elected_arms_a_reflexive_trigger() {
    for text in [
        "When this creature enters, draw four cards. When you do, this creature deals damage to any target equal to the number of cards in your hand.",
        "When this creature enters, you may have it deal 2 damage to you. When you do, it deals 4 damage to target creature.",
        "When this creature enters, you may return a land you control to its owner's hand. When you do, this creature deals 2 damage to each opponent.",
        "When this creature enters, draw two cards. Then you may discard a nonland card. When you do, it deals 4 damage to target creature.",
    ] {
        let catalog = catalog("Creature — Hellion", text);
        let (creator, _) = pair(&catalog);
        let program = catalog
            .program(creator.programs.resolution.unwrap())
            .unwrap();
        let mut operations = Vec::new();
        in_order(&program.operations, &mut operations);
        assert!(operations.into_iter().any(creates), "{text}");
    }
}

/// Every operation in program order, each block after the operation that has it.
fn in_order<'a>(operations: &'a [Operation], found: &mut Vec<&'a Operation>) {
    for operation in operations {
        found.push(operation);
        for block in vizier_rules::register_flow::blocks(operation) {
            in_order(block, found);
        }
    }
}

/// "When you do, if ...": the clause is on the ability, and the creator tests
/// it too (rules 603.4 and 603.12).
#[test]
fn an_intervening_clause_guards_the_creation_and_the_ability() {
    let catalog = catalog(
        "Artifact",
        "At the beginning of combat on your turn, mill a card. When you do, if there are four or more creature cards in your graveyard, put a +1/+1 counter on target creature you control.",
    );
    let (creator, child) = pair(&catalog);
    assert!(child.programs.condition.is_some());
    let program = catalog
        .program(creator.programs.resolution.unwrap())
        .unwrap();
    assert!(!program.operations.iter().any(creates));
}

fn check_revealed_value(text: &str) {
    let catalog = catalog("Instant", text);
    let (creator, child) = pair(&catalog);
    assert!(creator.targets.is_empty());
    assert_eq!(child.targets.len(), 1);
    let body = program(&catalog, creator);
    let (read, value) = body
        .iter()
        .enumerate()
        .find_map(|(index, op)| {
            if let Operation::AggregateObjects {
                out,
                measure: vizier_rules::ObjectMeasure::Number(vizier_rules::ObjectNumber::ManaValue),
                reduction: vizier_rules::ObjectReduction::Sum,
                ..
            } = op
            {
                Some((index, *out))
            } else {
                None
            }
        })
        .expect("mana value of the stopping card");
    let reorder = body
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
    assert!(read < reorder);
    assert!(!body.iter().any(creates));
    assert!(body[reorder + 1..].iter().any(|op| matches!(
        op,
        Operation::If { then_operations, else_operations, .. }
            if else_operations.is_empty()
                && then_operations.iter().any(creates)
                && then_operations.iter().any(|step| matches!(
                    step,
                    Operation::Capture { capture_tag, value: held }
                        if *capture_tag == vizier_rules::REFLEXIVE_VALUE_CAPTURE_BASE
                            && *held == value
                ))
    )));
    let child_program = catalog.program(child.programs.resolution.unwrap()).unwrap();
    assert_eq!(
        child_program
            .parameters
            .iter()
            .filter(|p| p.value_type == vizier_rules::ValueType::Int)
            .count(),
        1
    );
}

#[test]
fn revealed_creature_mana_value_is_captured_before_the_move() {
    check_revealed_value(
        "Reveal cards from the top of your library until you reveal a creature card. Put that card into your hand and the rest on the bottom of your library in a random order. When you reveal a creature card this way, put X +1/+1 counters on target creature you control, where X is the mana value of that card.",
    );
}

#[test]
fn revealed_nonland_mana_value_is_captured_before_the_reorder() {
    check_revealed_value(
        "Reveal cards from the top of your library until you reveal a nonland card. Put the revealed cards on the bottom of your library in a random order. When you reveal a nonland card this way, Node Probe deals damage equal to that card's mana value to any target.",
    );
}

#[test]
fn reflexive_reveal_requires_the_bound_number_and_the_same_observation() {
    use super::bindings::Scope;
    use super::context::Lowering;
    use oracle_ir_grammar::model::ir;

    let mut scope = Scope::default();
    let set = scope.emitter.register(vizier_rules::ValueType::ObjectSet);
    let shown = scope.emitter.register(vizier_rules::ValueType::ObjectSet);
    let owner = scope.controller();
    scope.result = Some(7);
    let filter =
        ir::ObjectFilter::CardType(oracle_ir_grammar::model::mtg_types::CardType::Creature);
    super::card_sets::walked(&mut scope, owner, shown, set, true, &filter);
    let observed = |id, filter| ir::ObjectSet::Matching {
        objects: Box::new(ir::ObjectSet::Observed(ir::ResultId(id))),
        filter,
    };
    let condition = |id, filter| ir::Condition::Compare {
        left: ir::Expr::CountObjects(Box::new(observed(id, filter))),
        test: ir::NumberTest::Compare {
            comparison: ir::Comparison::GreaterOrEqual,
            value: ir::Expr::Constant(1),
        },
    };
    assert!(super::receipt::tested(&scope, &condition(8, filter.clone())).is_none());
    assert!(super::receipt::tested(&scope, &condition(7, ir::ObjectFilter::Any)).is_none());
    assert!(matches!(
        super::receipt::tested(&scope, &condition(7, filter)),
        Some((7, super::receipt::Test::Revealed(held))) if held == set
    ));

    let mut lifting = super::receipt_value::Lifting::new(None, None, Vec::new());
    lifting.revealed.push((9, scope.emitter.constant(0)));
    let mut lowering = Lowering::default();
    lowering.lifting = Some(lifting);
    let mut child = Scope::default();
    let bound = |id| ir::Expr::BoundValue(ir::ResultId(id));
    assert!(super::receipt_value::read(&mut lowering, &mut child, &bound(7)).is_none());
    assert!(super::receipt_value::read(&mut lowering, &mut child, &bound(9)).is_some());
}
