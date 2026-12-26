use super::*;
use crate::game::test_support::{CARDS, object_in};
use crate::state::{DamageEvent, DamageRecipient, DamageSourceAssignment, ZoneKind};
use crate::{CardPack, MagicEngine, PuzzleCard, PuzzleSetup};
use vizier_core::{EventSeq, MatchId, PlayerId};

const AURA: &str = "00000000-0000-4000-8000-00000000da01";
const HOST: &str = "00000000-0000-4000-8000-00000000da02";
const GRANT_AURA: &str = "00000000-0000-4000-8000-00000000da03";
const GRANT_HOST: &str = "00000000-0000-4000-8000-00000000da04";

pub(super) fn attached_opponent_damage_trigger_counts_only_players_opposed_to_its_controller() {
    let cards = format!(
        "{CARDS}\n{}\n{}",
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000da01","name":"Generic Opponent Draw Aura","layout":"normal","mana_cost":"{0}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nWhenever enchanted creature deals damage to an opponent, you may draw a card.","keywords":["Enchant"]}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000da02","name":"Generic Opponent Damage Host","layout":"normal","type_line":"Creature","oracle_text":"","power":"2","toughness":"2"}"#,
    );
    let pack = CardPack::from_json_lines(&cards).expect("compiled aura pack");
    let setup = PuzzleSetup {
        life: [20, 20],
        cards: vec![
            PuzzleCard {
                definition: pack.id_for_oracle(HOST).expect("host definition"),
                owner: PlayerId(2),
                zone: ZoneKind::Battlefield,
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            },
            PuzzleCard {
                definition: pack.id_for_oracle(AURA).expect("aura definition"),
                owner: PlayerId(1),
                zone: ZoneKind::Battlefield,
                tapped: false,
                plus_one_counters: 0,
                attached_to: Some(0),
            },
        ],
    };
    let engine = MagicEngine::new_puzzle(MatchId([201; 16]), [201; 32], pack, &setup)
        .expect("attached aura position");
    let aura = object_in(&engine, None, ZoneKind::Battlefield, AURA);
    let host = object_in(&engine, None, ZoneKind::Battlefield, HOST);
    let game = engine.state.active_flow_address().game;
    let mut damage = DamageEvent {
        results: Vec::new(),
        assignments: vec![DamageSourceAssignment {
            source: ObjectReference::Live(host),
            combat: false,
            deathtouch: false,
            infect: None,
            recipients: vec![DamageRecipient::Player {
                game,
                player: PlayerId(2),
                amount: 3.into(),
            }],
            exceptions: crate::state::DamageExceptions::default(),
        }],
        prevention: Vec::new(),
    };

    let mut observed = Vec::new();
    collect(
        (&engine).into(),
        &damage,
        &std::collections::BTreeMap::default(),
        EventSeq(1),
        &mut observed,
    )
    .expect("opponent damage");
    assert_eq!(observed.len(), 1);
    assert_eq!(observed[0].source, ObjectReference::Live(aura));
    assert_eq!(observed[0].controller, PlayerId(1));
    assert!(
        crate::game::trigger_capture_schema::valid(
            &observed[0].ability,
            engine.pack.catalog(),
            &observed[0].captured,
        ),
        "observed opponent damage must be recipient-admissible"
    );
    let mut foreign_scope = observed[0].ability.clone();
    foreign_scope.trigger.as_mut().unwrap().controller_scope =
        vizier_content_magic::TriggerControllerScope::Any;
    assert!(
        !crate::game::trigger_capture_schema::valid(
            &foreign_scope,
            engine.pack.catalog(),
            &observed[0].captured,
        ),
        "opponent capture requires its declared controller relation"
    );

    damage.assignments[0].recipients[0] = DamageRecipient::Player {
        game,
        player: PlayerId(1),
        amount: 3.into(),
    };
    observed.clear();
    collect(
        (&engine).into(),
        &damage,
        &std::collections::BTreeMap::default(),
        EventSeq(2),
        &mut observed,
    )
    .expect("controller damage");
    assert!(observed.is_empty());
    damage.assignments[0].recipients = vec![DamageRecipient::Player {
        game,
        player: PlayerId(2),
        amount: 0.into(),
    }];
    collect(
        (&engine).into(),
        &damage,
        &std::collections::BTreeMap::default(),
        EventSeq(3),
        &mut observed,
    )
    .unwrap();
    assert!(observed.is_empty(), "zero damage does not trigger");
    damage.assignments[0].recipients = vec![DamageRecipient::Object {
        object: host,
        amount: 1.into(),
    }];
    collect(
        (&engine).into(),
        &damage,
        &std::collections::BTreeMap::default(),
        EventSeq(4),
        &mut observed,
    )
    .unwrap();
    assert!(observed.is_empty(), "creature damage does not trigger");
}

