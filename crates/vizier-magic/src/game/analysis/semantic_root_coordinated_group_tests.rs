//! Public group history replays through both recipients and every legal branch.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use super::{projected_view, truth, try_projected_view_with_projection};
use crate::game::analysis::simulation_actions::Context;
use crate::game::test_support::Driver;
use crate::state::ZoneKind;
use crate::{
    AbilityActivation, AnalysisHandle, CardPack, HypotheticalPosition, MagicCommand, MagicEngine,
    MagicOutcome, ManaPaymentChoice, PuzzleCard, PuzzleSetup, SemanticReferenceGraph,
    SimulationTransition, ViewerProjection,
};
use vizier_core::{MatchId, ObjectId, PlayerId};

#[derive(Clone, Copy)]
enum Subject {
    Activated,
    ComposedSpell,
}

#[derive(Clone, Copy)]
enum Layout {
    Full,
    SkipFirstPlayer,
    NoPlains,
}

fn pack(subject: Subject) -> CardPack {
    static BASE: OnceLock<CardPack> = OnceLock::new();
    static COMPOSED: OnceLock<CardPack> = OnceLock::new();
    let base = BASE.get_or_init(|| {
        let source = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/cards/player-view-coordinated-groups.jsonl"
        ))
        .unwrap();
        CardPack::from_json_lines(&source).unwrap()
    });
    if matches!(subject, Subject::Activated) {
        return base.clone();
    }
    COMPOSED
        .get_or_init(|| {
            use vizier_rules::{
                ActionKind, Capability, Operation, ProposalKind, Register, SelectorKind, ValueType,
            };
            let mut catalog = base.catalog().clone();
            let id = base.abilities(base.id_for_name("Public Group Spell").unwrap())[0]
                .primary_program()
                .unwrap();
            let program = &mut catalog.programs[usize::try_from(id.index()).unwrap()];
            let player = program.parameters[0];
            let players = Register::new(10, ValueType::PlayerSet);
            let mode = Register::new(11, ValueType::Int);
            let parameter = Register::new(12, ValueType::Int);
            let before = Register::new(13, ValueType::Int);
            let after = Register::new(14, ValueType::Int);
            let kind = ActionKind::EachPlayerResourceSequence;
            program.operations = vec![
                Operation::ConstInt {
                    out: before,
                    value: 3,
                },
                Operation::ProposeEvent {
                    kind: ProposalKind::LifeChange,
                    inputs: vec![player, before],
                },
                Operation::Select {
                    out: players,
                    selector: SelectorKind::PlayersInTurnOrder,
                    inputs: vec![],
                    maximum: 2,
                },
                Operation::ConstInt {
                    out: mode,
                    value: 3,
                },
                Operation::ConstInt {
                    out: parameter,
                    value: 0,
                },
                Operation::ApplyAction {
                    kind,
                    inputs: vec![players, mode, parameter, player],
                    continuation_slot: Some(0),
                    item_bound: 2,
                },
                Operation::ConstInt {
                    out: after,
                    value: 7,
                },
                Operation::ProposeEvent {
                    kind: ProposalKind::LifeChange,
                    inputs: vec![player, after],
                },
                Operation::Return,
            ];
            program.required_capabilities = kind
                .contract()
                .required_capabilities
                .iter()
                .copied()
                .collect();
            program
                .required_capabilities
                .insert(Capability::CoreAction(kind));
            program
                .required_capabilities
                .insert(Capability::LifeChangeProposal);
            base.ruleset().verify(program).unwrap();
            let hash = catalog.canonical_hash();
            CardPack::from_compiled_catalog(catalog, base.ruleset().clone(), hash).unwrap()
        })
        .clone()
}

