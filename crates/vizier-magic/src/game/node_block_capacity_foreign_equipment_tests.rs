//! Equipment controlled by another player still contributes to block capacity.
use super::test_support::{
    Driver, FOREST, assert_recipient_roots, engine_with_cardpack_and_opening, node_fixture_pack,
    object_in, play_land,
};
use crate::state::ZoneKind;
use crate::{
    AbilityActivation, BlockAssignment, CommandRejection, MagicCommand, MagicEngine, MagicOutcome,
    Target,
};
use vizier_core::{MatchId, ObjectId, PlayerId};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const LEGION: &str = "338ad8c4-c89f-4e78-be28-7224fac0fd0f";
const SWORD: &str = "e842a4e5-ea0b-43ae-9ed8-93e30f4e7b8a";
const CONTROL: &str = "cd0d7141-46d2-4aa3-bc77-6b3b4513803e";
const NATURALIZE: &str = "bdb3ca68-ec1f-4e16-81cc-d23f8f52c728";
const MEMNITE: &str = "7663ac7c-1de3-4250-b96a-fae9dbd66a27";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";

fn pack() -> crate::CardPack {
    let cards = [
        serde_json::json!({"oracle_id":LEGION,"name":"Kemba's Legion","layout":"normal","mana_cost":"{5}{W}{W}","type_line":"Creature — Cat Soldier","power":"4","toughness":"6","oracle_text":"Vigilance\nThis creature can block an additional creature each combat for each Equipment attached to this creature.","keywords":["Vigilance"]}),
        serde_json::json!({"oracle_id":SWORD,"name":"Short Sword","layout":"normal","mana_cost":"{1}","type_line":"Artifact — Equipment","oracle_text":"Equipped creature gets +1/+1.\nEquip {1} ({1}: Attach to target creature you control. Equip only as a sorcery.)","keywords":["Equip"]}),
        serde_json::json!({"oracle_id":CONTROL,"name":"Control Magic","layout":"normal","mana_cost":"{2}{U}{U}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nYou control enchanted creature.","keywords":["Enchant"]}),
        serde_json::json!({"oracle_id":NATURALIZE,"name":"Naturalize","layout":"normal","mana_cost":"{1}{G}","type_line":"Instant","oracle_text":"Destroy target artifact or enchantment."}),
        serde_json::json!({"oracle_id":MEMNITE,"name":"Memnite","layout":"normal","mana_cost":"{0}","type_line":"Artifact Creature — Construct","power":"1","toughness":"1","oracle_text":""}),
        serde_json::json!({"oracle_id":PLAINS,"name":"Plains","layout":"normal","type_line":"Basic Land — Plains","oracle_text":"({T}: Add {W}.)"}),
        serde_json::json!({"oracle_id":ISLAND,"name":"Island","layout":"normal","type_line":"Basic Land — Island","oracle_text":"({T}: Add {U}.)"}),
        serde_json::json!({"oracle_id":FOREST,"name":"Forest","layout":"normal","type_line":"Basic Land — Forest","oracle_text":"({T}: Add {G}.)"}),
    ]
    .iter()
    .map(ToString::to_string)
    .collect::<Vec<_>>()
    .join("\n");
    node_fixture_pack(&cards)
}

fn float_from(
    engine: &mut MagicEngine,
    driver: &mut Driver,
    player: PlayerId,
    land: &str,
    n: usize,
) {
    let definition = engine.card_pack().id_for_oracle(land).unwrap();
    let sources = engine
        .available_mana_abilities(player)
        .into_iter()
        .filter(|ability| engine.card_definition(ability.source) == Some(definition))
        .take(n)
        .collect::<Vec<_>>();
    assert_eq!(sources.len(), n);
    for activation in sources {
        driver.commit(
            engine,
            player,
            MagicCommand::ActivateManaAbility { activation },
        );
    }
}

fn cast(engine: &mut MagicEngine, driver: &mut Driver, player: PlayerId, oracle: &str) {
    let object = object_in(engine, Some(player), ZoneKind::Hand, oracle);
    driver.commit(engine, player, MagicCommand::CastSpell { object });
    driver.resolve(engine);
}

fn targeted(
    engine: &mut MagicEngine,
    driver: &mut Driver,
    player: PlayerId,
    command: MagicCommand,
    target: ObjectId,
) {
    let outcome = driver.submit(engine, player, command, String::new());
    let MagicOutcome::Suspended(choice) = outcome else {
        panic!("target choice: {outcome:?}");
    };
    assert_recipient_roots(engine);
    driver.commit(
        engine,
        player,
        choice.choose_single(Target::Object(target)).unwrap(),
    );
    driver.resolve(engine);
}

fn attached(engine: &MagicEngine, equipment: ObjectId, creature: ObjectId) -> bool {
    engine
        .state
        .attachment_sources(engine.state.active_game_id(), creature)
        .unwrap()
        .contains(&equipment)
}

