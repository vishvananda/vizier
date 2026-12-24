//! Winning, exchanging control, skipping and adding phases: one accepted
//! reading of each and near misses that must refuse.

use oracle_ir_grammar::model::ir;
use vizier_rules::{ActionKind, Operation, ProgramKind, ProposalKind, ValueType};

use super::CompilePath;
use super::bindings::{Bindings, Resolution, Scope};
use super::context::Lowering;
use super::keyword_action::lower_keyword;
use super::tests::probe_source;

const CONTROLLER: ir::PlayerSet = ir::PlayerSet::One(ir::PlayerRef::AbilityController);

fn lower(scope: &mut Scope, action: &ir::KeywordAction) -> bool {
    let operation = ir::Operation::Keyword {
        actor: CONTROLLER,
        action: action.clone(),
    };
    lower_keyword(
        &mut Lowering::default(),
        scope,
        &operation,
        &CONTROLLER,
        action,
    )
    .is_ok()
}

fn triggered() -> Scope {
    Scope {
        resolution: Resolution::Triggered,
        bindings: Bindings::with_source(),
        ..Scope::default()
    }
}

fn applied(scope: Scope) -> Vec<(ActionKind, usize)> {
    scope
        .emitter
        .finish(ProgramKind::TriggerResolution)
        .operations
        .iter()
        .filter_map(|operation| {
            if let Operation::ApplyAction { kind, inputs, .. } = operation {
                Some((*kind, inputs.len()))
            } else {
                None
            }
        })
        .collect()
}

#[test]
fn a_win_refuses_after_an_effect_that_a_condition_could_not_see() {
    let mut scope = triggered();
    assert!(lower(&mut scope, &ir::KeywordAction::WinGame));
    assert_eq!(applied(scope), [(ActionKind::WinGame, 1)]);

    for (kind, accepted) in [
        (ProposalKind::Draw, true),
        (ProposalKind::CounterChange, false),
        (ProposalKind::LifeChange, false),
    ] {
        let mut scope = triggered();
        scope.emitter.push(Operation::ProposeEvent {
            kind,
            inputs: Vec::new(),
        });
        assert_eq!(
            lower(&mut scope, &ir::KeywordAction::WinGame),
            accepted,
            "{kind:?}"
        );
    }
}

fn target(slot: u16) -> ir::ObjectRef {
    ir::ObjectRef::Target {
        slot: ir::TargetSlot(slot),
        index: 0,
    }
}

fn exchange(scope: &mut Scope, first: ir::ObjectRef, second: ir::ObjectRef) -> bool {
    lower(scope, &ir::KeywordAction::ExchangeControl { first, second })
}

fn with_targets(resolution: Resolution, permanent: bool) -> Scope {
    let mut scope = Scope {
        resolution,
        bindings: Bindings::with_source(),
        ..Scope::default()
    };
    for slot in 0..2 {
        let register = scope.emitter.register(ValueType::Target);
        scope.bindings.bind_target(slot, 0, register, permanent);
    }
    scope
}

#[test]
fn an_exchange_takes_two_permanents() {
    for first in [target(0), ir::ObjectRef::Source] {
        let mut scope = with_targets(Resolution::Activated, true);
        assert!(exchange(&mut scope, first, target(1)));
        assert_eq!(applied(scope), [(ActionKind::ExchangeControl, 1)]);
    }
    // A spell is not a permanent, one object cannot be both sides, and a
    // card target is not a permanent.
    let mut spell = with_targets(Resolution::Spell, true);
    assert!(!exchange(&mut spell, ir::ObjectRef::Source, target(1)));
    let mut same = with_targets(Resolution::Activated, true);
    assert!(!exchange(&mut same, target(1), target(1)));
    let mut card = with_targets(Resolution::Activated, false);
    assert!(!exchange(&mut card, target(0), target(1)));
    let mut subject = with_targets(Resolution::Triggered, true);
    assert!(!exchange(
        &mut subject,
        ir::ObjectRef::EventSubject,
        target(1)
    ));
}

#[test]
fn a_skip_states_its_part_and_a_fixed_count() {
    let skip = |times| ir::KeywordAction::Skip {
        part: ir::SkippedPart::Turn,
        times,
    };
    let mut scope = triggered();
    assert!(lower(&mut scope, &skip(Some(ir::Expr::Constant(2)))));
    assert_eq!(applied(scope), [(ActionKind::SkipTurnPart, 3)]);
    for refused in [ir::Expr::AnnouncedX, ir::Expr::Constant(0)] {
        assert!(!lower(&mut triggered(), &skip(Some(refused))));
    }
}

#[test]
fn only_combat_and_main_phases_can_be_added() {
    let add = |phases| ir::KeywordAction::AdditionalPhase { phases };
    for phases in [ir::AddedPhases::Combat, ir::AddedPhases::CombatAndMain] {
        let mut scope = triggered();
        assert!(lower(&mut scope, &add(phases)));
        assert_eq!(applied(scope), [(ActionKind::AddTurnPhases, 1)]);
    }
    for phases in [
        ir::AddedPhases::Beginning,
        ir::AddedPhases::Upkeep,
        ir::AddedPhases::End,
    ] {
        assert!(!lower(&mut triggered(), &add(phases)), "{phases:?}");
    }
}

#[test]
fn printed_forms_reach_their_actions() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (type_line, text) in [
        (
            "Enchantment",
            "At the beginning of your upkeep, if you have 40 or more life, you win the game.",
        ),
        ("Sorcery", "Exchange control of two target creatures."),
        (
            "Artifact",
            "{5}: Exchange control of Node Probe and target nonland permanent.",
        ),
        ("Sorcery", "Draw four cards. You skip your next turn."),
        (
            "Sorcery",
            "Target player skips all combat phases of their next turn.",
        ),
        (
            "Enchantment",
            "{3}{R}{R}: Untap all creatures you control. After this main phase, there is an additional combat phase followed by an additional main phase. Activate only as a sorcery.",
        ),
        (
            "Artifact",
            "{4}, {T}: Time travel. Activate only as a sorcery.",
        ),
    ] {
        let source = probe_source(type_line, text);
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
        let card = result.unwrap_or_else(|coverage| panic!("{text}: {coverage:?}"));
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
    for (type_line, text) in [
        // The exchange would name the spell, which is not a permanent.
        (
            "Sorcery",
            "Exchange control of Node Probe and target creature.",
        ),
        // The second condition would read the state before the counters.
        (
            "Enchantment",
            "At the beginning of your upkeep, put a +1/+1 counter on each creature you control if you control a creature with power 5 or greater. Then you win the game if you control a creature with power 20 or greater.",
        ),
        (
            "Enchantment",
            "At the beginning of each of your postcombat main phases, there is an additional beginning phase after this phase.",
        ),
    ] {
        let source = probe_source(type_line, text);
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert!(result.is_err(), "{text}: {path:?}");
    }
}
