use super::*;
use crate::game::test_support::{Driver, object_in};
use crate::state::{ModeId, ZoneKind};
use crate::{CardPack, MagicCommand, MagicOutcome, PuzzleCard, PuzzleSetup};
use vizier_core::{MatchId, PlayerId};

const GIFT: &str = "00000000-0000-4000-8000-000000007103";
const HOST: &str = "00000000-0000-4000-8000-000000007104";
const BOUNCE: &str = "00000000-0000-4000-8000-000000007105";
const CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000007103","name":"Generic Free Gift","layout":"normal","mana_cost":"{0}","type_line":"Enchantment Creature — Spirit","oracle_text":"Bestow {0}\nEnchanted creature gets +1/+2.","power":"1","toughness":"2","keywords":["Bestow"]}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000007104","name":"Generic Gift Host","layout":"normal","mana_cost":"{0}","type_line":"Creature — Beast","oracle_text":"","power":"2","toughness":"2"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000007105","name":"Generic Gift Bounce","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Return target creature to its owner's hand."}"#,
);

fn setup() -> (MagicEngine, Driver, ObjectId, ObjectId) {
    setup_with_source(CARDS)
}

fn setup_with_source(source: &str) -> (MagicEngine, Driver, ObjectId, ObjectId) {
    setup_with_extra(source, &[])
}

