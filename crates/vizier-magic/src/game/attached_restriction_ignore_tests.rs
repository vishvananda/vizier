use super::attached_restriction_ignore as ignore;
use super::test_support::{Driver, object_in};
use super::{AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup};
use crate::{CardPack, state::ZoneKind};
use vizier_core::{MatchId, ObjectId, PlayerId};

const AURA: &str = "00000000-0000-4000-8000-00000000a150";
const HOST: &str = "00000000-0000-4000-8000-00000000a151";
const FODDER: &str = "00000000-0000-4000-8000-00000000a152";

pub(in crate::game) fn fixture(
    sacrifice: bool,
    aura_zone: ZoneKind,
) -> (MagicEngine, Driver, ObjectId, ObjectId) {
    let tail = if sacrifice {
        " That creature's controller may sacrifice a permanent of their choice for that player to ignore this effect until end of turn."
    } else {
        " Its controller may exile three cards from their graveyard for that player to ignore this effect until end of turn."
    };
    let sources = [
        serde_json::json!({ "oracle_id": AURA, "name": "Generic Paid Restraint", "layout": "normal", "mana_cost": "{0}", "type_line": "Enchantment — Aura", "oracle_text": format!("Flash\nEnchant creature\nEnchanted creature can't attack or block, and its activated abilities can't be activated.{tail}"), "keywords": ["Flash", "Enchant"] }),
        serde_json::json!({ "oracle_id": HOST, "name": "Generic Restrained Host", "layout": "normal", "mana_cost": "{0}", "type_line": "Creature", "oracle_text": "{T}: Add {G}.", "power": "2", "toughness": "4" }),
        serde_json::json!({ "oracle_id": FODDER, "name": "Generic Payment Material", "layout": "normal", "mana_cost": "{0}", "type_line": "Artifact", "oracle_text": "{T}: Add {C}." }),
    ];
    let pack = CardPack::from_json_lines(
        &sources
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n"),
    )
    .unwrap();
    let mut cards = [
        (HOST, 1, ZoneKind::Battlefield),
        (AURA, 2, aura_zone),
        (FODDER, 1, ZoneKind::Battlefield),
        (FODDER, 2, ZoneKind::Battlefield),
    ]
    .into_iter()
    .map(|(id, player, zone)| PuzzleCard {
        definition: pack.id_for_oracle(id).unwrap(),
        owner: PlayerId(player),
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    })
    .collect::<Vec<_>>();
    if aura_zone == ZoneKind::Battlefield {
        cards[1].attached_to = Some(0);
    }
    cards.extend((0..3).map(|_| PuzzleCard {
        definition: pack.id_for_oracle(FODDER).unwrap(),
        owner: PlayerId(1),
        zone: ZoneKind::Graveyard,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    }));
    for player in [1, 2] {
        cards.extend((0..8).map(|_| PuzzleCard {
            definition: pack.id_for_oracle(FODDER).unwrap(),
            owner: PlayerId(player),
            zone: ZoneKind::Library,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        }));
    }
    let mut engine = MagicEngine::new_puzzle(
        MatchId([150; 16]),
        [150; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let host = object_in(&engine, None, ZoneKind::Battlefield, HOST);
    let source = object_in(
        &engine,
        (aura_zone == ZoneKind::Hand).then_some(PlayerId(2)),
        aura_zone,
        AURA,
    );
    (engine, driver, host, source)
}

pub(in crate::game) fn ignore_action(engine: &MagicEngine, source: ObjectId) -> AbilityActivation {
    ignore::actions(engine, PlayerId(1))
        .into_iter()
        .find(|a| a.source == source)
        .expect("host controller special action")
}

fn pay(
    engine: &mut MagicEngine,
    driver: &mut Driver,
    action: AbilityActivation,
    cards: Vec<ObjectId>,
) {
    let mut outcome = driver.submit(
        engine,
        PlayerId(1),
        MagicCommand::ActivateAbility { activation: action },
        String::new(),
    );
    for card in cards {
        let MagicOutcome::SuspendedObjectChoice(choice) = outcome else {
            panic!("expected payment choice: {outcome:?}");
        };
        driver.checkpoint(engine);
        outcome = driver.submit(
            engine,
            PlayerId(1),
            choice.choose(card).expect("offered payment"),
            String::new(),
        );
    }
    assert!(outcome.accepted_boundary(), "{outcome:?}");
    driver.next_command += 1;
    assert!(
        engine.stack_objects().is_empty(),
        "special action never uses the stack"
    );
    driver.checkpoint(engine);
}

pub(crate) fn exile_payment_is_atomic_replayable_and_expires_for_the_paying_player() {
    let (mut engine, mut driver, host, source) = fixture(false, ZoneKind::Battlefield);
    let action = ignore_action(&engine, source);
    assert!(engine.activated_abilities_prohibited(host, PlayerId(1)));
    assert!(!engine.can_attack(host, PlayerId(1)));
    assert!(
        ignore::actions(&engine, PlayerId(2)).is_empty(),
        "Aura controller is not the payer"
    );
    let cards = engine
        .objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(1))))
        .to_vec();
    pay(&mut engine, &mut driver, action, cards);
    assert!(!engine.activated_abilities_prohibited(host, PlayerId(1)));
    assert!(engine.can_attack(host, PlayerId(1)));
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(1))))
            .is_empty()
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Exile, None))
            .len(),
        3
    );
    driver.finish_turn(&mut engine);
    assert!(
        engine.activated_abilities_prohibited(host, PlayerId(1)),
        "exception expires at cleanup"
    );
}

