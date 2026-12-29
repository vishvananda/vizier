//! Additional block capacity remains a source ability and composes with combat rules.
use super::test_support::{
    Driver, FOREST, assert_recipient_roots, node_fixture_pack, setup_battlefield_with_pack,
};
use crate::{BlockAssignment, CommandRejection, MagicCommand};
use vizier_core::{MatchId, PlayerId};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const ATTACKER: &str = "00000000-0000-4000-8000-00000000cb72";
const FLYER: &str = "00000000-0000-4000-8000-00000000cb73";
const BLOCKER: &str = "00000000-0000-4000-8000-00000000cb71";
const ORDINARY: &str = "00000000-0000-4000-8000-00000000cb75";

fn pack() -> crate::CardPack {
    let cards = format!(
        concat!(
            r#"{{"oracle_id":"{}","name":"Forest","layout":"normal","type_line":"Basic Land — Forest","oracle_text":""}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Ground Witness","layout":"normal","type_line":"Creature — Bear","power":"1","toughness":"5","oracle_text":""}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Flying Witness","layout":"normal","type_line":"Creature — Bird","power":"1","toughness":"5","oracle_text":"Flying","keywords":["Flying"]}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Block Capacity Witness","layout":"normal","type_line":"Creature — Bear","power":"2","toughness":"5","oracle_text":"This creature can block an additional creature each combat."}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Ordinary Witness","layout":"normal","type_line":"Creature — Bear","power":"2","toughness":"5","oracle_text":""}}"#
        ),
        FOREST, ATTACKER, FLYER, BLOCKER, ORDINARY
    );
    node_fixture_pack(&cards)
}

