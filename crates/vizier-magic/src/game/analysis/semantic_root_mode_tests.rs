//! Modal ability continuations retain recipient bindings across fresh roots.
use super::*;

const BALM: &str = "45a40b4c-1d37-4d87-adf1-abf0ea4c86b4";
const RELIC_BIND: &str = "35b9f327-d1f6-47d1-aefa-6f70f407b4bc";

#[test]
fn pending_activation_modes_build_an_independent_recipient_root() {
    let pack = crate::game::test_support::supported_playtest_pack();
    let balm = pack.id_for_oracle(BALM).expect("Balm");
    let forest = pack.id_for_oracle(FOREST).expect("Forest");
    let mut engine = MagicEngine::new_puzzle(
        MatchId([71; 16]),
        [71; 32],
        pack.clone(),
        &crate::PuzzleSetup {
            life: [20, 20],
            cards: [(balm, PlayerId(1)), (forest, PlayerId(1))]
                .into_iter()
                .map(|(definition, owner)| crate::PuzzleCard {
                    definition,
                    owner,
                    zone: ZoneKind::Battlefield,
                    tapped: false,
                    plus_one_counters: 0,
                    attached_to: None,
                })
                .collect(),
        },
    )
    .expect("engine");
    let source = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .find(|object| engine.card_definition(*object) == Some(balm))
        .expect("Balm source");
    let outcome = engine.submit(
        MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(1),
            actor: ActorId(1),
            player: PlayerId(1),
            base_revision: engine.state.revision,
            origin: CommandOrigin::Player,
        },
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
    );
    assert!(
        matches!(outcome, MagicOutcome::SuspendedModes(_)),
        "{outcome:?}"
    );
    let opponent = engine
        .semantic_reference_graph(PlayerId(2))
        .expect("opponent graph");
    assert!(opponent.pending && opponent.pending_modes.is_none());
    assert_mode_root(engine, pack, PlayerId(1), MatchId([72; 16]), [72; 32]);
    super::adventure_modes::assert_pending_adventure_round_trip();
}

#[test]
fn modes_without_a_target_stay_hidden_in_an_independent_recipient_root() {
    const CHARM: &str = "00000000-0000-4000-8000-000000007311";
    const BEAST: &str = "00000000-0000-4000-8000-000000007312";
    let pack = CardPack::from_json_lines(concat!(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000007311","name":"Generic Root Charm","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Choose one —\n• Destroy target artifact.\n• Destroy target creature."}"#,
        "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000007312","name":"Generic Root Beast","layout":"normal","mana_cost":"{0}","type_line":"Creature — Beast","oracle_text":"","power":"2","toughness":"2"}"#,
    ))
    .expect("pack");
    let place = |oracle, owner, zone| crate::PuzzleCard {
        definition: pack.id_for_oracle(oracle).expect("card"),
        owner: PlayerId(owner),
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut engine = MagicEngine::new_puzzle(
        MatchId([77; 16]),
        [77; 32],
        pack.clone(),
        &crate::PuzzleSetup {
            life: [20, 20],
            cards: vec![
                place(CHARM, 1, ZoneKind::Hand),
                place(BEAST, 2, ZoneKind::Battlefield),
            ],
        },
    )
    .expect("engine");
    let charm = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    let outcome = engine.submit(
        MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(1),
            actor: ActorId(1),
            player: PlayerId(1),
            base_revision: engine.state.revision,
            origin: CommandOrigin::Player,
        },
        MagicCommand::CastSpell { object: charm },
    );
    assert!(
        matches!(outcome, MagicOutcome::SuspendedModes(_)),
        "{outcome:?}"
    );
    let shown = |engine: &MagicEngine| {
        let view = projected_view(engine, PlayerId(1));
        view.view().mode.as_ref().expect("the modes").modes.clone()
    };
    let only = [crate::state::ModeId(2)];
    assert_eq!(shown(&engine), only, "no artifact to destroy");
    let other = projected_view(&engine, PlayerId(2));
    assert!(other.view().mode.is_none() && other.recipient().graph().pending_modes.is_none());

    let graph = engine
        .semantic_reference_graph(PlayerId(1))
        .expect("caster graph");
    let (root, _) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([78; 16]),
        [78; 32],
        pack.clone(),
        &graph,
        &truth(&engine, &graph),
    )
    .expect("independent root");
    assert_eq!(shown(&root), only);
    for modes in [vec![1], vec![2, 1], vec![]] {
        assert_changed_decision_rejected(
            &pack,
            &projected_view(&engine, PlayerId(1)),
            "decision.mode.options",
            |view| {
                let decision = view.mode.as_mut().expect("mode choice");
                decision.modes = modes.into_iter().map(crate::state::ModeId).collect();
                decision.maximum += 1;
            },
        );
    }
    assert_mode_root(engine, pack, PlayerId(1), MatchId([79; 16]), [79; 32]);
}

