//! Moves and tests of the top card of a library between other instructions.
use super::bindings::{Extent, Scope};
use super::context::Lowering;
use super::library_top;
use super::objects::Objects;
use super::tests::probe_source;
use oracle_ir_grammar::model::ir;
use vizier_rules::{ActionKind, Operation, ProposalKind, Register};

fn top() -> ir::ObjectSet {
    ir::ObjectSet::Take {
        objects: Box::new(ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Players {
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                zone: ir::EventZone::Library,
            },
            kind: ir::ObjectKind::Card,
            filter: ir::ObjectFilter::Any,
        }),
        count: ir::Expr::Constant(1),
        from: ir::SequenceEnd::Top,
    }
}

fn arrival() -> ir::CardArrival {
    ir::CardArrival {
        counters: Vec::new(),
        states: Vec::new(),
    }
}

fn hand() -> ir::MovementDestination {
    ir::MovementDestination::OwnersHand(arrival())
}

fn bottom() -> ir::MovementDestination {
    ir::MovementDestination::Library {
        position: ir::LibraryPosition::Bottom,
        order: ir::MovementOrder::DestinationDefault,
        arrival: arrival(),
    }
}

fn a_step() -> Scope {
    Scope {
        extent: Extent::Step,
        ..Scope::default()
    }
}

fn reports_arrivals(operation: &Operation) -> bool {
    matches!(
        operation,
        Operation::ProposeEventWithResult {
            kind: ProposalKind::ZoneMove,
            ..
        }
    )
}

fn acts(scope: &mut Scope, kind: ActionKind) {
    let player = scope.controller();
    scope.emitter.push(Operation::ApplyAction {
        kind,
        inputs: vec![player],
        continuation_slot: None,
        item_bound: 1,
    });
}

#[test]
fn a_card_revealed_and_put_into_hand_is_read_by_a_later_instruction() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = probe_source(
        "Creature — Elemental",
        "At the beginning of your upkeep, reveal the top card of your library and put that card into your hand. You lose life equal to its mana value.",
    );
    let (_, card) = compiler.compile_with_path(&source, &rules);
    let card =
        card.unwrap_or_else(|error| panic!("{error:?}: {:?}", compiler.audit_nodes(&source)));
    let operations = card.abilities[0].program.operations.clone();
    assert!(operations.iter().any(reports_arrivals), "{operations:?}");
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn a_move_between_steps_reports_its_arrivals() {
    let mut scope = a_step();
    let lowered = library_top::between_steps(&mut Lowering::default(), &mut scope, &top(), &hand());
    assert!(matches!(lowered, Some(Ok(()))));
    assert!(scope.emitter.effects().any(reports_arrivals));
    assert!(scope.counts_after_change);
}

#[test]
fn other_moves_of_the_top_card_keep_their_forms() {
    let none = |scope: &mut Scope, destination: &ir::MovementDestination| {
        library_top::between_steps(&mut Lowering::default(), scope, &top(), destination).is_none()
    };
    // A move that is the whole step stays the plain move.
    assert!(none(&mut Scope::default(), &hand()));
    // Another place in a library is the plain move of the committed top
    // card, and a loop over players has none.
    assert!(none(&mut a_step(), &bottom()));
    let moved =
        |scope: &mut Scope| library_top::moved(&mut Lowering::default(), scope, &top(), &bottom());
    assert!(matches!(moved(&mut a_step()), Some(Ok(_))));
    let mut loop_scope = a_step();
    loop_scope.loop_player = Some((
        0,
        Register {
            index: 0,
            value_type: vizier_rules::ValueType::Player,
        },
    ));
    assert!(matches!(moved(&mut loop_scope), Some(Err(_))));
    // After an offer the top card can be another card.
    let mut offered = a_step();
    acts(&mut offered, ActionKind::OfferPlays);
    assert!(matches!(moved(&mut offered), Some(Err(_))));
    // A mana ability resolves at once.
    assert!(none(
        &mut Scope {
            mana_productions: 1,
            ..a_step()
        },
        &hand()
    ));
    // An action without the resolution cursor cannot commit before the next.
    let mut scope = a_step();
    acts(&mut scope, ActionKind::MayDrawCards);
    assert!(none(&mut scope, &hand()));
}

