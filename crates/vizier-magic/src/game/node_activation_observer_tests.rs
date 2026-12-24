//! Activation observers distinguish the activator, controller and mana abilities.
use super::test_support::{Driver, assert_recipient_roots, node_fixture_pack, object_in};
use crate::state::ZoneKind;
use crate::{
    AbilityActivation, MagicCommand, MagicEngine, ManaAbilityActivation, PuzzleCard, PuzzleSetup,
};
use vizier_core::{MatchId, PlayerId};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SHAMAN: &str = "8593e899-8e6f-4d40-96ab-98788b3d9486";
const OBSERVER: &str = "00000000-0000-4000-8000-00000000c331";
const ACTIVATOR: &str = "00000000-0000-4000-8000-00000000c332";
const LAND: &str = "00000000-0000-4000-8000-00000000c333";
const OPPONENT: &str = "00000000-0000-4000-8000-00000000c335";

fn fixture(observer: &str) -> (MagicEngine, Driver) {
    let source = format!(
        concat!(
            r#"{{"oracle_id":"{}","name":"Burning-Tree Shaman","layout":"normal","mana_cost":"{{1}}{{R}}{{G}}","type_line":"Creature — Centaur Shaman","oracle_text":"Whenever a player activates an ability that isn't a mana ability, this creature deals 1 damage to that player.","power":"3","toughness":"4","colors":["G","R"],"keywords":[]}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Activation Observer","layout":"normal","type_line":"Enchantment","mana_cost":"{{0}}","oracle_text":"Whenever a player activates an ability that isn't a mana ability, you gain 1 life."}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Activation Probe","layout":"normal","type_line":"Artifact","mana_cost":"{{0}}","oracle_text":"{{0}}: You gain 1 life."}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Blue Land Probe","layout":"normal","type_line":"Land","oracle_text":"{{T}}: Add {{U}}."}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Opponent Activation Observer","layout":"normal","type_line":"Enchantment","mana_cost":"{{0}}","oracle_text":"Whenever an opponent activates an ability that isn't a mana ability, you gain 1 life."}}"#
        ),
        SHAMAN, OBSERVER, ACTIVATOR, LAND, OPPONENT
    );
    let pack = node_fixture_pack(&source);
    let place = |id, owner, zone| PuzzleCard {
        definition: pack.id_for_oracle(id).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut cards = vec![
        place(observer, B, ZoneKind::Battlefield),
        place(ACTIVATOR, A, ZoneKind::Battlefield),
        place(ACTIVATOR, B, ZoneKind::Battlefield),
        place(LAND, A, ZoneKind::Battlefield),
    ];
    for player in [A, B] {
        cards.extend((0..3).map(|_| place(ACTIVATOR, player, ZoneKind::Library)));
    }
    let mut engine = MagicEngine::new_puzzle(
        MatchId([134; 16]),
        [134; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    (engine, driver)
}

fn activator(engine: &MagicEngine, player: PlayerId) -> vizier_core::ObjectId {
    let definition = engine.card_pack().id_for_oracle(ACTIVATOR).unwrap();
    engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .find(|object| {
            engine.card_definition(*object) == Some(definition)
                && engine.controller(*object) == Some(player)
        })
        .unwrap()
}

#[test]
fn printed_nonmana_observer_tracks_the_actual_activator() {
    let (mut engine, mut driver) = fixture(SHAMAN);
    let land = object_in(&engine, None, ZoneKind::Battlefield, LAND);
    driver.commit(
        &mut engine,
        A,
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
    assert!(
        engine.stack_objects().is_empty(),
        "mana ability must not trigger"
    );
    for actor in [A, B] {
        if actor == B {
            driver.commit(&mut engine, A, MagicCommand::PassPriority);
        }
        let source = activator(&engine, actor);
        driver.commit(
            &mut engine,
            actor,
            MagicCommand::ActivateAbility {
                activation: AbilityActivation {
                    source,
                    ability_ordinal: 0,
                },
            },
        );
        assert_eq!(engine.stack_objects().len(), 2);
        driver.checkpoint(&engine);
        assert_recipient_roots(&engine);
        driver.resolve(&mut engine);
        assert_eq!(engine.player(actor).unwrap().life.get(), 19);
        driver.resolve(&mut engine);
        assert_eq!(engine.player(actor).unwrap().life.get(), 20);
        assert_recipient_roots(&engine);
    }
}

#[test]
fn observer_controller_is_not_confused_with_the_activator() {
    let (mut engine, mut driver) = fixture(OBSERVER);
    let source = activator(&engine, A);
    driver.commit(
        &mut engine,
        A,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
    );
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
    driver.resolve(&mut engine);
    assert_eq!(engine.player(A).unwrap().life.get(), 20);
    assert_eq!(engine.player(B).unwrap().life.get(), 21);
    assert_recipient_roots(&engine);
}

#[test]
fn activation_player_scope_distinguishes_opponents() {
    let (mut engine, mut driver) = fixture(OPPONENT);
    for actor in [A, B] {
        if actor == B {
            driver.commit(&mut engine, A, MagicCommand::PassPriority);
        }
        let before = engine.player(B).unwrap().life.get();
        let source = activator(&engine, actor);
        driver.commit(
            &mut engine,
            actor,
            MagicCommand::ActivateAbility {
                activation: AbilityActivation {
                    source,
                    ability_ordinal: 0,
                },
            },
        );
        let triggered = actor == A;
        assert_eq!(engine.stack_objects().len(), if triggered { 2 } else { 1 });
        driver.checkpoint(&engine);
        assert_recipient_roots(&engine);
        if triggered {
            driver.resolve(&mut engine);
            assert_eq!(engine.player(B).unwrap().life.get(), before + 1);
        }
        driver.resolve(&mut engine);
        assert_recipient_roots(&engine);
    }
}
