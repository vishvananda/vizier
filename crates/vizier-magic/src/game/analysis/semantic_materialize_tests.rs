use super::*;
use crate::state::{GameInt, MagicEventKind, RuleTag, RulesSource, TopologyDescriptor};

fn source(twin: bool) -> MagicEngine {
    let pack = crate::game::test_support::oracle_fixture_pack(CARDS);
    let forest = pack.id_for_oracle(FOREST).unwrap();
    let bears = pack.id_for_oracle(BEARS).unwrap();
    let mut deck = vec![forest, bears, forest, forest, bears, bears, forest];
    if twin {
        deck.reverse();
    }
    let mut topology =
        TopologyDescriptor::standard_two_player([PlayerId(1), PlayerId(2)], 10.into());
    topology.players[1].starting_life = 17.into();
    let mut engine = MagicEngine::new_with_topology(
        MatchId([81; 16]),
        [81; 32],
        pack,
        &topology,
        vec![(PlayerId(1), deck.clone()), (PlayerId(2), deck)],
        3,
    )
    .unwrap();
    let game = engine.state.active_game_id();
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(100),
        actor: ActorId(1),
        player: PlayerId(1),
        base_revision: engine.state.revision,
        origin: CommandOrigin::System,
    };
    assert!(matches!(
        engine.commit(
            meta,
            RulesSource::Rule(RuleTag(104)),
            vec![
                MagicEventKind::LifeChanged {
                    game,
                    player: PlayerId(1),
                    before: 10.into(),
                    after: 4.into()
                },
                MagicEventKind::LifeChanged {
                    game,
                    player: PlayerId(2),
                    before: 17.into(),
                    after: 23.into()
                },
            ]
        ),
        MagicOutcome::Committed(_)
    ));
    engine
}

#[test]
fn semantic_materialization_preserves_original_and_current_life_separately() {
    let expected = vec![
        (PlayerId(1), GameInt::new(10)),
        (PlayerId(2), GameInt::new(17)),
    ];
    for twin in [false, true] {
        let live = source(twin);
        let before = live.serialization_record();
        for viewer in [PlayerId(1), PlayerId(2)] {
            let resources = live.simulation_starting_life(viewer).unwrap();
            assert_eq!(resources, expected);
            let observation = live.observe_for_simulation(viewer).unwrap();
            let root = ObservedSimulationPosition::import(live.pack.clone(), observation).unwrap();
            let hypothesis = true_hypothesis(&live, viewer, 82);
            let mut reversed = resources.clone();
            reversed.reverse();
            let rebuilt = root
                .materialize_with_starting_life(&hypothesis, &reversed)
                .unwrap();
            for recipient in [PlayerId(1), PlayerId(2)] {
                assert_eq!(rebuilt.starting_life(recipient).unwrap(), expected);
                let current = rebuilt
                    .observe(recipient)
                    .unwrap()
                    .players
                    .iter()
                    .map(|player| (player.id, player.life))
                    .collect::<Vec<_>>();
                assert_eq!(current, vec![(PlayerId(1), 4), (PlayerId(2), 23)]);
            }
            // V8 remains frozen; only the explicit native path supplies the extra fact.
            let legacy = root.materialize(&hypothesis).unwrap();
            assert_eq!(
                legacy.engine.simulation_starting_life(viewer).unwrap(),
                vec![(PlayerId(1), 4.into()), (PlayerId(2), 23.into())]
            );
        }
        assert_eq!(live.serialization_record(), before);
    }
}

#[test]
fn semantic_materialization_rejects_missing_ambiguous_or_invalid_setup_facts() {
    let live = source(false);
    let root = ObservedSimulationPosition::import(
        live.pack.clone(),
        live.observe_for_simulation(PlayerId(1)).unwrap(),
    )
    .unwrap();
    let hypothesis = true_hypothesis(&live, PlayerId(1), 83);
    let before = live.serialization_record();
    for resources in [
        vec![],
        vec![(PlayerId(1), 10.into())],
        vec![(PlayerId(1), 10.into()), (PlayerId(1), 17.into())],
        vec![(PlayerId(1), 10.into()), (PlayerId(99), 17.into())],
        vec![(PlayerId(1), 0.into()), (PlayerId(2), 17.into())],
    ] {
        assert!(
            root.materialize_with_starting_life(&hypothesis, &resources)
                .is_err()
        );
    }
    assert!(live.simulation_starting_life(PlayerId(99)).is_err());
    assert_eq!(live.serialization_record(), before);
}