fn pending(subject: Subject, layout: Layout, twin: bool) -> MagicEngine {
    let pack = pack(subject);
    let source = match subject {
        Subject::Activated => "Raiding Party",
        Subject::ComposedSpell => "Public Group Spell",
    };
    let zone = if matches!(subject, Subject::Activated) {
        ZoneKind::Battlefield
    } else {
        ZoneKind::Hand
    };
    let mut rows = vec![(source, PlayerId(1), zone)];
    if matches!(subject, Subject::Activated) {
        rows.push(("Orcish Artillery", PlayerId(1), ZoneKind::Battlefield));
    }
    if !matches!(layout, Layout::SkipFirstPlayer) {
        rows.push(("Savannah Lions", PlayerId(1), ZoneKind::Battlefield));
    }
    rows.push(("Savannah Lions", PlayerId(2), ZoneKind::Battlefield));
    if !matches!(layout, Layout::NoPlains) {
        rows.extend(std::iter::repeat_n(
            ("Plains", PlayerId(2), ZoneKind::Battlefield),
            2,
        ));
    }
    for player in [PlayerId(1), PlayerId(2)] {
        let hidden = if twin { "Island" } else { "Forest" };
        let hand = if twin && player == PlayerId(1) {
            "Island"
        } else {
            "Forest"
        };
        rows.push((hand, player, ZoneKind::Hand));
        rows.extend(std::iter::repeat_n((hidden, player, ZoneKind::Library), 6));
    }
    let mut engine = MagicEngine::new_puzzle(
        MatchId([249; 16]),
        [250; 32],
        pack.clone(),
        &PuzzleSetup {
            life: [20, 20],
            cards: rows
                .into_iter()
                .map(|(name, owner, zone)| PuzzleCard {
                    definition: pack.id_for_name(name).unwrap(),
                    owner,
                    zone,
                    tapped: false,
                    plus_one_counters: 0,
                    attached_to: None,
                })
                .collect(),
        },
    )
    .unwrap();
    let object = engine
        .objects_in(engine.location(
            zone,
            if zone == ZoneKind::Hand {
                Some(PlayerId(1))
            } else {
                None
            },
        ))
        .iter()
        .copied()
        .find(|object| engine.card_definition(*object) == pack.id_for_name(source))
        .unwrap();
    let command = match subject {
        Subject::Activated => MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: object,
                ability_ordinal: pack
                    .abilities(pack.id_for_name(source).unwrap())
                    .iter()
                    .find(|ability| ability.kind == vizier_content_magic::AbilityKind::Activated)
                    .unwrap()
                    .ordinal,
            },
        },
        Subject::ComposedSpell => MagicCommand::CastSpell { object },
    };
    let mut driver = Driver::new();
    let mut outcome = driver.submit(&mut engine, PlayerId(1), command, String::new());
    for _ in 0..4 {
        let command = match outcome {
            MagicOutcome::SuspendedObjectGroup(choice) => {
                choice.choose(choice.candidates.clone()).unwrap()
            }
            MagicOutcome::SuspendedPayment(choice) => MagicCommand::ChoosePayment {
                decision_id: choice.id,
                decision_revision: choice.expected_revision,
                choice: ManaPaymentChoice::AutoPay {
                    sacrifices: if matches!(subject, Subject::Activated) {
                        engine
                            .objects_in(engine.location(ZoneKind::Battlefield, None))
                            .iter()
                            .copied()
                            .filter(|object| {
                                engine.card_definition(*object)
                                    == pack.id_for_name("Orcish Artillery")
                            })
                            .collect()
                    } else {
                        Vec::new()
                    },
                },
            },
            MagicOutcome::Committed(_) => {
                driver.next_command += 1;
                assert!(matches!(
                    driver.pass_holder(&mut engine),
                    MagicOutcome::Committed(_)
                ));
                let resolution = driver.pass_holder(&mut engine);
                assert!(
                    matches!(resolution, MagicOutcome::SuspendedObjectGroup(_)),
                    "public group resolution: {resolution:?}"
                );
                engine.validate_in_flight().unwrap();
                driver.checkpoint(&engine);
                let cursor = engine.in_flight.as_ref().unwrap();
                let replay = crate::game::resolution_evaluation::rebuild_coordinated_group_prefix(
                    &engine,
                    cursor.subject.object(),
                    cursor.decision_player,
                    &cursor.object_group_selections,
                );
                assert_eq!(
                    replay.map(|(evaluation, _)| evaluation),
                    Ok(cursor.evaluation.clone().unwrap()),
                    "public typed prefix: {:?}",
                    engine
                        .card_pack()
                        .verified_program(cursor.evaluation.as_ref().unwrap().program)
                        .unwrap()
                        .0
                );
                return engine;
            }
            ref other @ (MagicOutcome::SuspendedValueChoice(_)
            | MagicOutcome::Rejected(_)
            | MagicOutcome::SuspendedVariables(_)
            | MagicOutcome::SuspendedModes(_)
            | MagicOutcome::Suspended(_)
            | MagicOutcome::SuspendedObjectChoice(_)
            | MagicOutcome::SuspendedTapState(_)
            | MagicOutcome::SuspendedBasicLandType(_)
            | MagicOutcome::SuspendedTextWord(_)
            | MagicOutcome::SuspendedManaAbility(_)
            | MagicOutcome::SuspendedDamageOrder(_)
            | MagicOutcome::SuspendedReplacement(_)
            | MagicOutcome::SuspendedProliferate(_)
            | MagicOutcome::SuspendedVenture(_)
            | MagicOutcome::SuspendedComponent(_)
            | MagicOutcome::SuspendedDiscardPlacement(_)
            | MagicOutcome::DecisionAborted
            | MagicOutcome::WorkYield(_)
            | MagicOutcome::Faulted(_)) => panic!("public group announcement: {other:?}"),
        };
        outcome = driver.submit(&mut engine, PlayerId(1), command, String::new());
    }
    panic!("public group announcement did not finish");
}