fn setup_with_extra(
    source: &str,
    extra: &[(&str, u32, ZoneKind)],
) -> (MagicEngine, Driver, ObjectId, ObjectId) {
    let pack = CardPack::from_json_lines(source).unwrap();
    let mut cards = [
        (GIFT, 1, ZoneKind::Hand),
        (BOUNCE, 1, ZoneKind::Hand),
        (HOST, 2, ZoneKind::Battlefield),
    ]
    .into_iter()
    .chain(extra.iter().copied())
    .map(|(id, player, zone)| PuzzleCard {
        definition: pack.id_for_oracle(id).unwrap(),
        owner: PlayerId(player),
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
    let mut engine = MagicEngine::new_puzzle(
        MatchId([103; 16]),
        [103; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let gift = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, GIFT);
    let host = object_in(&engine, None, ZoneKind::Battlefield, HOST);
    (engine, driver, gift, host)
}

fn announce(engine: &mut MagicEngine, driver: &mut Driver, gift: ObjectId, host: Option<ObjectId>) {
    let player = PlayerId(1);
    let outcome = driver.submit(
        engine,
        player,
        MagicCommand::CastSpell { object: gift },
        String::new(),
    );
    let MagicOutcome::SuspendedModes(modes) = outcome else {
        panic!("{outcome:?}");
    };
    driver.checkpoint(engine);
    let mode = ModeId(if host.is_some() { 2 } else { 1 });
    let command = modes.choose_modes(vec![mode]).unwrap();
    if let Some(host) = host {
        let outcome = driver.submit(engine, player, command, String::new());
        let MagicOutcome::Suspended(targets) = outcome else {
            panic!("{outcome:?}");
        };
        driver.checkpoint(engine);
        driver.commit(
            engine,
            player,
            targets.choose_single(crate::Target::Object(host)).unwrap(),
        );
    } else {
        driver.commit(engine, player, command);
    }
    driver.checkpoint(engine);
}

fn assert_form(engine: &MagicEngine, object: ObjectId, aura: bool) {
    let current = engine
        .rules_query()
        .current_characteristics_shared(object)
        .unwrap();
    let creature = engine.pack.creature_type().unwrap();
    assert_eq!(current.type_line.card_types.contains(&creature), !aura);
    let subtype = engine
        .pack
        .catalog()
        .registries
        .subtypes
        .id_for("Aura")
        .unwrap();
    assert_eq!(current.type_line.subtypes.contains(&subtype), aura);
    assert_eq!(
        current.power.map(vizier_core::CheckedI64::get),
        if aura { None } else { Some(1) }
    );
}

pub(crate) fn bestow_checkpoint_and_attachment_loss() {
    super::attached_flying_tests::attached_bestow_flying_makes_ground_creature_unable_to_block();
    let (mut engine, mut driver, gift, host) = setup();
    announce(&mut engine, &mut driver, gift, Some(host));
    let gift = object_in(&engine, None, ZoneKind::Stack, GIFT);
    assert_form(&engine, gift, true);
    driver.resolve(&mut engine);
    let gift = object_in(&engine, None, ZoneKind::Battlefield, GIFT);
    assert_form(&engine, gift, true);
    assert_eq!(
        engine
            .rules_query()
            .current_characteristics_shared(host)
            .unwrap()
            .power
            .unwrap()
            .get(),
        3
    );
    driver.checkpoint(&engine);
    let bounce = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, BOUNCE);
    driver.cast_target(
        &mut engine,
        PlayerId(1),
        bounce,
        crate::Target::Object(host),
    );
    driver.resolve(&mut engine);
    assert_form(&engine, gift, false);
    assert!(!bestowed(&engine.state, gift));
    driver.checkpoint(&engine);
}

pub(crate) fn illegal_bestow_target_resolves_as_creature() {
    let (mut engine, mut driver, gift, host) = setup();
    announce(&mut engine, &mut driver, gift, Some(host));
    let bounce = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, BOUNCE);
    driver.cast_target(
        &mut engine,
        PlayerId(1),
        bounce,
        crate::Target::Object(host),
    );
    driver.resolve(&mut engine);
    driver.resolve(&mut engine);
    let gift = object_in(&engine, None, ZoneKind::Battlefield, GIFT);
    assert_form(&engine, gift, false);
    assert!(!bestowed(&engine.state, gift));
    driver.checkpoint(&engine);
}

pub(crate) fn normal_bestow_cast_has_no_target_and_no_aura_effect() {
    let (mut engine, mut driver, gift, host) = setup();
    announce(&mut engine, &mut driver, gift, None);
    let gift = object_in(&engine, None, ZoneKind::Stack, GIFT);
    assert_form(&engine, gift, false);
    assert!(engine.spell_ability(gift).is_none());
    assert!(engine.rules_query().spell_ability(gift).is_none());
    driver.resolve(&mut engine);
    let gift = object_in(&engine, None, ZoneKind::Battlefield, GIFT);
    assert_form(&engine, gift, false);
    assert_eq!(
        engine
            .rules_query()
            .current_characteristics_shared(host)
            .unwrap()
            .power
            .unwrap()
            .get(),
        2
    );
    assert!(!bestowed(&engine.state, gift));
}

pub(crate) fn variable_bestow_cost_retains_aura_form_through_checkpoint() {
    let source = CARDS.replace("Bestow {0}", "Bestow {X}");
    let (mut engine, mut driver, gift, host) = setup_with_source(&source);
    let player = PlayerId(1);
    let outcome = driver.submit(
        &mut engine,
        player,
        MagicCommand::CastSpell { object: gift },
        String::new(),
    );
    let MagicOutcome::SuspendedModes(modes) = outcome else {
        panic!("{outcome:?}");
    };
    let outcome = driver.submit(
        &mut engine,
        player,
        modes.choose_modes(vec![ModeId(2)]).unwrap(),
        String::new(),
    );
    let MagicOutcome::SuspendedVariables(variables) = outcome else {
        panic!("{outcome:?}");
    };
    driver.checkpoint(&engine);
    let outcome = driver.submit(
        &mut engine,
        player,
        MagicCommand::ChooseVariables {
            decision_id: variables.id,
            decision_revision: variables.expected_revision,
            variables: vec![crate::VariableSelection {
                variable: crate::state::VariableId(0),
                value: 0_i64.into(),
            }],
        },
        String::new(),
    );
    let MagicOutcome::Suspended(targets) = outcome else {
        panic!("{outcome:?}");
    };
    driver.commit(
        &mut engine,
        player,
        targets.choose_single(crate::Target::Object(host)).unwrap(),
    );
    driver.resolve(&mut engine);
    let gift = object_in(&engine, None, ZoneKind::Battlefield, GIFT);
    assert_form(&engine, gift, true);
}

#[test]
fn concurrent_bestows_detach_independently_and_reentry_clears_form() {
    let (mut engine, mut driver, first, host) = setup_with_extra(
        CARDS,
        &[(GIFT, 1, ZoneKind::Hand), (BOUNCE, 1, ZoneKind::Hand)],
    );
    announce(&mut engine, &mut driver, first, Some(host));
    driver.resolve(&mut engine);
    let first = object_in(&engine, None, ZoneKind::Battlefield, GIFT);
    let second = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, GIFT);
    announce(&mut engine, &mut driver, second, Some(host));
    driver.resolve(&mut engine);
    let gifts = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .filter(|object| bestowed(&engine.state, *object))
        .collect::<Vec<_>>();
    assert_eq!(gifts.len(), 2);
    assert_eq!(
        engine
            .rules_query()
            .current_characteristics_shared(host)
            .unwrap()
            .power
            .unwrap()
            .get(),
        4
    );
    let bounce = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, BOUNCE);
    driver.cast_target(
        &mut engine,
        PlayerId(1),
        bounce,
        crate::Target::Object(host),
    );
    driver.resolve(&mut engine);
    for gift in &gifts {
        assert_form(&engine, *gift, false);
        assert!(!bestowed(&engine.state, *gift));
    }
    driver.checkpoint(&engine);
    let bounce = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, BOUNCE);
    driver.cast_target(
        &mut engine,
        PlayerId(1),
        bounce,
        crate::Target::Object(first),
    );
    driver.resolve(&mut engine);
    assert!(engine.state.objects().get(first).is_none());
    let returned = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, GIFT);
    announce(&mut engine, &mut driver, returned, None);
    driver.resolve(&mut engine);
    for object in engine.objects_in(engine.location(ZoneKind::Battlefield, None)) {
        assert!(!bestowed(&engine.state, *object));
    }
    driver.checkpoint(&engine);
}
