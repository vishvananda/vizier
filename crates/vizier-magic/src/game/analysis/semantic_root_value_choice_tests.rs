//! First scalar stack choice, including graph, UI and fresh-root bindings.

use std::collections::BTreeMap;

use super::{SUPPORTED, assert_changed_decision_rejected, projected_view, truth};
use crate::game::MagicCommand;
use crate::game::analysis::simulation_actions::Context;
use crate::game::test_support::Driver;
use crate::{CardPack, HypotheticalPosition, MagicEngine, SimulationTransition};
use vizier_core::{MatchId, PlayerId};

fn consultation(two_choices: bool) -> MagicEngine {
    consultation_with_prefix(two_choices, |_| {})
}

pub(super) fn consultation_with_prefix(
    two_choices: bool,
    prefix: fn(&mut vizier_rules::Program),
) -> MagicEngine {
    let source = SUPPORTED
        .lines()
        .filter(|line| {
            ["Demonic Consultation", "Mountain", "Plains"]
                .iter()
                .any(|name| line.contains(&format!("\"name\":\"{name}\"")))
        })
        .map(|line| {
            line.replace(
                "\"name\":\"Demonic Consultation\"",
                "\"name\":\"Generic Consultation\"",
            )
            .replace("\"mana_cost\":\"{B}\"", "\"mana_cost\":\"{0}\"")
        })
        .collect::<Vec<_>>()
        .join("\n");
    let mut pack = CardPack::from_json_lines(&source).expect("pack");
    let mountain = pack.id_for_name("Mountain").expect("mountain");
    let plains = pack.id_for_name("Plains").expect("plains");
    let consult = pack
        .id_for_name("Generic Consultation")
        .expect("consultation");
    let program = pack.abilities(consult)[0]
        .primary_program()
        .expect("resolution program");
    let mut catalog = pack.catalog().clone();
    let edited = &mut catalog.programs[usize::try_from(program.index()).unwrap()];
    if two_choices {
        let operations = &mut edited.operations;
        let index = operations
            .iter()
            .position(|operation| matches!(operation, vizier_rules::Operation::Choose { .. }))
            .expect("scalar instruction");
        let mut extra = operations[index].clone();
        let vizier_rules::Operation::Choose {
            out,
            continuation_slot,
            ..
        } = &mut extra
        else {
            unreachable!("selected scalar instruction")
        };
        out.index = 512;
        *continuation_slot = 512;
        operations.insert(index, extra);
    }
    prefix(edited);
    let hash = catalog.canonical_hash();
    pack = CardPack::from_compiled_catalog(catalog, pack.ruleset().clone(), hash)
        .expect("choice-prefix pack");
    let mut first = vec![mountain; 12];
    first[4] = plains;
    first.push(consult);
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([141; 16]),
        [142; 32],
        pack,
        [(PlayerId(1), first), (PlayerId(2), vec![mountain; 3])],
        1,
    )
    .expect("engine");
    let source =
        engine.objects_in(engine.location(crate::state::ZoneKind::Hand, Some(PlayerId(1))))[0];
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::CastSpell { object: source },
    );
    for _ in 0..2 {
        driver.pass_holder(&mut engine);
        if engine.pending_value_decision().is_some() {
            break;
        }
    }
    engine.pending_value_decision().expect("scalar choice");
    if two_choices {
        assert_eq!(engine.validate_in_flight(), Ok(()), "first scalar cursor");
        let decision = engine
            .pending_value_decision()
            .expect("first scalar choice");
        let selected = crate::state::DecisionValue::CardName(
            engine.pack.catalog().card(mountain).expect("Mountain").name,
        );
        let mut meta = driver.meta(&engine, PlayerId(1));
        meta.command_id = engine.pending_command_id().expect("resolution command");
        let outcome = engine.submit(
            meta,
            MagicCommand::ChooseValue {
                decision_id: decision.id,
                decision_revision: decision.expected_revision,
                value: selected,
            },
        );
        assert!(
            matches!(outcome, crate::MagicOutcome::SuspendedValueChoice(_))
                || (matches!(outcome, crate::MagicOutcome::Committed(_))
                    && engine.pending_value_decision().is_some()),
            "second scalar choice: {outcome:?}"
        );
    }
    engine
}