fn root(
    engine: &MagicEngine,
    graph: &SemanticReferenceGraph,
) -> (MagicEngine, BTreeMap<AnalysisHandle, ObjectId>) {
    crate::fault_capture::arm();
    let result = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([251; 16]),
        [252; 32],
        engine.card_pack().clone(),
        graph,
        &truth(engine, graph),
    );
    let notes = crate::fault_capture::notes();
    crate::fault_capture::disarm();
    let result = result
        .unwrap_or_else(|error| panic!("independent public group root: {error:?}; {notes:?}"));
    let (context, _) = Context::semantic_seed(&result.0, &result.1, graph.viewer).unwrap();
    assert_eq!(super::super::export(&result.0, &context).unwrap(), *graph);
    result
}

fn branch(
    engine: &MagicEngine,
    answer: &crate::SemanticDecisionAnswer,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
) -> MagicEngine {
    let mut checked = engine.clone();
    let context = Context::from_engine(&checked, bindings, answer.player).unwrap();
    let command = crate::game::analysis::semantic_choices::command(&context, answer).unwrap();
    let mut driver = Driver::new();
    driver.next_command = checked.in_flight.as_ref().unwrap().meta.command_id.0;
    driver.checkpoint(&checked);
    let outcome = driver.submit(&mut checked, answer.player, command, String::new());
    assert!(
        matches!(
            outcome,
            MagicOutcome::Committed(_) | MagicOutcome::SuspendedObjectGroup(_)
        ),
        "public group answer: {outcome:?}"
    );
    checked.validate_in_flight().unwrap();
    driver.checkpoint(&checked);
    checked
}

fn walk(engine: &MagicEngine, subject: Subject, depth: usize, counts: &mut [usize; 3]) {
    let Some(decision) = engine.pending_object_group_decision() else {
        assert!(engine.in_flight.is_none());
        assert_eq!(
            engine.player(PlayerId(1)).unwrap().life.get(),
            if matches!(subject, Subject::Activated) {
                20
            } else {
                30
            }
        );
        counts[1] += 1;
        return;
    };
    assert!(depth < 4);
    counts[0] += 1;
    let player = decision.player;
    let mut projection = ViewerProjection::for_player_view(player, 7);
    let view = try_projected_view_with_projection(engine, player, &mut projection).unwrap();
    let graph = view.recipient().graph();
    let choice = graph.pending_object_group.as_ref().unwrap();
    assert_eq!(choice.prior.len(), depth);
    assert!(choice.source.is_none() && choice.inspected.is_empty());
    assert!(
        choice
            .candidates
            .iter()
            .all(|handle| graph.battlefield.iter().any(|row| row.handle == *handle))
    );
    let opponent = projected_view(engine, PlayerId(3 - player.0));
    assert!(opponent.recipient().graph().pending_object_group.is_none());
    let native_bindings: BTreeMap<_, _> = engine
        .state
        .objects()
        .iter()
        .filter_map(|(object, _)| {
            projection
                .issued_handle(object)
                .map(|handle| (AnalysisHandle(handle), object))
        })
        .collect();
    let (root_engine, bindings) = root(engine, graph);
    let native = HypotheticalPosition::new(engine.clone(), 249, native_bindings.clone());
    let rebuilt = HypotheticalPosition::new(root_engine.clone(), 251, bindings.clone());
    let answers = native.pending_answers(64).unwrap();
    assert_eq!(rebuilt.pending_answers(64).unwrap(), answers);
    assert!(answers.complete);
    for answer in &answers.choices {
        counts[2] += 1;
        let SimulationTransition::Complete {
            position: original, ..
        } = native.fork_after_answer(answer, 100_000).unwrap()
        else {
            panic!("native group transition");
        };
        let SimulationTransition::Complete {
            position: sampled, ..
        } = rebuilt.fork_after_answer(answer, 100_000).unwrap()
        else {
            panic!("root group transition");
        };
        let expected = original.engine.semantic_reference_graph(player).unwrap();
        assert_eq!(
            sampled.engine.semantic_reference_graph(player).unwrap(),
            expected
        );
        let checked = branch(engine, answer, &native_bindings);
        let root_checked = branch(&root_engine, answer, &bindings);
        assert_eq!(checked.semantic_reference_graph(player).unwrap(), expected);
        assert_eq!(
            root_checked.semantic_reference_graph(player).unwrap(),
            expected
        );
        walk(&checked, subject, depth + 1, counts);
    }
}