#[test]
fn pending_resolution_ability_modes_build_an_independent_recipient_root() {
    let pack = crate::game::test_support::supported_playtest_pack();
    let relic = pack.id_for_oracle(RELIC_BIND).expect("Relic Bind");
    let pearl = pack.id_for_oracle(MOX_PEARL).expect("Mox Pearl");
    let mut engine = MagicEngine::new_puzzle(
        MatchId([73; 16]),
        [73; 32],
        pack.clone(),
        &crate::PuzzleSetup {
            life: [20, 20],
            cards: vec![
                crate::PuzzleCard {
                    definition: pearl,
                    owner: PlayerId(1),
                    zone: ZoneKind::Battlefield,
                    tapped: false,
                    plus_one_counters: 0,
                    attached_to: None,
                },
                crate::PuzzleCard {
                    definition: relic,
                    owner: PlayerId(2),
                    zone: ZoneKind::Battlefield,
                    tapped: false,
                    plus_one_counters: 0,
                    attached_to: Some(0),
                },
            ],
        },
    )
    .expect("engine");
    let source = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .find(|object| engine.card_definition(*object) == Some(pearl))
        .expect("Mox Pearl source");
    let mut command_id = 1;
    let outcome = engine.submit(
        MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(command_id),
            actor: ActorId(1),
            player: PlayerId(1),
            base_revision: engine.state.revision,
            origin: CommandOrigin::Player,
        },
        MagicCommand::ActivateManaAbility {
            activation: crate::ManaAbilityActivation {
                source,
                ability_ordinal: 0,
                mana_kind: None,
                sacrifice: None,
                counters_removed: None,
            },
        },
    );
    assert!(
        matches!(
            outcome,
            MagicOutcome::Committed(_) | MagicOutcome::SuspendedModes(_)
        ),
        "{outcome:?}"
    );
    for _ in 0..4 {
        if engine.pending_mode_decision().is_some() {
            break;
        }
        let holder = engine.priority_holder().expect("upkeep priority");
        command_id += 1;
        let outcome = engine.submit(
            MagicCommandMeta {
                match_id: engine.match_id(),
                command_id: ClientCommandId(command_id),
                actor: ActorId(u64::from(holder.0)),
                player: holder,
                base_revision: engine.state.revision,
                origin: CommandOrigin::Player,
            },
            MagicCommand::PassPriority,
        );
        assert!(
            matches!(
                outcome,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedModes(_)
            ),
            "{outcome:?}"
        );
    }
    assert!(engine.pending_mode_decision().is_some());
    assert_mode_root(
        engine.clone(),
        pack,
        PlayerId(2),
        MatchId([74; 16]),
        [74; 32],
    );
    let opponent = engine
        .semantic_reference_graph(PlayerId(1))
        .expect("opponent graph");
    assert!(matches!(
        opponent.pending_modes.as_ref().map(|modes| modes.subject),
        Some(crate::SemanticPendingSubject::ResolutionAbility(_))
    ));
    assert_public_mode_wait(&engine, PlayerId(1));
}

fn assert_public_mode_wait(engine: &MagicEngine, viewer: PlayerId) {
    let player = projected_view(engine, viewer);
    let graph = player.recipient().graph();
    assert!(player.view().mode.is_none());
    assert!(player.decision_parent().is_none());
    let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([76; 16]),
        [76; 32],
        engine.pack.clone(),
        graph,
        &truth(engine, graph),
    )
    .expect("waiting recipient's public mode root");
    let (context, _) =
        super::super::super::simulation_actions::Context::semantic_seed(&root, &bindings, viewer)
            .expect("bound root context");
    assert_eq!(super::super::export(&root, &context).unwrap(), *graph);
    let rebuilt = HypotheticalPosition::new(root, 76, bindings);
    let original = HypotheticalPosition::new(engine.clone(), 73, BTreeMap::new());
    let answers = original.pending_answers(16).unwrap();
    assert_eq!(rebuilt.pending_answers(16).unwrap(), answers);
    for answer in answers.choices {
        let SimulationTransition::Complete {
            position: actual, ..
        } = original.fork_after_answer(&answer, 100_000).unwrap()
        else {
            panic!("original mode answer")
        };
        let SimulationTransition::Complete {
            position: restored, ..
        } = rebuilt.fork_after_answer(&answer, 100_000).unwrap()
        else {
            panic!("rebuilt mode answer")
        };
        let expected = projected_view(&actual.engine, viewer);
        let waiting = projected_view(&restored.engine, viewer);
        assert_eq!(waiting.recipient().graph(), expected.recipient().graph());
        // Target selections after this public mode belong to the chooser.
        assert!(waiting.view().mode.is_none());
        assert!(waiting.view().decision.is_none());
        assert!(waiting.decision_parent().is_none());
    }
}

