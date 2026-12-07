//! Opening-scenario smoke checks without process-global environment changes.
use super::*;

fn config<'a>(pack: &'a CardPack, decks: &'a BTreeMap<PlayerId, Vec<CardDefId>>) -> GameConfig<'a> {
    GameConfig {
        pack,
        decks,
        seed: 42,
        max_decisions: 4,
        worlds: 1,
        limits: crate::limits(32, 1),
        seat_nodes: [None, None],
        seat_step_horizon: [false, false],
        seat_search: Default::default(),
        capture: false,
        capture_stride: 1,
        disclose: Disclosure::Undisclosed,
        max_turns: 1,
        max_seconds: 1.0,
        trace: false,
        omniscient: false,
    }
}

#[test]
fn opening_scenario_adds_distinct_copies_without_consuming_registered_decks() {
    let pack = CardPack::from_artifact(crate::PACK).expect("pinned pack");
    let decks = BTreeMap::from([
        (
            PlayerId(1),
            crate::decks::VANILLA_WHITE.resolve(&pack).expect("white"),
        ),
        (
            PlayerId(2),
            crate::decks::VANILLA_GREEN.resolve(&pack).expect("green"),
        ),
    ]);
    let config = config(&pack, &decks);
    for count in [0, 2] {
        let engine =
            opening_scenario(&config, ([42; 16], [42; 32]), count).expect("opening scenario");
        let view = engine.project(PlayerId(1));
        assert_eq!(view.battlefield.len(), 2 * count);
        for player in PLAYERS {
            let resources = view.players.iter().find(|row| row.id == player).unwrap();
            assert_eq!(resources.hand_size, 7);
            assert_eq!(resources.library_size, 33);
            let mut definitions = std::collections::BTreeSet::new();
            for permanent in view.battlefield.iter().filter(|row| row.owner == player) {
                let vizier_magic::VisiblePermanentDefinition::Card(definition) =
                    permanent.definition
                else {
                    panic!("scenario must create physical cards");
                };
                assert!(definitions.insert(definition), "distinct setup copies");
                assert!(decks[&player].contains(&definition));
                assert!(!pack.is_land(definition));
                assert!(!pack.is_aura(definition));
            }
            assert_eq!(definitions.len(), count);
        }
    }
}