fn setup() -> (MagicEngine, Driver, ObjectId, ObjectId, Vec<ObjectId>) {
    // Decks are bottom-to-top; A skips the first draw. The top six library
    // cards are Plains, then Forest, then Naturalize.
    let mut first = vec![PLAINS; 12];
    first.extend([NATURALIZE, FOREST]);
    first.extend([PLAINS; 6]);
    first.extend([LEGION, SWORD, MEMNITE, MEMNITE, MEMNITE, PLAINS, PLAINS]);
    let mut second = vec![ISLAND; 20];
    second.extend([CONTROL, ISLAND, ISLAND, ISLAND, ISLAND, ISLAND, ISLAND]);
    let mut engine =
        engine_with_cardpack_and_opening(MatchId([146; 16]), pack(), &first, &second, 7);
    let mut driver = Driver::new();
    assert_recipient_roots(&engine);
    let mut blocker = None;
    let mut sword = None;
    for turn in 1..=8 {
        driver.enter_main(&mut engine);
        play_land(
            &mut engine,
            &mut driver,
            A,
            if turn == 8 { FOREST } else { PLAINS },
        );
        if turn == 1 {
            for _ in 0..3 {
                cast(&mut engine, &mut driver, A, MEMNITE);
            }
        }
        if turn == 2 {
            float_from(&mut engine, &mut driver, A, PLAINS, 1);
            cast(&mut engine, &mut driver, A, SWORD);
            sword = Some(object_in(&engine, None, ZoneKind::Battlefield, SWORD));
        }
        if turn == 7 {
            float_from(&mut engine, &mut driver, A, PLAINS, 7);
            cast(&mut engine, &mut driver, A, LEGION);
            blocker = Some(object_in(&engine, None, ZoneKind::Battlefield, LEGION));
        }
        if turn == 8 {
            let blocker = blocker.unwrap();
            let sword = sword.unwrap();
            float_from(&mut engine, &mut driver, A, PLAINS, 1);
            targeted(
                &mut engine,
                &mut driver,
                A,
                MagicCommand::ActivateAbility {
                    activation: AbilityActivation {
                        source: sword,
                        ability_ordinal: 1,
                    },
                },
                blocker,
            );
            assert!(attached(&engine, sword, blocker));
            assert_eq!(engine.block_capacity(blocker), 2);
            assert_recipient_roots(&engine);
        }
        driver.finish_turn(&mut engine);
        driver.enter_main(&mut engine);
        play_land(&mut engine, &mut driver, B, ISLAND);
        if turn == 8 {
            float_from(&mut engine, &mut driver, B, ISLAND, 4);
            let control = object_in(&engine, Some(B), ZoneKind::Hand, CONTROL);
            targeted(
                &mut engine,
                &mut driver,
                B,
                MagicCommand::CastSpell { object: control },
                blocker.unwrap(),
            );
            let blocker = blocker.unwrap();
            let sword = sword.unwrap();
            assert_eq!(engine.owner(blocker), Some(A));
            assert_eq!(engine.controller(blocker), Some(B));
            assert_eq!(engine.owner(sword), Some(A));
            assert_eq!(engine.controller(sword), Some(A));
            assert!(attached(&engine, sword, blocker));
            assert_eq!(engine.block_capacity(blocker), 2);
            driver.checkpoint(&engine);
            assert_recipient_roots(&engine);
        }
        driver.finish_turn(&mut engine);
    }
    driver.enter_main(&mut engine);
    let attackers = engine
        .creatures()
        .into_iter()
        .filter(|id| {
            engine.owner(*id) == Some(A)
                && engine.card_definition(*id) == engine.card_pack().id_for_oracle(MEMNITE)
        })
        .collect::<Vec<_>>();
    assert_eq!(attackers.len(), 3);
    (engine, driver, blocker.unwrap(), sword.unwrap(), attackers)
}

fn blocks(blocker: ObjectId, attackers: &[ObjectId]) -> MagicCommand {
    MagicCommand::DeclareBlockers {
        blocks: attackers
            .iter()
            .map(|attacker| BlockAssignment {
                blocker,
                attacker: *attacker,
            })
            .collect(),
    }
}

fn combat(
    engine: &mut MagicEngine,
    driver: &mut Driver,
    blocker: ObjectId,
    attackers: &[ObjectId],
    limit: usize,
) {
    driver.enter_attack_declaration(engine);
    driver.commit(
        engine,
        A,
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: attackers.to_vec(),
            defender: B,
            bands: Vec::new(),
        },
    );
    driver.pass_window(engine);
    driver.rejected(
        engine,
        B,
        blocks(blocker, &attackers[..limit + 1]),
        CommandRejection::IllegalBlocker,
    );
    driver.commit(engine, B, blocks(blocker, &attackers[..limit]));
    let combat = engine.active_flow().combat.as_ref().unwrap();
    assert_eq!(combat.blockers[0].attackers, attackers[..limit]);
    driver.checkpoint(engine);
    assert_recipient_roots(engine);
}

#[test]
fn opponents_equipment_remains_counted_after_control_changes() {
    let (mut engine, mut driver, blocker, sword, attackers) = setup();
    assert_eq!(engine.controller(blocker), Some(B));
    assert_eq!(engine.controller(sword), Some(A));
    assert!(attached(&engine, sword, blocker));
    combat(&mut engine, &mut driver, blocker, &attackers, 2);
}

#[test]
fn removing_opponents_equipment_reduces_the_controlled_blockers_capacity() {
    let (mut engine, mut driver, blocker, sword, attackers) = setup();
    float_from(&mut engine, &mut driver, A, FOREST, 1);
    float_from(&mut engine, &mut driver, A, PLAINS, 1);
    let naturalize = object_in(&engine, Some(A), ZoneKind::Hand, NATURALIZE);
    targeted(
        &mut engine,
        &mut driver,
        A,
        MagicCommand::CastSpell { object: naturalize },
        sword,
    );
    assert_eq!(engine.controller(blocker), Some(B));
    assert!(!attached(&engine, sword, blocker));
    object_in(&engine, Some(A), ZoneKind::Graveyard, SWORD);
    assert_eq!(engine.block_capacity(blocker), 1);
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
    combat(&mut engine, &mut driver, blocker, &attackers, 1);
}
