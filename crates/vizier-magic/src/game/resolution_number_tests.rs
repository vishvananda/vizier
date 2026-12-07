use super::super::resolution_number::{NumberInputs, evaluate};
use super::*;
use crate::state::VariableId;
use vizier_content_magic::{CounterKind, ResolutionNumberExpression};

const ORACLE: &str = "00000000-0000-4000-8000-000000000951";
const SOURCE: &str = include_str!("../../../../fixtures/cards/resolution-number-choice.jsonl");
const DESTROY: &str = "00000000-0000-4000-8000-000000000952";

fn engine() -> MagicEngine {
    let source = format!(
        "{SOURCE}\n{}",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000952","name":"Disassembly","layout":"normal","mana_cost":"{0}","type_line":"Sorcery","oracle_text":"Destroy all artifacts."}"#
    );
    let pack = CardPack::from_json_lines(&source).expect("number choice source");
    let number = pack.id_for_oracle(ORACLE).expect("number source");
    let destroy = pack.id_for_oracle(DESTROY).expect("destroy source");
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"number-choice---"),
        [93; 32],
        pack,
        [
            (
                PlayerId(1),
                [vec![number; 20], vec![number, destroy]].concat(),
            ),
            (PlayerId(2), vec![number; 22]),
        ],
        2,
    )
    .expect("engine");
    // Keep a draw available while the fixture reaches its next upkeep.
    engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .expect("instance")
        .players
        .get_mut(&PlayerId(1))
        .expect("player")
        .unlimited_mana = true;
    engine.initial_state = crate::game::share_state(engine.state.clone());
    engine
}

fn cast_source(engine: &mut MagicEngine, command: &mut u64) -> ObjectId {
    let spell = object_in(engine, Some(PlayerId(1)), ZoneKind::Hand, ORACLE);
    submit(
        engine,
        PlayerId(1),
        command,
        MagicCommand::CastSpell { object: spell },
    );
    pass(engine, PlayerId(1), command);
    pass(engine, PlayerId(2), command);
    object_in(engine, None, ZoneKind::Battlefield, ORACLE)
}

pub(super) fn advance_to_upkeep(engine: &mut MagicEngine, command: &mut u64) {
    for _ in 0..128 {
        if engine.active_player() == Some(PlayerId(1))
            && engine.active_flow().turn.step == Some(StepKind::Upkeep)
            && engine.priority_holder() == Some(PlayerId(1))
        {
            return;
        }
        let active = engine.active_player().expect("active player");
        match engine.active_flow().priority {
            PriorityState::Window { holder, .. } => pass(engine, holder, command),
            PriorityState::TriggerPlacement { .. } => panic!("unexpected trigger placement"),
            PriorityState::Unavailable => match engine.active_flow().turn.step {
                Some(StepKind::DeclareAttackers) => submit(
                    engine,
                    active,
                    command,
                    MagicCommand::DeclareAttackers {
                        attacker_defenders: Vec::new(),
                        attackers: Vec::new(),
                        defender: engine.next_player(active),
                        bands: Vec::new(),
                    },
                ),
                Some(StepKind::DeclareBlockers) => submit(
                    engine,
                    engine.next_player(active),
                    command,
                    MagicCommand::DeclareBlockers { blocks: Vec::new() },
                ),
                step => panic!("unexpected step {step:?}"),
            },
        }
    }
    panic!("upkeep did not arrive");
}

fn pending(
    engine: &mut MagicEngine,
    command: &mut u64,
    source: ObjectId,
) -> crate::PendingVariableDecision {
    advance_to_upkeep(engine, command);
    let outcome = engine.submit(
        meta(engine, PlayerId(1), *command),
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source,
                ability_ordinal: 1,
            },
        },
    );
    let MagicOutcome::SuspendedVariables(activation) = outcome else {
        panic!("activation X: {outcome:?}")
    };
    submit(
        engine,
        PlayerId(1),
        command,
        activation.choose_x(5_i64.into()).expect("X=5"),
    );
    pass(engine, PlayerId(1), command);
    let outcome = engine.submit(
        meta(engine, PlayerId(2), *command),
        MagicCommand::PassPriority,
    );
    let MagicOutcome::SuspendedVariables(choice) = outcome else {
        panic!("resolution quantity: {outcome:?}")
    };
    choice
}