pub(crate) fn sacrifice_payment_accepts_any_controlled_permanent_and_retains_other_players_restrictions()
 {
    let (mut engine, mut driver, host, source) = fixture(true, ZoneKind::Battlefield);
    let action = ignore_action(&engine, source);
    let fodder = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .find(|id| {
            engine.card_definition(*id) == engine.pack.id_for_oracle(FODDER)
                && engine.controller(*id) == Some(PlayerId(1))
        })
        .unwrap();
    let foreign = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .find(|id| {
            engine.card_definition(*id) == engine.pack.id_for_oracle(FODDER)
                && engine.controller(*id) == Some(PlayerId(2))
        })
        .unwrap();
    assert!(
        !ignore::current_candidates(&engine, action, &[])
            .unwrap()
            .contains(&foreign)
    );
    pay(&mut engine, &mut driver, action, vec![fodder]);
    assert!(!engine.activated_abilities_prohibited(host, PlayerId(1)));
    assert!(
        engine.activated_abilities_prohibited(host, PlayerId(2)),
        "another player still cannot activate the host"
    );
    let ability = ignore::ability(&engine, action).unwrap().0.id;
    assert!(crate::state::ignored_restrictions::ignored(
        &engine.state,
        action.source,
        ability,
        Some(PlayerId(1))
    ));
    assert!(!crate::state::ignored_restrictions::ignored(
        &engine.state,
        action.source,
        ability,
        Some(PlayerId(2))
    ));
    assert!(engine.state.active_object(foreign).is_some());
}

pub(crate) fn locking_a_declared_attacker_preserves_its_combat_damage() {
    let (mut engine, mut driver, host, aura) = fixture(false, ZoneKind::Hand);
    driver.enter_attack_declaration(&mut engine);
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: vec![host],
            defender: PlayerId(2),
            bands: Vec::new(),
        },
    );
    driver.pass_holder(&mut engine);
    driver.cast_target(&mut engine, PlayerId(2), aura, super::Target::Object(host));
    driver.resolve(&mut engine);
    driver.checkpoint(&engine);
    assert!(engine.activated_abilities_prohibited(host, PlayerId(1)));
    let combat = engine
        .active_flow()
        .combat
        .as_ref()
        .expect("combat remains active");
    assert_eq!(combat.attackers.len(), 1);
    assert_eq!(combat.attackers[0].attacker, host);
    driver.pass_window(&mut engine);
    driver.commit(
        &mut engine,
        PlayerId(2),
        MagicCommand::DeclareBlockers { blocks: Vec::new() },
    );
    driver.finish_turn(&mut engine);
    assert_eq!(engine.player(PlayerId(2)).unwrap().life.get(), 18);
}

#[test]
fn paid_exception_is_repeatable_and_does_not_follow_a_returned_aura() {
    use super::test_support::move_to_zone;
    use crate::state::ObjectRole;
    let (mut engine, mut driver, host, source) = fixture(true, ZoneKind::Battlefield);
    let action = ignore_action(&engine, source);
    let ability = ignore::ability(&engine, action).unwrap().0.id;
    let cards = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .filter(|id| {
            engine.card_definition(*id) == engine.pack.id_for_oracle(FODDER)
                && engine.controller(*id) == Some(PlayerId(1))
        })
        .collect::<Vec<_>>();
    pay(&mut engine, &mut driver, action, cards);
    assert!(!engine.activated_abilities_prohibited(host, PlayerId(1)));
    // A second payment is legal even while the first exception is active.
    let material = engine.objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(1))))[0];
    let role = super::actions::permanent(PlayerId(1), engine.state.next_timestamp, false);
    for instance in std::iter::once(&mut engine).chain(driver.restored.iter_mut()) {
        move_to_zone(
            instance,
            material,
            ZoneKind::Battlefield,
            None,
            role.clone(),
            100,
        );
    }
    let material = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .find(|id| {
            engine.card_definition(*id) == engine.pack.id_for_oracle(FODDER)
                && engine.controller(*id) == Some(PlayerId(1))
        })
        .unwrap();
    pay(&mut engine, &mut driver, action, vec![material]);
    for instance in std::iter::once(&mut engine).chain(driver.restored.iter_mut()) {
        move_to_zone(
            instance,
            source,
            ZoneKind::Hand,
            Some(PlayerId(2)),
            ObjectRole::ZoneCard,
            101,
        );
    }
    let returned = object_in(&engine, Some(PlayerId(2)), ZoneKind::Hand, AURA);
    assert_ne!(source, returned);
    assert!(!crate::state::ignored_restrictions::ignored(
        &engine.state,
        returned,
        ability,
        Some(PlayerId(1))
    ));
    driver.pass_holder(&mut engine);
    driver.cast_target(
        &mut engine,
        PlayerId(2),
        returned,
        super::Target::Object(host),
    );
    driver.resolve(&mut engine);
    assert!(engine.activated_abilities_prohibited(host, PlayerId(1)));
    driver.checkpoint(&engine);
}