pub(super) fn granted_source_combat_damage_trigger_uses_the_enchanted_creature_controller() {
    let aura = serde_json::json!({
        "oracle_id": GRANT_AURA,
        "name": "Generic Granted Combat Draw Aura",
        "layout": "normal",
        "mana_cost": "{0}",
        "type_line": "Enchantment — Aura",
        "oracle_text": "Enchant creature\nEnchanted creature has \"Whenever this creature deals combat damage to a player, you may draw a card.\"",
        "keywords": ["Enchant"],
    });
    let host = serde_json::json!({
        "oracle_id": GRANT_HOST,
        "name": "Generic Granted Combat Damage Host",
        "layout": "normal",
        "type_line": "Creature",
        "oracle_text": "",
        "power": "2",
        "toughness": "2",
    });
    let cards = format!("{CARDS}\n{aura}\n{host}");
    let pack = CardPack::from_json_lines(&cards).expect("compiled granted aura pack");
    let setup = PuzzleSetup {
        life: [20, 20],
        cards: vec![
            PuzzleCard {
                definition: pack.id_for_oracle(GRANT_HOST).expect("host definition"),
                owner: PlayerId(2),
                zone: ZoneKind::Battlefield,
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            },
            PuzzleCard {
                definition: pack.id_for_oracle(GRANT_AURA).expect("aura definition"),
                owner: PlayerId(1),
                zone: ZoneKind::Battlefield,
                tapped: false,
                plus_one_counters: 0,
                attached_to: Some(0),
            },
        ],
    };
    let engine = MagicEngine::new_puzzle(MatchId([202; 16]), [202; 32], pack, &setup)
        .expect("attached granted aura position");
    let host = object_in(&engine, None, ZoneKind::Battlefield, GRANT_HOST);
    let damage = DamageEvent {
        results: Vec::new(),
        assignments: vec![DamageSourceAssignment {
            source: ObjectReference::Live(host),
            combat: true,
            deathtouch: false,
            infect: None,
            recipients: vec![DamageRecipient::Player {
                game: engine.state.active_flow_address().game,
                player: PlayerId(1),
                amount: 2.into(),
            }],
            exceptions: crate::state::DamageExceptions::default(),
        }],
        prevention: Vec::new(),
    };
    let mut observed = Vec::new();
    collect(
        (&engine).into(),
        &damage,
        &std::collections::BTreeMap::default(),
        EventSeq(1),
        &mut observed,
    )
    .expect("granted combat damage");

    assert_eq!(observed.len(), 1);
    assert_eq!(observed[0].source, ObjectReference::Live(host));
    assert_eq!(observed[0].controller, PlayerId(2));
    assert_eq!(observed[0].captured, [TypedValue::Player(PlayerId(1))]);
    let mut damage = damage;
    damage.assignments[0].combat = false;
    observed.clear();
    collect(
        (&engine).into(),
        &damage,
        &std::collections::BTreeMap::default(),
        EventSeq(2),
        &mut observed,
    )
    .unwrap();
    assert!(
        observed.is_empty(),
        "granted ability ignores noncombat damage"
    );
    damage.assignments[0].combat = true;
    damage.assignments[0].recipients = vec![DamageRecipient::Object {
        object: host,
        amount: 1.into(),
    }];
    collect(
        (&engine).into(),
        &damage,
        &std::collections::BTreeMap::default(),
        EventSeq(3),
        &mut observed,
    )
    .unwrap();
    assert!(
        observed.is_empty(),
        "granted ability ignores creature damage"
    );
}