#[test]
fn the_top_card_is_tested_only_while_the_libraries_are_unchanged() {
    let test = ir::ObjectSet::Matching {
        objects: Box::new(top()),
        filter: ir::ObjectFilter::Any,
    };
    let matched = |scope: &mut Scope, set: &ir::ObjectSet| {
        library_top::matched(&mut Lowering::default(), scope, set)
    };
    assert!(matches!(matched(&mut Scope::default(), &test), Some(Ok(_))));
    assert!(matched(&mut Scope::default(), &top()).is_none());
    let mut scope = Scope::default();
    acts(&mut scope, ActionKind::ShuffleLibrary);
    assert!(matched(&mut scope, &test).is_none());
    assert!(matches!(
        library_top::moved(
            &mut Lowering::default(),
            &mut Scope::default(),
            &top(),
            &hand()
        ),
        Some(Ok(Objects::Set(_, 1)))
    ));
}

#[test]
fn a_private_look_and_reveal_admits_any_staged_payoff() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for payoff in [
        "put a +1/+1 counter on this creature.",
        "this creature gets +1/+1 until end of turn.",
        "this creature deals 2 damage to each creature.",
    ] {
        let mut source = probe_source(
            "Creature — Wizard",
            &format!(
                "Kinship — At the beginning of your upkeep, you may look at the top card of your library. If it shares a creature type with this creature, you may reveal it. If you do, {payoff}"
            ),
        );
        source.keywords.push("Kinship".into());
        let (_, card) = compiler.compile_with_path(&source, &rules);
        let card = card.unwrap_or_else(|error| {
            panic!("{payoff}: {error:?}: {:?}", compiler.audit_nodes(&source))
        });
        let ability = &card.abilities[0];
        assert!(
            vizier_rules::choice_prefix::staged_sequence(&ability.program),
            "{payoff}"
        );
        // Only the fixed payoff family has generated rules text.
        assert_ne!(ability.mechanic_id, "trigger.kinship", "{payoff}");
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn bolster_beside_another_instruction_is_a_staged_choice() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let program_of = |text: &str| {
        let source = probe_source("Instant", text);
        let (_, card) = compiler.compile_with_path(&source, &rules);
        let card = card.unwrap_or_else(|error| {
            panic!("{text}: {error:?}: {:?}", compiler.audit_nodes(&source))
        });
        let program = card.abilities[0].program.clone();
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        program
    };
    let acts = |program: &vizier_rules::Program, expected: ActionKind| {
        program.operations.iter().any(|operation| {
            matches!(operation, Operation::ApplyAction { kind, .. } if *kind == expected)
        })
    };
    for text in [
        "Destroy target creature with flying. Bolster 2.",
        "Bolster 1, then put a +1/+1 counter on each creature you control with a +1/+1 counter on it.",
    ] {
        let program = program_of(text);
        assert!(!acts(&program, ActionKind::Bolster), "{text}");
        assert!(acts(&program, ActionKind::ObjectSelection), "{text}");
        assert!(
            vizier_rules::choice_prefix::staged_sequence(&program),
            "{text}"
        );
    }
    // The action alone, and after a life gain, keeps its own procedure.
    for text in ["Bolster 3.", "You gain 4 life. Bolster 2."] {
        assert!(acts(&program_of(text), ActionKind::Bolster), "{text}");
    }
}

#[test]
fn a_shuffle_keeps_its_place_on_the_resolution_cursor() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = probe_source(
        "Sorcery",
        "Shuffle your library. Then exile the top card of your library. Until end of turn, you may play that card without paying its mana cost.",
    );
    let (_, card) = compiler.compile_with_path(&source, &rules);
    let card =
        card.unwrap_or_else(|error| panic!("{error:?}: {:?}", compiler.audit_nodes(&source)));
    let program = &card.abilities[0].program;
    assert!(
        program.operations.iter().any(reports_arrivals),
        "{program:?}"
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    // A program that asks nothing is not rebuilt, so its look reads the
    // library after the shuffle (rule 608.2c).
    let audits = super::tests::audit(
        "Sorcery",
        "Shuffle your library, then look at the top card of your library.",
    );
    assert!(
        audits.iter().all(super::AbilityAudit::admitted),
        "{audits:?}"
    );
}