fn life_prefix(program: &mut vizier_rules::Program) {
    use vizier_rules::{Capability, Operation, ProposalKind, Register, ValueType};
    let index = program
        .operations
        .iter()
        .position(|op| matches!(op, Operation::Choose { .. }))
        .unwrap();
    let Operation::Choose { player, .. } = program.operations[index] else {
        unreachable!()
    };
    let amount = Register::new(513, ValueType::Int);
    program
        .required_capabilities
        .insert(Capability::LifeChangeProposal);
    program.operations.splice(
        index..index,
        [
            Operation::ConstInt {
                out: amount,
                value: 3,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                inputs: vec![player, amount],
            },
        ],
    );
}

fn life_suffix(program: &mut vizier_rules::Program) {
    use vizier_rules::{Operation, ProposalKind, Register, ValueType};
    let index = program
        .operations
        .iter()
        .position(|op| matches!(op, Operation::Return))
        .unwrap();
    let player = program
        .operations
        .iter()
        .find_map(|op| match op {
            Operation::Choose { player, .. } => Some(*player),
            Operation::ConstInt { .. }
            | Operation::ConstBool { .. }
            | Operation::ConstDuration { .. }
            | Operation::ConstScheduleBoundary { .. }
            | Operation::ConstVoteDomain { .. }
            | Operation::ConstEntryValueDomain { .. }
            | Operation::ConstCapturedRule { .. }
            | Operation::ConstCombatMembership { .. }
            | Operation::AsObjectSet { .. }
            | Operation::ConstSubtype { .. }
            | Operation::LoadCapture { .. }
            | Operation::Query { .. }
            | Operation::ResolveRegion { .. }
            | Operation::Select { .. }
            | Operation::SelectMatching { .. }
            | Operation::SelectEntering { .. }
            | Operation::CountMoves { .. }
            | Operation::AggregateObjects { .. }
            | Operation::ValidateTarget { .. }
            | Operation::CalculateCost { .. }
            | Operation::PayCost { .. }
            | Operation::Capture { .. }
            | Operation::CheckedSubtractFloorZero { .. }
            | Operation::CheckedAdd { .. }
            | Operation::CheckedSubtract { .. }
            | Operation::CompareInt { .. }
            | Operation::CheckedDivide { .. }
            | Operation::CheckedNegate { .. }
            | Operation::CheckedMultiply { .. }
            | Operation::IntegerFunction { .. }
            | Operation::AsTarget { .. }
            | Operation::ProposeEvent { .. }
            | Operation::ProposeEventWithResult { .. }
            | Operation::ProposeZoneMoveThen { .. }
            | Operation::ReplaceDamage { .. }
            | Operation::NativeCall { .. }
            | Operation::ApplyAction { .. }
            | Operation::EmitContribution { .. }
            | Operation::EmitSpellCostAdjustment { .. }
            | Operation::ChangeSpell { .. }
            | Operation::EmitPlayPermission { .. }
            | Operation::EmitProtection { .. }
            | Operation::EmitProhibition { .. }
            | Operation::EmitDamageRule { .. }
            | Operation::EmitRestriction { .. }
            | Operation::EmitGraveyardExile { .. }
            | Operation::If { .. }
            | Operation::ForEach { .. }
            | Operation::Simultaneous { .. }
            | Operation::Return
            | Operation::Fail { .. }
            | Operation::ChooseOutsideCard { .. } => None,
        })
        .unwrap();
    let amount = Register::new(515, ValueType::Int);
    program.operations.splice(
        index..index,
        [
            Operation::ConstInt {
                out: amount,
                value: 2,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                inputs: vec![player, amount],
            },
        ],
    );
}

pub(super) fn life_before_and_between_choices(program: &mut vizier_rules::Program) {
    use vizier_rules::{Operation, ProposalKind, Register, ValueType};
    life_prefix(program);
    let index = program
        .operations
        .iter()
        .rposition(|op| matches!(op, Operation::Choose { .. }))
        .unwrap();
    let Operation::Choose { player, .. } = program.operations[index] else {
        unreachable!()
    };
    let amount = Register::new(514, ValueType::Int);
    program.operations.splice(
        index..index,
        [
            Operation::ConstInt {
                out: amount,
                value: 5,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                inputs: vec![player, amount],
            },
        ],
    );
    life_suffix(program);
}