fn assert_mode_root(
    engine: MagicEngine,
    pack: CardPack,
    viewer: PlayerId,
    root_match: MatchId,
    root_seed: [u8; 32],
) {
    let graph = engine.semantic_reference_graph(viewer).expect("graph");
    let modes = graph.pending_modes.as_ref().expect("mode continuation");
    assert_changed_decision_rejected(
        &pack,
        &projected_view(&engine, viewer),
        "decision.mode.options",
        |view| {
            let decision = view.mode.as_mut().expect("mode choice");
            decision.minimum = decision.minimum.wrapping_add(1);
        },
    );
    match modes.subject {
        crate::SemanticPendingSubject::ActivatedAbility { source, .. } => {
            assert!(graph.battlefield.iter().any(|row| row.handle == source));
        }
        crate::SemanticPendingSubject::ResolutionAbility(handle) => {
            assert!(
                graph
                    .stack
                    .iter()
                    .any(|row| row.object == handle && row.spell.is_none())
            );
        }
        crate::SemanticPendingSubject::Cast(handle) => {
            assert!(graph.recipient_hand.iter().any(|row| row.handle == handle));
        }
        crate::SemanticPendingSubject::CastBack(_)
        | crate::SemanticPendingSubject::CastFace { .. }
        | crate::SemanticPendingSubject::ResolutionSpell(_)
        | crate::SemanticPendingSubject::ReturnEntry(_)
        | crate::SemanticPendingSubject::RetainedResolutionAbility(_)
        | crate::SemanticPendingSubject::SpecialAction(_)
        | crate::SemanticPendingSubject::CombatDeclaration
        | crate::SemanticPendingSubject::TurnBoundary => panic!("ability mode subject"),
    }
    let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
        root_match,
        root_seed,
        pack,
        &graph,
        &truth(&engine, &graph),
    )
    .expect("independent root");
    assert_eq!(
        root.semantic_reference_graph(viewer).expect("root graph"),
        graph
    );
    let original = HypotheticalPosition::new(engine, 71, BTreeMap::new());
    let rebuilt = HypotheticalPosition::new(root, 72, bindings);
    let answers = rebuilt.pending_answers(16).expect("root answers");
    assert_eq!(
        answers,
        original.pending_answers(16).expect("original answers")
    );
    for answer in answers.choices {
        let SimulationTransition::Complete {
            position: actual, ..
        } = original
            .fork_after_answer(&answer, 100_000)
            .expect("original answer")
        else {
            panic!("original mode answer did not complete")
        };
        let SimulationTransition::Complete {
            position: hypothetical,
            ..
        } = rebuilt
            .fork_after_answer(&answer, 100_000)
            .expect("root answer")
        else {
            panic!("root mode answer did not complete")
        };
        let root_graph = hypothetical
            .engine
            .semantic_reference_graph(viewer)
            .expect("root result");
        assert_eq!(
            root_graph,
            actual
                .engine
                .semantic_reference_graph(viewer)
                .expect("original result")
        );
        if matches!(
            modes.subject,
            crate::SemanticPendingSubject::ResolutionAbility(_)
        ) {
            assert!(root_graph.pending_targets.is_some());
            assert_target_root(&actual, viewer, &root_graph);
        }
    }
}

fn assert_target_root(
    actual: &HypotheticalPosition,
    viewer: PlayerId,
    graph: &crate::SemanticReferenceGraph,
) {
    let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([75; 16]),
        [75; 32],
        actual.engine.pack.clone(),
        graph,
        &truth(&actual.engine, graph),
    )
    .expect("target-stage root");
    assert_eq!(
        root.semantic_reference_graph(viewer).expect("target graph"),
        *graph
    );
    let rebuilt = HypotheticalPosition::new(root, 75, bindings);
    assert_eq!(
        rebuilt.pending_answers(16).expect("target-stage answers"),
        actual.pending_answers(16).expect("original target answers")
    );
}
