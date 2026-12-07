//! Evaluated source choices retain their production continuation in a fresh root.

use std::collections::BTreeMap;

use super::{BEARS, FOREST, PLAINS, SUPPORTED, projected_view, truth};
use crate::game::analysis::simulation_actions::Context;
use crate::state::ZoneKind;
use crate::{
    AbilityActivation, CommandOrigin, HypotheticalPosition, MagicCommand, MagicCommandMeta,
    MagicEngine, MagicOutcome, ManaPaymentChoice, PuzzleCard, PuzzleSetup,
    SemanticObjectChoiceOrigin, SemanticPendingSubject, SimulationTransition,
};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};

#[test]
fn regeneration_provenance_is_not_offered_as_a_damage_source() {
    let names = [
        "Uthden Troll",
        "Circle of Protection: Red",
        "Mountain",
        "Plains",
        "Forest",
    ];
    let rows = SUPPORTED
        .lines()
        .filter(|line| {
            let card: serde_json::Value = serde_json::from_str(line).expect("source row");
            names.iter().any(|name| card["name"] == *name)
        })
        .collect::<Vec<_>>()
        .join("\n");
    let first = ["df2738fe-9cd1-4347-8808-105fcfde1190", PLAINS];
    let second = [super::TROLL, super::MOUNTAIN];
    let (mut engine, _, mut driver, first, second) =
        crate::game::test_support::setup_battlefield(MatchId([205; 16]), &rows, &first, &second);
    driver.pass_holder(&mut engine);
    driver.commit(
        &mut engine,
        PlayerId(2),
        MagicCommand::ActivateManaAbility {
            activation: crate::ManaAbilityActivation {
                source: second[1],
                ability_ordinal: 0,
                mana_kind: None,
                sacrifice: None,
                counters_removed: None,
            },
        },
    );
    driver.commit(
        &mut engine,
        PlayerId(2),
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: second[0],
                ability_ordinal: 0,
            },
        },
    );
    let ability = *engine
        .objects_in(engine.location(ZoneKind::Stack, None))
        .last()
        .expect("regeneration ability");
    driver.resolve(&mut engine);
    assert!(engine.rules_query().object(ability).is_none());
    assert!(engine.state.last_known.latest_for(ability).is_some());
    while engine.project(PlayerId(1)).priority.holder != Some(PlayerId(1)) {
        driver.pass_holder(&mut engine);
    }
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ActivateManaAbility {
            activation: crate::ManaAbilityActivation {
                source: first[1],
                ability_ordinal: 0,
                mana_kind: None,
                sacrifice: None,
                counters_removed: None,
            },
        },
    );
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: first[0],
                ability_ordinal: 0,
            },
        },
    );
    for _ in 0..3 {
        if engine.pending_object_choice_decision().is_some() {
            break;
        }
        driver.pass_holder(&mut engine);
    }
    let pending = engine
        .pending_object_choice_decision()
        .expect("choose damage source");
    assert!(
        pending.choose(second[0]).is_some(),
        "the Troll remains an eligible source"
    );
    assert!(
        pending.choose(ability).is_none(),
        "resolved ability provenance is not a source"
    );
    for viewer in [PlayerId(1), PlayerId(2)] {
        let view = projected_view(&engine, viewer);
        if viewer == PlayerId(1) {
            let graph = view.recipient().graph();
            let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
                MatchId([206; 16]),
                [207; 32],
                engine.card_pack().clone(),
                graph,
                &truth(&engine, graph),
            )
            .expect("regeneration plus source-choice root");
            let (context, _) =
                Context::semantic_seed(&root, &bindings, viewer).expect("root context");
            assert_eq!(
                super::super::export(&root, &context).expect("root graph"),
                *graph
            );
            let rebuilt = HypotheticalPosition::new(root, 0, bindings);
            for answer in rebuilt.pending_answers(16).expect("source choices").choices {
                assert!(matches!(
                    rebuilt.fork_after_answer(&answer, 100_000).expect("resume"),
                    SimulationTransition::Complete { .. }
                ));
            }
        }
    }
}

