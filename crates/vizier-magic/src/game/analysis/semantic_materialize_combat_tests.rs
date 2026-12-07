use super::*;
use crate::state::{MagicEventKind, RuleTag, RulesSource};

#[test]
fn semantic_starting_resources_survive_real_combat_life_changes() {
    let (mut live, [attacker, _]) = battle();
    let meta = MagicCommandMeta {
        match_id: live.match_id(),
        command_id: ClientCommandId(90_000),
        actor: ActorId(1),
        player: PlayerId(1),
        base_revision: live.state.revision,
        origin: CommandOrigin::System,
    };
    assert!(matches!(
        live.commit(
            meta,
            RulesSource::Rule(RuleTag(104)),
            vec![MagicEventKind::LifeChanged {
                game: live.state.active_game_id(),
                player: PlayerId(2),
                before: 20.into(),
                after: 3.into(),
            }]
        ),
        MagicOutcome::Committed(_)
    ));
    pass_window(&mut live);
    pass_window(&mut live);
    commit(
        &mut live,
        PlayerId(1),
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: vec![attacker],
            defender: PlayerId(2),
            bands: Vec::new(),
        },
    );
    pass_window(&mut live);
    commit(
        &mut live,
        PlayerId(2),
        MagicCommand::DeclareBlockers { blocks: Vec::new() },
    );
    let resources = live.simulation_starting_life(PlayerId(1)).unwrap();
    let root = ObservedSimulationPosition::import(
        live.pack.clone(),
        live.observe_for_simulation(PlayerId(1)).unwrap(),
    )
    .unwrap();
    let mut rebuilt = root
        .materialize_with_starting_life(&true_hypothesis(&live, PlayerId(1), 84), &resources)
        .unwrap();
    for _ in 0..2 {
        let player = rebuilt.actor();
        let action = SimulationAction {
            player,
            kind: SimulationActionKind::Pass,
        };
        let crate::SemanticTransition::Complete { position, .. } =
            rebuilt.fork_after(&action, 4096).unwrap()
        else {
            panic!("work limit")
        };
        rebuilt = *position;
    }
    pass_window(&mut live);
    assert_eq!(live.player(PlayerId(2)).unwrap().life.get(), 1);
    assert_eq!(
        rebuilt
            .observe(PlayerId(1))
            .unwrap()
            .players
            .iter()
            .find(|player| player.id == PlayerId(2))
            .unwrap()
            .life,
        1
    );
    assert_eq!(rebuilt.starting_life(PlayerId(1)).unwrap(), resources);
    assert_eq!(
        resources,
        vec![(PlayerId(1), 20.into()), (PlayerId(2), 20.into())]
    );
}