#[test]
fn resolution_variable_uses_a_typed_recipient_subject() {
    let forest = include_str!("../../../../fixtures/cards/unlimited-candidates.jsonl")
        .lines()
        .find(|line| line.contains(r#""name":"Forest""#))
        .expect("Forest fixture");
    let pack = CardPack::from_json_lines(&format!("{SOURCE}\n{forest}"))
        .expect("number choice with Forest");
    let number = pack.id_for_oracle(ORACLE).expect("number source");
    let forest = pack
        .id_for_oracle("b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6")
        .expect("Forest");
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"number-choice--m"),
        [95; 32],
        pack,
        [
            (
                PlayerId(1),
                [vec![number; 20], vec![number, forest]].concat(),
            ),
            (PlayerId(2), vec![number; 22]),
        ],
        2,
    )
    .expect("engine");
    let mut command = 1;
    let land = object_in(
        &engine,
        Some(PlayerId(1)),
        ZoneKind::Hand,
        "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6",
    );
    submit(
        &mut engine,
        PlayerId(1),
        &mut command,
        MagicCommand::PlayLand { object: land },
    );
    let source = cast_source(&mut engine, &mut command);
    advance_to_upkeep(&mut engine, &mut command);
    let outcome = engine.submit(
        meta(&engine, PlayerId(1), command),
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source,
                ability_ordinal: 1,
            },
        },
    );
    let MagicOutcome::SuspendedVariables(activation) = outcome else {
        panic!("activation X: {outcome:?}")
    };
    let outcome = engine.submit(
        meta(&engine, PlayerId(1), command),
        activation.choose_x(1_i64.into()).expect("X=1"),
    );
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("activation payment: {outcome:?}")
    };
    submit(
        &mut engine,
        PlayerId(1),
        &mut command,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: crate::ManaPaymentChoice::auto_pay(),
        },
    );
    pass(&mut engine, PlayerId(1), &mut command);
    let outcome = engine.submit(
        meta(&engine, PlayerId(2), command),
        MagicCommand::PassPriority,
    );
    let MagicOutcome::SuspendedVariables(choice) = outcome else {
        panic!("resolution quantity: {outcome:?}")
    };
    let graph = engine
        .semantic_reference_graph(choice.player)
        .expect("recipient graph");
    let variables = graph
        .pending_variables
        .as_ref()
        .expect("variable continuation");
    let crate::SemanticPendingSubject::ResolutionAbility(handle) = variables.subject else {
        panic!("resolving ability subject")
    };
    assert!(
        graph
            .stack
            .iter()
            .any(|entry| entry.object == handle && entry.spell.is_none())
    );
    assert_eq!(variables.variables, choice.variables);
    let mut hypothesis = crate::SemanticRootHypothesis {
        rights: engine
            .recipient_hidden_rights(graph.viewer)
            .expect("recipient rights"),
        ..crate::SemanticRootHypothesis::default()
    };
    for player in engine.participating_players() {
        let cards = |kind| {
            engine
                .objects_in(engine.location(kind, Some(player)))
                .iter()
                .map(|object| engine.card_definition(*object).expect("card"))
                .collect::<Vec<_>>()
        };
        let mut library = cards(ZoneKind::Library);
        library.reverse();
        hypothesis.libraries.insert(player, library);
        hypothesis.hands.insert(player, cards(ZoneKind::Hand));
    }
    let rows = graph
        .battlefield
        .iter()
        .chain(graph.zones.iter().flat_map(|zone| &zone.cards))
        .collect::<Vec<_>>();
    for snapshot in graph
        .snapshots
        .iter()
        .filter(|snapshot| !snapshot.representation.is_token())
    {
        if let Some(row) = rows.iter().find(|row| {
            row.owner == snapshot.owner
                && row.representation.card_definition() == snapshot.representation.card_definition()
                && !hypothesis
                    .successors
                    .values()
                    .any(|used| *used == row.handle)
        }) {
            hypothesis.successors.insert(snapshot.handle, row.handle);
        }
    }
    let (root, _) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId(*b"number-choice--r"),
        [94; 32],
        engine.pack.clone(),
        &graph,
        &hypothesis,
    )
    .expect("independent recipient root");
    assert_eq!(
        root.semantic_reference_graph(choice.player)
            .expect("root graph"),
        graph
    );
}