#[test]
fn committed_scalar_prefix_rebuilds_without_repaying_life_effects() {
    for two_choices in [false, true] {
        let engine = consultation_with_prefix(
            two_choices,
            if two_choices {
                life_before_and_between_choices
            } else {
                |program| {
                    life_prefix(program);
                    life_suffix(program);
                }
            },
        );
        let before_life = if two_choices { 28 } else { 23 };
        let viewer = PlayerId(1);
        assert_eq!(engine.project(viewer).players[0].life, before_life);
        let view = projected_view(&engine, viewer);
        let graph = view.recipient().graph();
        let choice = graph
            .pending_value_choice
            .as_ref()
            .expect("committed scalar continuation");
        assert!(choice.committed_prefix);
        assert_eq!(choice.prior.len(), usize::from(two_choices));
        let other = engine
            .semantic_reference_graph(PlayerId(2))
            .expect("opponent graph");
        assert!(other.pending && other.pending_value_choice.is_none());
        let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
            MatchId([151; 16]),
            [152; 32],
            engine.card_pack().clone(),
            graph,
            &truth(&engine, graph),
        )
        .expect("committed-prefix root");
        assert_eq!(
            root.project(viewer).players[0].life,
            before_life,
            "do not apply gain twice on restore"
        );
        let (context, _) = Context::semantic_seed(&root, &bindings, viewer).expect("bound context");
        assert_eq!(
            super::super::export(&root, &context).expect("reexport"),
            *graph
        );
        let original = HypotheticalPosition::new(engine.clone(), 1, BTreeMap::new());
        let rebuilt = HypotheticalPosition::new(root, 2, bindings);
        let answers = original.pending_answers(16).expect("original answers");
        assert_eq!(rebuilt.pending_answers(16).expect("root answers"), answers);
        let answer = answers.choices.first().expect("answer");
        let SimulationTransition::Complete {
            position: original, ..
        } = original
            .fork_after_answer(answer, 1_000_000)
            .expect("original resume")
        else {
            panic!("original did not complete")
        };
        let SimulationTransition::Complete {
            position: rebuilt, ..
        } = rebuilt
            .fork_after_answer(answer, 1_000_000)
            .expect("root resume")
        else {
            panic!("root did not complete")
        };
        assert_eq!(
            original.engine().project(viewer).players[0].life,
            before_life + 2
        );
        assert_eq!(
            rebuilt.engine().project(viewer).players[0].life,
            before_life + 2,
            "resume must not duplicate the prefix"
        );
        for forged in [false, true] {
            let mut changed = graph.clone();
            let choice = changed.pending_value_choice.as_mut().unwrap();
            if forged {
                choice.prior.push(crate::state::DecisionValue::Bool(true));
            } else {
                choice.committed_prefix = false;
            }
            assert!(matches!(
                MagicEngine::from_semantic_graph_with_bindings(
                    MatchId([153; 16]),
                    [154; 32],
                    engine.card_pack().clone(),
                    &changed,
                    &truth(&engine, graph),
                ),
                Err(crate::SimulationError::InvalidObservation)
            ));
        }
    }
}

#[test]
fn historical_scalar_registers_keep_their_public_prior_values() {
    let engine = consultation_with_prefix(false, |program| {
        use vizier_rules::{Capability, Operation, QueryKind, Register, ValueType};
        program.required_capabilities.insert(Capability::StateQuery);
        let index = program
            .operations
            .iter()
            .position(|op| matches!(op, Operation::Choose { .. }))
            .unwrap();
        let Operation::Choose { player, .. } = program.operations[index] else {
            unreachable!()
        };
        program.operations.insert(
            index,
            Operation::Query {
                out: Register::new(514, ValueType::Int),
                kind: QueryKind::PlayerLifeTotal,
                inputs: vec![player],
            },
        );
        life_prefix(program);
        // The query precedes the inserted gain: its retained answer is 20,
        // although the current public state says 23.
    });
    let graph = engine.semantic_reference_graph(PlayerId(1)).expect("graph");
    let choice = graph
        .pending_value_choice
        .as_ref()
        .expect("historical prefix");
    assert_eq!(choice.historical_queries.len(), 1);
    assert_eq!(choice.historical_queries[0].value, 20);
    assert_eq!(engine.project(PlayerId(1)).players[0].life, 23);
}

#[test]
fn read_only_scalar_prefix_cannot_claim_committed_effects() {
    let engine = consultation(false);
    let mut graph = engine.semantic_reference_graph(PlayerId(1)).expect("graph");
    graph
        .pending_value_choice
        .as_mut()
        .unwrap()
        .committed_prefix = true;
    assert!(matches!(
        MagicEngine::from_semantic_graph_with_bindings(
            MatchId([155; 16]),
            [156; 32],
            engine.card_pack().clone(),
            &graph,
            &truth(&engine, &graph),
        ),
        Err(crate::SimulationError::InvalidObservation)
    ));
}

