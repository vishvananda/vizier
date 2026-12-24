//! Observers of player events: one tap watcher among a thousand permanents
//! that watch nothing (rules 106.12a and 603.2), and a watcher of a player who
//! leaves a game of three (rules 104.3a and 800.4a).
use super::{
    CardPack, MagicCommand, MagicEngine, MagicOutcome, MatchId, PlayerId, ZoneKind, meta, object_in,
};
use crate::ManaAbilityActivation;
use crate::game::test_support::{crowded_engine, move_to_zone, settled_permanent};
use crate::state::{PlayerTopology, SeatId, TopologyDescriptor};

const WATCHER: &str = "00000000-0000-4000-8000-000000006321";
const LAND: &str = "00000000-0000-4000-8000-000000006322";
const BYSTANDER: &str = "00000000-0000-4000-8000-000000006323";
const CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000006321","name":"Generic Scald Watcher","layout":"normal","type_line":"Enchantment","oracle_text":"Whenever a player taps an Island for mana, this enchantment deals 1 damage to that player.","keywords":[]}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000006322","name":"Generic Island","layout":"normal","type_line":"Land — Island","oracle_text":"{T}: Add {U}.","keywords":[]}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000006323","name":"Generic Bystander","layout":"normal","type_line":"Creature","power":"3","toughness":"3","oracle_text":"","keywords":[]}"#,
);

#[test]
fn one_tap_watcher_among_a_thousand_others_triggers_once() {
    let pack = CardPack::from_json_lines(CARDS).unwrap();
    let group = |oracle, count| {
        let definition = pack.id_for_oracle(oracle).unwrap();
        (definition, ZoneKind::Battlefield, count)
    };
    let groups = [group(WATCHER, 1), group(LAND, 1), group(BYSTANDER, 1_000)];
    let mut engine = crowded_engine(MatchId([66; 16]), pack, &groups);
    let land = object_in(&engine, None, ZoneKind::Battlefield, LAND);
    let mana = engine.submit(
        meta(&engine, PlayerId(1), 1),
        MagicCommand::ActivateManaAbility {
            activation: ManaAbilityActivation {
                source: land,
                ability_ordinal: 0,
                mana_kind: None,
                sacrifice: None,
                counters_removed: None,
            },
        },
    );
    assert!(matches!(mana, MagicOutcome::Committed(_)), "{mana:?}");
    // The one trigger of the watcher.
    assert_eq!(engine.project(PlayerId(1)).stack.len(), 1);
}

#[test]
fn a_player_who_concedes_triggers_the_watcher_of_lost_games() {
    let cards = r#"{"oracle_id":"00000000-0000-4000-8000-000000006324","name":"Generic Mourner","layout":"normal","type_line":"Enchantment","oracle_text":"Whenever a player loses the game, you gain 1 life.","keywords":[]}"#;
    let pack = CardPack::from_json_lines(cards).unwrap();
    let watcher = pack
        .id_for_oracle("00000000-0000-4000-8000-000000006324")
        .unwrap();
    // A third player keeps the game going.
    let players = [PlayerId(1), PlayerId(2), PlayerId(3)];
    let topology = TopologyDescriptor {
        players: players
            .into_iter()
            .zip(0..)
            .map(|(player, seat)| PlayerTopology {
                seat: SeatId(seat),
                player,
                starting_life: 20_i64.into(),
            })
            .collect(),
        teams: Vec::new(),
        active_player: PlayerId(1),
        enabled_shared_zones: std::collections::BTreeSet::from([
            ZoneKind::Battlefield,
            ZoneKind::Exile,
            ZoneKind::Command,
        ]),
    };
    let decks = players
        .into_iter()
        .map(|player| (player, vec![watcher]))
        .collect();
    let mut engine =
        MagicEngine::new_with_topology(MatchId([67; 16]), [67; 32], pack, &topology, decks, 0)
            .unwrap();
    let library = engine.location(ZoneKind::Library, Some(PlayerId(1)));
    let card = engine.objects_in(library)[0];
    let role = settled_permanent(&engine, PlayerId(1));
    move_to_zone(
        &mut engine,
        card,
        ZoneKind::Battlefield,
        None,
        role,
        900_000,
    );
    let left = engine.submit(meta(&engine, PlayerId(2), 1), MagicCommand::Concede);
    assert!(matches!(left, MagicOutcome::Committed(_)), "{left:?}");
    assert_eq!(engine.project(PlayerId(1)).stack.len(), 1);
}
