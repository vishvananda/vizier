use super::*;
use crate::state::DamageSourceAssignment;
use crate::{CardPack, MagicEngine, PuzzleCard, PuzzleSetup};
use vizier_core::{MatchId, PlayerId};

pub(crate) fn elder_mastery_oracle_text_compiles_as_a_supported_aura() {
    let card = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000b504",
        "name": "Generic Elder Mastery",
        "layout": "normal",
        "mana_cost": "{3}{U}{B}{R}",
        "type_line": "Enchantment — Aura",
        "oracle_text": "Enchant creature\nEnchanted creature gets +3/+3 and has flying.\nWhenever enchanted creature deals damage to a player, that player discards two cards."
    });
    CardPack::from_json_lines(&card.to_string()).expect("supported Elder Mastery text");
}

pub(crate) fn venomous_fangs_oracle_text_compiles_as_a_supported_aura() {
    let card = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000b505",
        "name": "Generic Venomous Fangs",
        "layout": "normal",
        "mana_cost": "{2}{G}",
        "type_line": "Enchantment — Aura",
        "oracle_text": "Enchant creature\nWhenever enchanted creature deals damage to a creature, destroy the other creature."
    });
    CardPack::from_json_lines(&card.to_string()).expect("supported Venomous Fangs text");
}

pub(crate) fn enchanted_creature_damage_captures_the_attached_recipient() {
    const HOST: &str = "00000000-0000-4000-8000-00000000b501";
    const SOURCE: &str = "00000000-0000-4000-8000-00000000b502";
    const AURA: &str = "00000000-0000-4000-8000-00000000b503";
    let cards = format!(
        "{}\n{}\n{}",
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000b501","name":"Generic Damage Host","layout":"normal","mana_cost":"{0}","type_line":"Creature","power":"2","toughness":"2"}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000b502","name":"Generic Damage Source","layout":"normal","mana_cost":"{0}","type_line":"Creature","power":"2","toughness":"2"}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000b503","name":"Generic Damage Aura","layout":"normal","mana_cost":"{0}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nWhen enchanted creature is dealt damage, destroy it."}"#,
    );
    let pack = CardPack::from_json_lines(&cards).expect("card pack");
    let definitions =
        [HOST, SOURCE, AURA].map(|oracle| pack.id_for_oracle(oracle).expect("card definition"));
    let puzzle_cards = definitions
        .into_iter()
        .enumerate()
        .map(|(index, definition)| PuzzleCard {
            definition,
            owner: if index == 1 { PlayerId(2) } else { PlayerId(1) },
            zone: ZoneKind::Battlefield,
            tapped: false,
            plus_one_counters: 0,
            attached_to: (index == 2).then_some(0),
        })
        .collect();
    let engine = MagicEngine::new_puzzle(
        MatchId([85; 16]),
        [85; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards: puzzle_cards,
        },
    )
    .expect("attached Aura position");
    let battlefield = engine.objects_in(engine.location(ZoneKind::Battlefield, None));
    let host = battlefield[0];
    let source = battlefield[1];
    let aura = battlefield[2];
    let damage = DamageEvent {
        results: Vec::new(),
        assignments: vec![DamageSourceAssignment {
            source: ObjectReference::Live(source),
            combat: false,
            deathtouch: false,
            infect: None,
            recipients: vec![DamageRecipient::Object {
                object: host,
                amount: 1.into(),
            }],
            exceptions: crate::state::DamageExceptions::default(),
        }],
        prevention: Vec::new(),
    };
    let mut observed = Vec::new();

    collect(
        engine.rules_query(),
        &damage,
        &std::collections::BTreeMap::default(),
        vizier_core::EventSeq(1),
        &mut observed,
    )
    .expect("damage trigger collection");

    assert_eq!(observed.len(), 1);
    assert_eq!(observed[0].source, ObjectReference::Live(aura));
    assert_eq!(
        observed[0].captured,
        vec![
            TypedValue::Object(ObjectReference::Live(host)),
            TypedValue::Integer(1.into()),
        ]
    );
}
