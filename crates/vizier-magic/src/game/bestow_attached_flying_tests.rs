use crate::game::test_support::{Driver, object_in};
use crate::state::ZoneKind;
use crate::{CardPack, MagicCommand, MagicOutcome, PuzzleCard, PuzzleSetup};
use vizier_core::{MatchId, PlayerId};

const BESTOW: &str = "00000000-0000-4000-8000-000000007108";
const HOST: &str = "00000000-0000-4000-8000-000000007109";
const BLOCKER: &str = "00000000-0000-4000-8000-000000007110";

pub(super) fn attached_bestow_flying_makes_ground_creature_unable_to_block() {
    let sources = [
        r#"{"oracle_id":"00000000-0000-4000-8000-000000007108","name":"Generic Bestow Flyer","layout":"normal","mana_cost":"{0}","type_line":"Enchantment Creature — Demon","oracle_text":"Bestow {0} (If you cast this card for its bestow cost, it's an Aura spell with enchant creature. It becomes a creature again if it's not attached.)\nFlying\nEnchanted creature gets +3/+3 and has flying.","power":"3","toughness":"3","keywords":["Flying","Bestow"]}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000007109","name":"Generic Bestow Host","layout":"normal","mana_cost":"{0}","type_line":"Creature — Beast","oracle_text":"","power":"2","toughness":"2"}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000007110","name":"Generic Ground Blocker","layout":"normal","mana_cost":"{0}","type_line":"Creature — Soldier","oracle_text":"","power":"1","toughness":"3"}"#,
    ];
    let pack = CardPack::from_json_lines(&sources.join("\n")).unwrap();
    let mut cards = [
        (BESTOW, 1, ZoneKind::Hand),
        (HOST, 1, ZoneKind::Battlefield),
        (BLOCKER, 2, ZoneKind::Battlefield),
    ]
    .into_iter()
    .map(|(oracle_id, owner, zone)| PuzzleCard {
        definition: pack.id_for_oracle(oracle_id).unwrap(),
        owner: PlayerId(owner),
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    })
    .collect::<Vec<_>>();
    for player in [1, 2] {
        cards.extend((0..10).map(|_| PuzzleCard {
            definition: pack.id_for_oracle(HOST).unwrap(),
            owner: PlayerId(player),
            zone: ZoneKind::Library,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        }));
    }
    let mut engine = crate::MagicEngine::new_puzzle(
        MatchId([108; 16]),
        [108; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);

    let bestow = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, BESTOW);
    let host = object_in(&engine, None, ZoneKind::Battlefield, HOST);
    let blocker = object_in(&engine, None, ZoneKind::Battlefield, BLOCKER);
    let MagicOutcome::SuspendedModes(modes) = driver.submit(
        &mut engine,
        PlayerId(1),
        MagicCommand::CastSpell { object: bestow },
        String::new(),
    ) else {
        panic!("Bestow cast did not offer modes");
    };
    driver.checkpoint(&engine);
    let command = modes.choose_modes(vec![crate::state::ModeId(2)]).unwrap();
    let MagicOutcome::Suspended(targets) =
        driver.submit(&mut engine, PlayerId(1), command, String::new())
    else {
        panic!("Bestow mode did not request its enchanted creature");
    };
    driver.checkpoint(&engine);
    driver.commit(
        &mut engine,
        PlayerId(1),
        targets.choose_single(crate::Target::Object(host)).unwrap(),
    );
    driver.checkpoint(&engine);
    driver.resolve(&mut engine);

    let current = engine
        .rules_query()
        .current_characteristics_shared(host)
        .unwrap();
    let flying = engine
        .pack
        .catalog()
        .registries
        .keywords
        .id_for("Flying")
        .unwrap();
    assert!(current.keywords.contains(&flying));
    assert_eq!(current.power.map(vizier_core::CheckedI64::get), Some(5));
    assert_eq!(current.toughness.map(vizier_core::CheckedI64::get), Some(5));
    assert!(!engine.can_block_attacker(blocker, host));
}