#[test]
fn activated_public_groups_preserve_every_answer_and_checkpoint_future() {
    let engine = pending(Subject::Activated, Layout::Full, false);
    let mut counts = [0; 3];
    walk(&engine, Subject::Activated, 0, &mut counts);
    assert_eq!(counts, [10, 25, 34]);
}

#[test]
fn composed_spell_public_groups_preserve_every_answer_and_checkpoint_future() {
    let engine = pending(Subject::ComposedSpell, Layout::Full, false);
    assert_eq!(engine.player(PlayerId(1)).unwrap().life.get(), 23);
    let mut counts = [0; 3];
    walk(&engine, Subject::ComposedSpell, 0, &mut counts);
    assert_eq!(counts, [10, 25, 34]);
}

#[test]
fn public_group_prefixes_skip_empty_stages_without_applying_effects() {
    for layout in [Layout::SkipFirstPlayer, Layout::NoPlains] {
        let engine = pending(Subject::Activated, layout, false);
        if matches!(layout, Layout::SkipFirstPlayer) {
            assert_eq!(
                engine.pending_object_group_decision().unwrap().player,
                PlayerId(2)
            );
        }
        let mut counts = [0; 3];
        walk(&engine, Subject::Activated, 0, &mut counts);
        assert!(counts[1] > 1);
    }
}

#[test]
fn coordinated_groups_hide_private_hands_and_libraries() {
    for subject in [Subject::Activated, Subject::ComposedSpell] {
        let mut graphs = Vec::new();
        for twin in [false, true] {
            let engine = pending(subject, Layout::Full, twin);
            let viewer = PlayerId(2);
            let view = projected_view(&engine, viewer);
            assert!(view.recipient().graph().visible_other_hands.is_empty());
            assert!(view.recipient().graph().visible_library.is_empty());
            let graph = view.recipient().graph().clone();
            assert_eq!(graph.recipient_hand.len(), 1);
            assert_eq!(
                graph.recipient_hand[0].definition,
                engine.card_pack().id_for_name("Forest").unwrap()
            );
            graphs.push(graph);
        }
        assert_eq!(graphs[0], graphs[1]);
    }
}

#[test]
fn coordinated_group_histories_reject_forged_domains_and_players() {
    let mut engine = pending(Subject::Activated, Layout::Full, false);
    let decision = engine.pending_object_group_decision().unwrap();
    let mut driver = Driver::new();
    driver.next_command = engine.in_flight.as_ref().unwrap().meta.command_id.0;
    let outcome = driver.submit(
        &mut engine,
        decision.player,
        decision.choose(decision.candidates.clone()).unwrap(),
        String::new(),
    );
    assert!(matches!(outcome, MagicOutcome::SuspendedObjectGroup(_)));
    let chooser = engine.pending_object_group_decision().unwrap().player;
    let view = projected_view(&engine, chooser);
    let graph = view.recipient().graph();
    assert_eq!(graph.pending_object_group.as_ref().unwrap().prior.len(), 1);
    let mut mutations = Vec::new();
    let mut wrong_player = graph.clone();
    wrong_player.pending_object_group.as_mut().unwrap().prior[0].decision_player = PlayerId(2);
    mutations.push(("wrong player", wrong_player));
    let mut duplicate = graph.clone();
    let answer = &mut duplicate.pending_object_group.as_mut().unwrap().prior[0];
    answer.selected.push(answer.selected[0]);
    mutations.push(("duplicate selection", duplicate));
    let mut wrong_domain = graph.clone();
    let foreign = graph
        .battlefield
        .iter()
        .find(|row| {
            row.owner == PlayerId(2)
                && row.representation.card_definition()
                    == engine.card_pack().id_for_name("Savannah Lions")
        })
        .unwrap()
        .handle;
    wrong_domain.pending_object_group.as_mut().unwrap().prior[0].candidates = vec![foreign];
    wrong_domain.pending_object_group.as_mut().unwrap().prior[0].selected = vec![foreign];
    mutations.push(("wrong domain", wrong_domain));
    let mut wrong_bounds = graph.clone();
    wrong_bounds.pending_object_group.as_mut().unwrap().maximum += 1;
    mutations.push(("wrong bounds", wrong_bounds));
    let mut wrong_kind = graph.clone();
    wrong_kind.pending_object_group.as_mut().unwrap().kind =
        crate::ObjectGroupChoiceKind::SacrificePermanents;
    mutations.push(("wrong kind", wrong_kind));
    let fixture_truth = truth(&engine, graph);
    for (label, forged) in mutations {
        assert_ne!(&forged, graph, "{label} changed nothing");
        assert!(
            MagicEngine::from_semantic_graph(
                MatchId([251; 16]),
                [252; 32],
                engine.card_pack().clone(),
                &forged,
                &fixture_truth
            )
            .is_err(),
            "accepted {label}"
        );
    }
}