#[test]
fn second_read_only_scalar_choice_has_an_independent_recipient_root() {
    let engine = consultation(true);
    let viewer = PlayerId(1);
    let graph = engine.semantic_reference_graph(viewer).expect("graph");
    assert!(
        graph.pending_value_choice.is_some(),
        "second choice continuation"
    );
    let choice = graph.pending_value_choice.as_ref().expect("second choice");
    assert_eq!(choice.prior.len(), 1);
    assert_eq!(
        choice.prior[0].domain(),
        vizier_rules::ScalarChoiceKind::CardName
    );
    let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([147; 16]),
        [148; 32],
        engine.card_pack().clone(),
        &graph,
        &truth(&engine, &graph),
    )
    .expect("second scalar root");
    let (context, _) = Context::semantic_seed(&root, &bindings, viewer).expect("root context");
    assert_eq!(super::super::export(&root, &context).unwrap(), graph);
    let original = HypotheticalPosition::new(engine.clone(), 1, BTreeMap::new());
    let rebuilt = HypotheticalPosition::new(root, 2, bindings);
    assert_eq!(
        original.pending_answers(16).expect("original answers"),
        rebuilt.pending_answers(16).expect("rebuilt answers")
    );
    let mut forged = graph.clone();
    forged
        .pending_value_choice
        .as_mut()
        .expect("choice")
        .prior
        .push(crate::state::DecisionValue::Bool(true));
    assert!(matches!(
        MagicEngine::from_semantic_graph_with_bindings(
            MatchId([149; 16]),
            [150; 32],
            engine.card_pack().clone(),
            &forged,
            &truth(&engine, &graph),
        ),
        Err(crate::SimulationError::InvalidObservation)
    ));
}

#[test]
fn first_scalar_spell_choice_rebuilds_and_resumes() {
    let engine = consultation(false);
    let viewer = PlayerId(1);
    let view = projected_view(&engine, viewer);
    let graph = view.recipient().graph();
    let choice = graph
        .pending_value_choice
        .as_ref()
        .expect("value continuation");
    assert_eq!(
        choice.candidates,
        view.view()
            .value_choice
            .as_ref()
            .expect("value UI")
            .candidates
    );
    let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([143; 16]),
        [144; 32],
        engine.card_pack().clone(),
        graph,
        &truth(&engine, graph),
    )
    .expect("fresh value root");
    let (context, _) = Context::semantic_seed(&root, &bindings, viewer).expect("bound context");
    assert_eq!(
        super::super::export(&root, &context).expect("root graph"),
        *graph
    );
    let original = HypotheticalPosition::new(engine.clone(), 1, BTreeMap::new());
    let rebuilt = HypotheticalPosition::new(root, 2, bindings);
    let answers = original.pending_answers(16).expect("original answers");
    assert_eq!(rebuilt.pending_answers(16).expect("root answers"), answers);
    assert!(
        answers
            .choices
            .iter()
            .all(|answer| matches!(answer.kind, crate::SemanticDecisionKind::Scalar(_)))
    );
    assert!(
        original
            .legal_actions(16)
            .expect("scalar rollout actions")
            .actions
            .iter()
            .any(|action| matches!(action.kind, crate::SimulationActionKind::ChooseScalar(_)))
    );
    let answer = answers.choices.first().expect("scalar answer");
    assert!(matches!(
        (
            original
                .fork_after_answer(answer, 1_000_000)
                .expect("original resume"),
            rebuilt
                .fork_after_answer(answer, 1_000_000)
                .expect("root resume")
        ),
        (
            SimulationTransition::Complete { .. },
            SimulationTransition::Complete { .. }
        )
    ));
    let mut forged = graph.clone();
    forged
        .pending_value_choice
        .as_mut()
        .expect("choice")
        .candidates
        .pop();
    assert!(matches!(
        MagicEngine::from_semantic_graph_with_bindings(
            MatchId([145; 16]),
            [146; 32],
            engine.card_pack().clone(),
            &forged,
            &truth(&engine, graph),
        ),
        Err(crate::SimulationError::InvalidObservation)
    ));
    assert_changed_decision_rejected(
        engine.card_pack(),
        &view,
        "decision.value_choice.options",
        |visible| {
            visible
                .value_choice
                .as_mut()
                .expect("value UI")
                .candidates
                .reverse();
        },
    );
}

#[path = "semantic_root_counter_adjustment_tests.rs"]
mod counter_adjustment;