#[test]
fn evaluated_source_choice_rebuilds_and_resumes() {
    let pack = crate::game::test_support::supported_playtest_pack();
    let sphere = pack.id_for_name("Dark Sphere").expect("sphere");
    let bears = pack.id_for_oracle(BEARS).expect("bears");
    let forest = pack.id_for_oracle(FOREST).expect("forest");
    let card = |definition, owner, zone| PuzzleCard {
        definition,
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut cards = vec![
        card(sphere, PlayerId(1), ZoneKind::Battlefield),
        card(bears, PlayerId(1), ZoneKind::Battlefield),
        card(bears, PlayerId(2), ZoneKind::Battlefield),
    ];
    cards.extend((0..10).map(|_| card(forest, PlayerId(1), ZoneKind::Library)));
    cards.extend((0..10).map(|_| card(forest, PlayerId(2), ZoneKind::Library)));
    let mut engine = MagicEngine::new_puzzle(
        MatchId([151; 16]),
        [152; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .expect("puzzle");
    let source = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .find(|object| engine.card_definition(*object) == Some(sphere))
        .expect("sphere in play");
    let submit = |engine: &mut MagicEngine, player: PlayerId, id, command| {
        engine.submit(
            MagicCommandMeta {
                match_id: engine.match_id(),
                command_id: ClientCommandId(id),
                actor: ActorId(u64::from(player.0)),
                player,
                base_revision: engine.state.revision,
                origin: CommandOrigin::Player,
            },
            command,
        )
    };
    assert!(matches!(
        submit(
            &mut engine,
            PlayerId(1),
            1,
            MagicCommand::ActivateAbility {
                activation: AbilityActivation {
                    source,
                    ability_ordinal: 0,
                },
            },
        ),
        MagicOutcome::Committed(_)
    ));
    assert!(matches!(
        submit(&mut engine, PlayerId(1), 2, MagicCommand::PassPriority),
        MagicOutcome::Committed(_)
    ));
    let outcome = submit(&mut engine, PlayerId(2), 3, MagicCommand::PassPriority);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    engine
        .pending_object_choice_decision()
        .expect("source decision");

    let viewer = PlayerId(1);
    let mut projection = crate::ViewerProjection::for_player_view(viewer, 7);
    crate::fault_capture::arm();
    let view = super::try_projected_view_with_projection(&engine, viewer, &mut projection)
        .unwrap_or_else(|error| {
            panic!(
                "source-choice view: {error:?}; {:?}",
                crate::fault_capture::notes()
            )
        });
    crate::fault_capture::disarm();
    let graph = view.recipient().graph();
    let choice = graph.pending_object_choice.as_ref().expect("source choice");
    assert_eq!(choice.origin, SemanticObjectChoiceOrigin::EvaluatedSource);
    assert_eq!(choice.candidates.len(), 3);
    assert_eq!(choice.retained_candidates.len(), 1);
    assert!(
        projected_view(&engine, PlayerId(2))
            .recipient()
            .graph()
            .pending_object_choice
            .is_none()
    );

    let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([153; 16]),
        [154; 32],
        engine.card_pack().clone(),
        graph,
        &truth(&engine, graph),
    )
    .expect("source-choice root");
    let (context, _) = Context::semantic_seed(&root, &bindings, viewer).expect("bound context");
    assert_eq!(
        super::super::export(&root, &context).expect("root graph"),
        *graph
    );
    let original = original_source_position(&engine, &projection, &bindings);
    let rebuilt = HypotheticalPosition::new(root, 2, bindings);
    let answers = original.pending_answers(16).expect("original answers");
    assert_eq!(rebuilt.pending_answers(16).expect("root answers"), answers);
    for answer in &answers.choices {
        let actual = original
            .fork_after_answer(answer, 1_000_000)
            .expect("original resume");
        let hypothetical = rebuilt
            .fork_after_answer(answer, 1_000_000)
            .expect("root resume");
        let (
            SimulationTransition::Complete {
                position: actual, ..
            },
            SimulationTransition::Complete {
                position: hypothetical,
                ..
            },
        ) = (actual, hypothetical)
        else {
            panic!("source answer did not complete")
        };
        assert_eq!(
            hypothetical
                .engine
                .semantic_reference_graph(viewer)
                .expect("root result"),
            actual
                .engine
                .semantic_reference_graph(viewer)
                .expect("original result")
        );
    }
    for mutation in 0..4 {
        let mut forged = graph.clone();
        let choice = forged.pending_object_choice.as_mut().expect("choice");
        match mutation {
            0 => choice.candidates.reverse(),
            1 => choice.retained_candidates.clear(),
            2 => {
                *choice.retained_candidates.values_mut().next().unwrap() =
                    crate::SemanticSnapshotHandle(u64::MAX);
            }
            _ => {
                let snapshot = *choice.retained_candidates.values().next().unwrap();
                let live = *choice
                    .candidates
                    .iter()
                    .find(|handle| !choice.retained_candidates.contains_key(handle))
                    .unwrap();
                choice.retained_candidates.clear();
                choice.retained_candidates.insert(live, snapshot);
            }
        }
        assert!(
            MagicEngine::from_semantic_graph_with_bindings(
                MatchId([155; 16]),
                [156; 32],
                engine.card_pack().clone(),
                &forged,
                &truth(&engine, graph),
            )
            .is_err()
        );
    }
}

fn original_source_position(
    engine: &MagicEngine,
    projection: &crate::ViewerProjection,
    rebuilt: &BTreeMap<crate::AnalysisHandle, vizier_core::ObjectId>,
) -> HypotheticalPosition {
    let unbound = HypotheticalPosition::new(engine.clone(), 1, BTreeMap::new());
    assert_eq!(
        unbound
            .pending_answers(16)
            .expect("native choices")
            .choices
            .len(),
        3
    );
    // Compare answers within one recipient namespace, not independently
    // allocated native and presentation handle sets.
    let bindings = rebuilt
        .keys()
        .map(|handle| {
            (
                *handle,
                projection
                    .resolve(handle.0)
                    .expect("issued choice identity"),
            )
        })
        .collect();
    HypotheticalPosition::new(engine.clone(), 1, bindings)
}

#[test]
fn evaluated_spell_source_choice_rebuilds_and_resumes() {
    let pack = crate::game::test_support::supported_playtest_pack();
    let spell = pack.id_for_name("Reverse Damage").expect("spell");
    let bears = pack.id_for_oracle(BEARS).expect("bears");
    let plains = pack.id_for_oracle(PLAINS).expect("plains");
    let forest = pack.id_for_oracle(FOREST).expect("forest");
    let card = |definition, owner, zone| PuzzleCard {
        definition,
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut cards = vec![
        card(spell, PlayerId(1), ZoneKind::Hand),
        card(bears, PlayerId(2), ZoneKind::Battlefield),
    ];
    cards.extend((0..3).map(|_| card(plains, PlayerId(1), ZoneKind::Battlefield)));
    cards.extend((0..10).map(|_| card(forest, PlayerId(1), ZoneKind::Library)));
    cards.extend((0..10).map(|_| card(forest, PlayerId(2), ZoneKind::Library)));
    let mut engine = MagicEngine::new_puzzle(
        MatchId([161; 16]),
        [162; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .expect("puzzle");
    let source = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    let submit = |engine: &mut MagicEngine, player: PlayerId, id, command| {
        engine.submit(
            MagicCommandMeta {
                match_id: engine.match_id(),
                command_id: ClientCommandId(id),
                actor: ActorId(u64::from(player.0)),
                player,
                base_revision: engine.state.revision,
                origin: CommandOrigin::Player,
            },
            command,
        )
    };
    let outcome = submit(
        &mut engine,
        PlayerId(1),
        1,
        MagicCommand::CastSpell { object: source },
    );
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("spell payment: {outcome:?}")
    };
    let outcome = submit(
        &mut engine,
        PlayerId(1),
        1,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::auto_pay(),
        },
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert!(matches!(
        submit(&mut engine, PlayerId(1), 2, MagicCommand::PassPriority),
        MagicOutcome::Committed(_)
    ));
    let outcome = submit(&mut engine, PlayerId(2), 3, MagicCommand::PassPriority);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    engine
        .pending_object_choice_decision()
        .expect("source decision");

    let viewer = PlayerId(1);
    let view = projected_view(&engine, viewer);
    let graph = view.recipient().graph();
    let choice = graph.pending_object_choice.as_ref().expect("source choice");
    assert_eq!(choice.origin, SemanticObjectChoiceOrigin::EvaluatedSource);
    assert!(matches!(
        choice.subject,
        SemanticPendingSubject::ResolutionSpell(_)
    ));
    assert_eq!(
        view.view()
            .object_choice
            .as_ref()
            .expect("visible choice")
            .candidates,
        choice
            .candidates
            .iter()
            .map(|handle| handle.0)
            .collect::<Vec<_>>()
    );
    assert!(
        projected_view(&engine, PlayerId(2))
            .recipient()
            .graph()
            .pending_object_choice
            .is_none()
    );
    let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([163; 16]),
        [164; 32],
        engine.card_pack().clone(),
        graph,
        &truth(&engine, graph),
    )
    .expect("source-choice root");
    let (context, _) = Context::semantic_seed(&root, &bindings, viewer).expect("bound context");
    assert_eq!(
        super::super::export(&root, &context).expect("root graph"),
        *graph
    );
    let original = HypotheticalPosition::new(engine.clone(), 1, BTreeMap::new());
    let rebuilt = HypotheticalPosition::new(root, 2, bindings);
    let answers = original.pending_answers(16).expect("original answers");
    assert_eq!(rebuilt.pending_answers(16).expect("root answers"), answers);
    let answer = answers.choices.first().expect("source answer");
    let actual = original
        .fork_after_answer(answer, 1_000_000)
        .expect("original resume");
    let hypothetical = rebuilt
        .fork_after_answer(answer, 1_000_000)
        .expect("root resume");
    let (
        SimulationTransition::Complete {
            position: actual, ..
        },
        SimulationTransition::Complete {
            position: hypothetical,
            ..
        },
    ) = (actual, hypothetical)
    else {
        panic!("spell source answer did not complete")
    };
    assert_eq!(
        hypothetical
            .engine
            .semantic_reference_graph(viewer)
            .expect("root result"),
        actual
            .engine
            .semantic_reference_graph(viewer)
            .expect("original result")
    );
    let mut forged = graph.clone();
    forged
        .pending_object_choice
        .as_mut()
        .expect("choice")
        .candidates
        .reverse();
    assert!(
        MagicEngine::from_semantic_graph_with_bindings(
            MatchId([165; 16]),
            [166; 32],
            engine.card_pack().clone(),
            &forged,
            &truth(&engine, graph),
        )
        .is_err()
    );
}