#[test]
fn manifest_dread_beside_another_instruction_takes_a_private_selection() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = probe_source(
        "Sorcery",
        "Return up to one target nonland permanent to its owner's hand. Manifest dread.",
    );
    let (_, card) = compiler.compile_with_path(&source, &rules);
    let card =
        card.unwrap_or_else(|error| panic!("{error:?}: {:?}", compiler.audit_nodes(&source)));
    let program = &card.abilities[0].program;
    let acts = |expected: ActionKind| {
        program.operations.iter().any(|operation| {
            matches!(operation, Operation::ApplyAction { kind, .. } if *kind == expected)
        })
    };
    assert!(!acts(ActionKind::ManifestFromInspectedLibraryTop));
    assert!(acts(ActionKind::BindLibrarySelection));
    assert!(acts(ActionKind::ManifestCards));
    assert!(vizier_rules::choice_prefix::staged_sequence(program));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    // The controller of the destroyed creature makes its own private choice.
    let audits = super::tests::audit(
        "Sorcery",
        "Destroy target creature. Its controller manifests dread.",
    );
    assert!(
        audits.iter().all(super::AbilityAudit::admitted),
        "{audits:?}"
    );
}

/// Attached combat damage observes the damaged player, who is never "you"
/// for that reason.
#[test]
fn an_observer_of_another_player_captures_you_with_or_without_a_target() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for payoff in [
        "you draw a card.",
        "you gain 3 life and you may return up to one target creature card from your graveyard to your hand.",
    ] {
        let source = probe_source(
            "Artifact — Equipment",
            &format!("Whenever equipped creature deals combat damage to a player, {payoff}"),
        );
        let (_, card) = compiler.compile_with_path(&source, &rules);
        let card = card.unwrap_or_else(|error| {
            panic!("{payoff}: {error:?} {:?}", compiler.audit_nodes(&source))
        });
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        let program = catalog
            .program(catalog.abilities[0].programs.resolution.unwrap())
            .unwrap();
        assert!(
            vizier_content_magic::trigger_controller_parameter(program).is_some(),
            "{payoff}: {program:?}"
        );
    }
}

fn program_of(type_line: &str, text: &str) -> vizier_rules::Program {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = probe_source(type_line, text);
    let (_, card) = compiler.compile_with_path(&source, &rules);
    let card =
        card.unwrap_or_else(|error| panic!("{error:?}: {:?}", compiler.audit_nodes(&source)));
    card.abilities[0].program.clone()
}

#[test]
fn a_library_end_is_read_again_after_a_shuffle() {
    let program = program_of(
        "Sorcery",
        "Shuffle your library, then reveal the top card of your library. You may cast it without paying its mana cost.",
    );
    assert!(
        program.operations.iter().any(|operation| matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::OfferPlays,
                ..
            }
        )),
        "{:?}",
        program.operations
    );
}

/// Rules 608.2g and 608.2h. The countered spell is gone when the offer is
/// made, so its controller is the player of the event and not a query.
#[test]
fn the_caster_of_a_countered_spell_is_read_from_the_event() {
    let program = program_of(
        "Enchantment",
        "Whenever an opponent casts a spell from their hand, you may reveal the top card of your library. If it shares a card type with that spell, counter that spell and that opponent may cast the revealed card without paying its mana cost.",
    );
    let text = format!("{:?}", program.operations);
    assert!(text.contains("OfferPlays"), "{text}");
    assert!(!text.contains("TargetController"), "{text}");
    assert_eq!(
        program
            .parameters
            .iter()
            .filter(|parameter| parameter.value_type == vizier_rules::ValueType::Player)
            .count(),
        2,
        "{:?}",
        program.parameters
    );
}

/// A mana ability resolves at once (rule 605.3b), so no cursor commits the
/// move before the count.
#[test]
fn a_mana_ability_does_not_choose_after_it_moves_a_card() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = probe_source(
        "Artifact",
        "{T}: Put the top card of your library into your graveyard. Add one mana of any color for each card in your graveyard.",
    );
    assert!(compiler.compile_with_path(&source, &rules).1.is_err());
}