#[test]
fn resolution_number_choice_revalidates_and_restores_the_independent_resolution_variable() {
    let mut engine = engine();
    let initial = engine.state.clone();
    let mut command = 1;
    let source = cast_source(&mut engine, &mut command);
    let choice = pending(&mut engine, &mut command, source);
    assert_eq!(
        choice.variables,
        [crate::PendingVariable {
            allowed_values: Vec::new(),
            id: VariableId(1),
            minimum: 0_i64.into(),
            maximum: 5_i64.into()
        }]
    );
    let state = engine.state.clone();
    for (player, variable, value) in [
        (PlayerId(2), 1, 2_i64),
        (PlayerId(1), 0, 2),
        (PlayerId(1), 1, 6),
    ] {
        let outcome = engine.submit(
            meta(&engine, player, command),
            MagicCommand::ChooseVariables {
                decision_id: choice.id,
                decision_revision: choice.expected_revision,
                variables: vec![crate::VariableSelection {
                    variable: VariableId(variable),
                    value: value.into(),
                }],
            },
        );
        assert!(
            matches!(outcome, MagicOutcome::Rejected(_)),
            "invalid answer {outcome:?}"
        );
        assert_eq!(engine.state, state);
    }
    let mut restored =
        MagicEngine::from_serialization_record(engine.pack.clone(), engine.serialization_record())
            .expect("suspended choice");
    assert!(engine.project(PlayerId(1)).variable.is_some());
    assert!(engine.project(PlayerId(2)).variable.is_none());
    let answer = choice
        .choose(VariableId(1), 2_i64.into())
        .expect("choose two");
    let mut restored_command = command;
    let answer_meta = meta(&engine, PlayerId(1), command);
    submit(&mut engine, PlayerId(1), &mut command, answer.clone());
    let final_state = engine.state.clone();
    let batch_count = engine.batches().len();
    let duplicate = engine.submit_tracked(answer_meta, answer.clone());
    assert!(duplicate.replayed);
    committed(&duplicate.outcome);
    assert_eq!(engine.state, final_state);
    assert_eq!(engine.batches().len(), batch_count);
    submit(&mut restored, PlayerId(1), &mut restored_command, answer);
    assert_eq!(engine.state, restored.state);
    assert_eq!(engine.batches(), restored.batches());
    assert_eq!(
        engine
            .state
            .objects()
            .get(source)
            .expect("source")
            .counters
            .get(&super::super::PLUS_ONE_PLUS_ZERO_COUNTER)
            .copied(),
        Some(5_i64.into())
    );
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
        engine.state
    );
}

#[test]
fn resolution_number_expression_uses_live_counters_and_checks_missing_values_and_overflow() {
    let mut engine = engine();
    let mut command = 1;
    let source = cast_source(&mut engine, &mut command);
    let choices = crate::state::StackChoices::default();
    let reference = ObjectReference::Live(source);
    let inputs = NumberInputs {
        choices: &choices,
        activation_choices: Some(&choices),
        source: Some(&reference),
        captured: None,
    };
    let count = ResolutionNumberExpression::SourceCounterCount {
        counter: CounterKind::PlusOnePlusZero,
    };
    assert_eq!(evaluate(&engine, &count, inputs), Some(3));
    let artifact_count = ResolutionNumberExpression::SourceCharacteristicCount {
        count: vizier_content_magic::CharacteristicCount::SourceControllerArtifacts,
    };
    assert_eq!(evaluate(&engine, &artifact_count, inputs), Some(1));
    assert_eq!(
        evaluate(
            &engine,
            &artifact_count,
            NumberInputs {
                source: None,
                ..inputs
            }
        ),
        None
    );
    assert_eq!(
        evaluate(
            &engine,
            &ResolutionNumberExpression::ActivationVariable { variable: 0 },
            inputs
        ),
        None
    );
    let overflow = ResolutionNumberExpression::SubtractFloorZero {
        minuend: Box::new(ResolutionNumberExpression::Constant(i64::MAX)),
        subtrahend: Box::new(ResolutionNumberExpression::Constant(-1)),
    };
    assert_eq!(evaluate(&engine, &overflow, inputs), None);
    let spell = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, DESTROY);
    submit(
        &mut engine,
        PlayerId(1),
        &mut command,
        MagicCommand::CastSpell { object: spell },
    );
    pass(&mut engine, PlayerId(1), &mut command);
    pass(&mut engine, PlayerId(2), &mut command);
    assert_eq!(evaluate(&engine, &count, inputs), Some(0));
    let last_known = engine
        .state
        .last_known
        .iter()
        .find(|(_, snapshot)| snapshot.object.id == source)
        .expect("retired incarnation")
        .0;
    let reference = ObjectReference::LastKnown(last_known);
    assert_eq!(
        evaluate(
            &engine,
            &count,
            NumberInputs {
                source: Some(&reference),
                ..inputs
            }
        ),
        Some(0)
    );
}