fn setup(
    attackers: &[&'static str],
    blockers: &[&'static str],
) -> (
    crate::MagicEngine,
    Driver,
    Vec<vizier_core::ObjectId>,
    Vec<vizier_core::ObjectId>,
) {
    let (engine, _, driver, attackers, blockers) =
        setup_battlefield_with_pack(MatchId([110; 16]), pack(), attackers, blockers);
    (engine, driver, attackers, blockers)
}

fn attack(
    engine: &mut crate::MagicEngine,
    driver: &mut Driver,
    attackers: &[vizier_core::ObjectId],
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
}

fn blocks(blocker: vizier_core::ObjectId, attackers: &[vizier_core::ObjectId]) -> MagicCommand {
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

#[test]
fn additional_capacity_has_exact_limit_and_does_not_apply_to_other_creatures() {
    let (mut engine, mut driver, attackers, blockers) =
        setup(&[ATTACKER, ATTACKER, ATTACKER], &[BLOCKER, ORDINARY]);
    assert_eq!(engine.block_capacity(blockers[0]), 2);
    assert_eq!(engine.block_capacity(blockers[1]), 1);
    attack(&mut engine, &mut driver, &attackers);
    driver.rejected(
        &mut engine,
        B,
        blocks(blockers[0], &attackers),
        CommandRejection::IllegalBlocker,
    );
    driver.rejected(
        &mut engine,
        B,
        blocks(blockers[1], &attackers[..2]),
        CommandRejection::IllegalBlocker,
    );
    driver.commit(&mut engine, B, blocks(blockers[0], &attackers[..2]));
    let combat = engine.active_flow().combat.as_ref().unwrap();
    assert_eq!(combat.blockers[0].attackers, attackers[..2]);
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
}

#[test]
fn additional_capacity_does_not_bypass_flying() {
    let (mut engine, mut driver, attackers, blockers) =
        setup(&[ATTACKER, ATTACKER, FLYER], &[BLOCKER]);
    attack(&mut engine, &mut driver, &attackers);
    driver.rejected(
        &mut engine,
        B,
        blocks(blockers[0], &attackers[1..]),
        CommandRejection::IllegalBlocker,
    );
    driver.commit(&mut engine, B, blocks(blockers[0], &attackers[..2]));
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
}

#[test]
fn capacity_disappears_with_ability_loss_and_returns_after_expiry() {
    use crate::state::{
        AffectedSetPolicy, ContinuousEffect, ContinuousLayer, Duration, EffectKind, EffectState,
        LayerPart, MagicEventKind, ObjectReference, RuleTag, RulesSource, TurnIdRef, TypedValue,
    };
    let (mut engine, mut driver, _, blockers) = setup(&[ATTACKER], &[BLOCKER, ORDINARY]);
    driver.enter_main(&mut engine);
    let blocker = blockers[0];
    assert_eq!(engine.block_capacity(blocker), 2);
    assert_eq!(engine.block_capacity(blockers[1]), 1);
    let ability = engine.current_characteristics(blocker).unwrap().abilities[0];
    let program = engine
        .card_pack()
        .catalog()
        .ability(ability)
        .unwrap()
        .programs
        .continuous[0];
    let effect = EffectState {
        id: engine.state.effects().next_ids_with_limit(1, 1024).unwrap()[0],
        game: engine.state.root_game,
        flow: Some(engine.active_flow_id()),
        source: RulesSource::Rule(RuleTag(998)),
        controller: Some(A),
        created_at: engine.state.next_timestamp,
        duration: Duration::UntilEndOfTurn(TurnIdRef {
            game: engine.state.active_game_id(),
            flow: engine.active_flow_id(),
            turn: engine.active_flow().turn.turn,
        }),
        program,
        kind: EffectKind::Continuous(ContinuousEffect {
            affected: AffectedSetPolicy::Locked(vec![ObjectReference::Live(blocker)]),
            duration_conditions: Vec::new(),
            parts: vec![LayerPart {
                layer: ContinuousLayer::Ability,
                operation: super::licid::REMOVE_ABILITY,
                capture_range: 0..1,
                timestamp: engine.state.next_timestamp,
                depends_on: Vec::new(),
                reads: Vec::new(),
                writes: Vec::new(),
            }],
        }),
        captured: vec![TypedValue::AbilityDefinition(ability)],
    };
    let outcome = engine.commit(
        driver.meta(&engine, A),
        RulesSource::Rule(RuleTag(998)),
        vec![MagicEventKind::EffectCreated(Box::new(effect))],
    );
    assert!(
        matches!(outcome, crate::MagicOutcome::Committed(_)),
        "{outcome:?}"
    );
    driver.next_command += 1;
    assert_eq!(engine.block_capacity(blocker), 1);
    assert_eq!(engine.block_capacity(blockers[1]), 1);
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
    driver.finish_turn(&mut engine);
    assert_eq!(engine.block_capacity(blocker), 2);
    assert_eq!(engine.block_capacity(blockers[1]), 1);
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
}

// These fixtures enter the battlefield and change attachments through commands.
// The counted rule deliberately shares a creature with a fixed additional slot.
const COUNTED: &str = "00000000-0000-4000-8000-00000000cb81";
const EQUIPMENT: &str = "00000000-0000-4000-8000-00000000cb82";
const AURA: &str = "00000000-0000-4000-8000-00000000cb83";
const UNLIMITED: &str = "00000000-0000-4000-8000-00000000cb84";
const ZERO_ATTACKER: &str = "00000000-0000-4000-8000-00000000cb85";
const OTHER_HOLDER: &str = "00000000-0000-4000-8000-00000000cb86";
const EQUIPMENT_FLYER: &str = "00000000-0000-4000-8000-00000000cb87";
const COUNTED_ONLY: &str = "00000000-0000-4000-8000-00000000cb88";

fn equipment_capacity_pack() -> crate::CardPack {
    let cards = format!(
        concat!(
            r#"{{"oracle_id":"{}","name":"Forest","layout":"normal","type_line":"Basic Land — Forest","oracle_text":""}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Counted Capacity Witness","layout":"normal","mana_cost":"{{0}}","type_line":"Creature — Cat Soldier","power":"4","toughness":"6","oracle_text":"This creature can block an additional creature each combat.\nVigilance\nThis creature can block an additional creature each combat for each Equipment attached to this creature.","keywords":["Vigilance"]}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Capacity Equipment","layout":"normal","mana_cost":"{{0}}","type_line":"Artifact — Equipment","oracle_text":"Equip {{0}}","keywords":["Equip"]}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Capacity Aura","layout":"normal","mana_cost":"{{0}}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature gets +0/+1.","keywords":["Enchant"]}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Unlimited Capacity Witness","layout":"normal","mana_cost":"{{0}}","type_line":"Instant","oracle_text":"Target creature can block any number of creatures this turn."}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Capacity Attacker","layout":"normal","mana_cost":"{{0}}","type_line":"Creature — Bear","power":"0","toughness":"5","oracle_text":""}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Other Capacity Holder","layout":"normal","mana_cost":"{{0}}","type_line":"Creature — Bear","power":"0","toughness":"5","oracle_text":""}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Capacity Flyer","layout":"normal","mana_cost":"{{0}}","type_line":"Creature — Bird","power":"0","toughness":"5","oracle_text":"Flying","keywords":["Flying"]}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Counted Only Witness","layout":"normal","mana_cost":"{{0}}","type_line":"Creature — Cat Soldier","power":"4","toughness":"6","oracle_text":"Vigilance\nThis creature can block an additional creature each combat for each Equipment attached to this creature.","keywords":["Vigilance"]}}"#
        ),
        FOREST,
        COUNTED,
        EQUIPMENT,
        AURA,
        UNLIMITED,
        ZERO_ATTACKER,
        OTHER_HOLDER,
        EQUIPMENT_FLYER,
        COUNTED_ONLY
    );
    node_fixture_pack(&cards)
}

fn cast_free(engine: &mut crate::MagicEngine, driver: &mut Driver, player: PlayerId, oracle: &str) {
    use super::test_support::object_in;
    use crate::state::ZoneKind;
    let object = object_in(engine, Some(player), ZoneKind::Hand, oracle);
    driver.commit(engine, player, MagicCommand::CastSpell { object });
    driver.resolve(engine);
}

fn equip(
    engine: &mut crate::MagicEngine,
    driver: &mut Driver,
    equipment: vizier_core::ObjectId,
    target: vizier_core::ObjectId,
) {
    use crate::{AbilityActivation, MagicOutcome, Target};
    let outcome = driver.submit(
        engine,
        B,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: equipment,
                ability_ordinal: 0,
            },
        },
        String::new(),
    );
    let MagicOutcome::Suspended(choice) = outcome else {
        panic!("equip target: {outcome:?}");
    };
    driver.commit(
        engine,
        B,
        choice.choose_single(Target::Object(target)).unwrap(),
    );
    driver.resolve(engine);
}

fn equipment_game(
    with_flyer: bool,
    fixed_bonus: bool,
) -> (
    crate::MagicEngine,
    Driver,
    Vec<vizier_core::ObjectId>,
    vizier_core::ObjectId,
    vizier_core::ObjectId,
    Vec<vizier_core::ObjectId>,
) {
    use super::test_support::{engine_with_cardpack_and_opening, object_in};
    use crate::Target;
    use crate::state::ZoneKind;

    // Decks are bottom-to-top. The first Forest remains for the next draw.
    let fourth = if with_flyer {
        EQUIPMENT_FLYER
    } else {
        ZERO_ATTACKER
    };
    let first = [
        FOREST,
        ZERO_ATTACKER,
        ZERO_ATTACKER,
        ZERO_ATTACKER,
        fourth,
        FOREST,
        FOREST,
        FOREST,
    ];
    let counted = if fixed_bonus { COUNTED } else { COUNTED_ONLY };
    let second = [
        FOREST,
        counted,
        OTHER_HOLDER,
        EQUIPMENT,
        EQUIPMENT,
        AURA,
        UNLIMITED,
        FOREST,
    ];
    let mut engine = engine_with_cardpack_and_opening(
        MatchId([111; 16]),
        equipment_capacity_pack(),
        &first,
        &second,
        7,
    );
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    for _ in 0..3 {
        cast_free(&mut engine, &mut driver, A, ZERO_ATTACKER);
    }
    cast_free(&mut engine, &mut driver, A, fourth);
    let mut attackers = engine.creatures();
    if with_flyer {
        let flyer_definition = engine.card_pack().id_for_oracle(EQUIPMENT_FLYER);
        attackers.sort_by_key(|object| engine.card_definition(*object) == flyer_definition);
    }
    assert_eq!(attackers.len(), 4);
    driver.finish_turn(&mut engine);
    driver.enter_main(&mut engine);
    cast_free(&mut engine, &mut driver, B, counted);
    cast_free(&mut engine, &mut driver, B, OTHER_HOLDER);
    cast_free(&mut engine, &mut driver, B, EQUIPMENT);
    cast_free(&mut engine, &mut driver, B, EQUIPMENT);
    let blocker = object_in(&engine, None, ZoneKind::Battlefield, counted);
    let other = object_in(&engine, None, ZoneKind::Battlefield, OTHER_HOLDER);
    let equipment_definition = engine.card_pack().id_for_oracle(EQUIPMENT);
    let equipment = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .filter(|object| engine.card_definition(*object) == equipment_definition)
        .collect::<Vec<_>>();
    assert_eq!(equipment.len(), 2);
    let aura = object_in(&engine, Some(B), ZoneKind::Hand, AURA);
    driver.cast_target(&mut engine, B, aura, Target::Object(blocker));
    driver.resolve(&mut engine);
    (engine, driver, attackers, blocker, other, equipment)
}

fn begin_equipment_combat(
    engine: &mut crate::MagicEngine,
    driver: &mut Driver,
    attackers: &[vizier_core::ObjectId],
) {
    driver.finish_turn(engine);
    driver.enter_main(engine);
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
}

#[test]
fn equipment_capacity_excludes_aura_and_equipment_on_another_creature() {
    let (mut engine, mut driver, attackers, blocker, other, equipment) =
        equipment_game(false, true);
    equip(&mut engine, &mut driver, equipment[0], other);
    equip(&mut engine, &mut driver, equipment[1], other);
    assert_eq!(engine.block_capacity(blocker), 2);
    begin_equipment_combat(&mut engine, &mut driver, &attackers);
    driver.pass_window(&mut engine);
    driver.rejected(
        &mut engine,
        B,
        blocks(blocker, &attackers[..3]),
        CommandRejection::IllegalBlocker,
    );
    driver.commit(&mut engine, B, blocks(blocker, &attackers[..2]));
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
}

#[test]
fn equipment_capacity_tracks_reattachment_and_stacks_with_fixed_bonus() {
    let (mut engine, mut driver, attackers, blocker, other, equipment) =
        equipment_game(false, true);
    equip(&mut engine, &mut driver, equipment[0], blocker);
    equip(&mut engine, &mut driver, equipment[1], other);
    assert_eq!(engine.block_capacity(blocker), 3);
    equip(&mut engine, &mut driver, equipment[1], blocker);
    assert_eq!(engine.block_capacity(blocker), 4);
    equip(&mut engine, &mut driver, equipment[0], other);
    assert_eq!(engine.block_capacity(blocker), 3);
    begin_equipment_combat(&mut engine, &mut driver, &attackers);
    driver.pass_window(&mut engine);
    driver.rejected(
        &mut engine,
        B,
        blocks(blocker, &attackers),
        CommandRejection::IllegalBlocker,
    );
    driver.commit(&mut engine, B, blocks(blocker, &attackers[..3]));
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
}

#[test]
fn equipment_capacity_allows_one_blocker_to_block_four_attackers() {
    let (mut engine, mut driver, attackers, blocker, _, equipment) = equipment_game(false, true);
    for equipment in equipment {
        equip(&mut engine, &mut driver, equipment, blocker);
    }
    assert_eq!(engine.block_capacity(blocker), 4);
    begin_equipment_combat(&mut engine, &mut driver, &attackers);
    driver.pass_window(&mut engine);
    driver.commit(&mut engine, B, blocks(blocker, &attackers));
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
}

#[test]
fn unlimited_capacity_overrides_the_counted_limit() {
    use super::test_support::object_in;
    use crate::state::ZoneKind;
    use crate::{MagicOutcome, Target};
    let (mut engine, mut driver, attackers, blocker, _, equipment) = equipment_game(false, true);
    equip(&mut engine, &mut driver, equipment[0], blocker);
    assert_eq!(engine.block_capacity(blocker), 3);
    begin_equipment_combat(&mut engine, &mut driver, &attackers);
    assert!(matches!(
        driver.pass_holder(&mut engine),
        MagicOutcome::Committed(_)
    ));
    let spell = object_in(&engine, Some(B), ZoneKind::Hand, UNLIMITED);
    driver.cast_target(&mut engine, B, spell, Target::Object(blocker));
    driver.resolve(&mut engine);
    driver.pass_window(&mut engine);
    driver.commit(&mut engine, B, blocks(blocker, &attackers));
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
}

#[test]
fn equipment_capacity_does_not_bypass_flying() {
    let (mut engine, mut driver, attackers, blocker, _, equipment) = equipment_game(true, true);
    for equipment in equipment {
        equip(&mut engine, &mut driver, equipment, blocker);
    }
    begin_equipment_combat(&mut engine, &mut driver, &attackers);
    driver.pass_window(&mut engine);
    driver.rejected(
        &mut engine,
        B,
        blocks(blocker, &attackers),
        CommandRejection::IllegalBlocker,
    );
    driver.commit(&mut engine, B, blocks(blocker, &attackers[..3]));
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
}

#[test]
fn equipment_capacity_without_equipment_is_one() {
    let (mut engine, mut driver, attackers, blocker, _, _) = equipment_game(false, false);
    assert_eq!(engine.block_capacity(blocker), 1);
    begin_equipment_combat(&mut engine, &mut driver, &attackers);
    driver.pass_window(&mut engine);
    driver.rejected(
        &mut engine,
        B,
        blocks(blocker, &attackers[..2]),
        CommandRejection::IllegalBlocker,
    );
    driver.commit(&mut engine, B, blocks(blocker, &attackers[..1]));
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
}

#[test]
fn equipment_capacity_one_equipment_adds_one_slot() {
    let (mut engine, mut driver, attackers, blocker, _, equipment) = equipment_game(false, false);
    equip(&mut engine, &mut driver, equipment[0], blocker);
    assert_eq!(engine.block_capacity(blocker), 2);
    begin_equipment_combat(&mut engine, &mut driver, &attackers);
    driver.pass_window(&mut engine);
    driver.rejected(
        &mut engine,
        B,
        blocks(blocker, &attackers[..3]),
        CommandRejection::IllegalBlocker,
    );
    driver.commit(&mut engine, B, blocks(blocker, &attackers[..2]));
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
}
