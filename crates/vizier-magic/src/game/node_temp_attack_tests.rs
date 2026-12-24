//! A temporary requirement uses the targeted object's attack eligibility.
use super::test_support::{Driver, assert_recipient_roots, node_fixture_pack, object_in};
use crate::state::ZoneKind;
use crate::{CommandRejection, MagicCommand, MagicEngine, PuzzleCard, PuzzleSetup, Target};
use vizier_core::{MatchId, PlayerId};
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SPELL: &str = "00000000-0000-4000-8000-00000000cb81";
const TARGET: &str = "00000000-0000-4000-8000-00000000cb82";
const OTHER: &str = "00000000-0000-4000-8000-00000000cb83";

fn setup(owner: PlayerId, defender: bool) -> (MagicEngine, Driver, vizier_core::ObjectId) {
    let text = if defender { "Defender" } else { "" };
    let keywords = if defender { r#"["Defender"]"# } else { "[]" };
    let sources = format!(
        concat!(
            r#"{{"oracle_id":"{}","name":"Attack Requirement Witness","layout":"normal","mana_cost":"{{0}}","type_line":"Instant","oracle_text":"Target creature attacks this turn if able."}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Required Creature Witness","layout":"normal","type_line":"Creature — Bear","power":"2","toughness":"4","oracle_text":"{}","keywords":{}}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Other Creature Witness","layout":"normal","type_line":"Creature — Bear","power":"1","toughness":"4","oracle_text":""}}"#
        ),
        SPELL, TARGET, text, keywords, OTHER
    );
    let pack = node_fixture_pack(&sources);
    let place = |id, owner, zone| PuzzleCard {
        definition: pack.id_for_oracle(id).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let cards = vec![
        place(SPELL, A, ZoneKind::Hand),
        place(TARGET, owner, ZoneKind::Battlefield),
        place(OTHER, A, ZoneKind::Battlefield),
        place(OTHER, A, ZoneKind::Library),
        place(OTHER, B, ZoneKind::Library),
    ];
    let mut engine = MagicEngine::new_puzzle(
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
    let target = object_in(&engine, None, ZoneKind::Battlefield, TARGET);
    let spell = object_in(&engine, Some(A), ZoneKind::Hand, SPELL);
    driver.cast_target(&mut engine, A, spell, Target::Object(target));
    driver.resolve(&mut engine);
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
    (engine, driver, target)
}

fn attack(attackers: Vec<vizier_core::ObjectId>, defender: PlayerId) -> MagicCommand {
    MagicCommand::DeclareAttackers {
        attacker_defenders: Vec::new(),
        attackers,
        defender,
        bands: Vec::new(),
    }
}

#[test]
fn targeted_attack_requirement_applies_only_while_able_and_only_this_turn() {
    let (mut engine, mut driver, target) = setup(A, false);
    let other = object_in(&engine, None, ZoneKind::Battlefield, OTHER);
    driver.enter_attack_declaration(&mut engine);
    driver.rejected(
        &mut engine,
        A,
        attack(Vec::new(), B),
        CommandRejection::IllegalAttacker,
    );
    driver.rejected(
        &mut engine,
        A,
        attack(vec![other], B),
        CommandRejection::IllegalAttacker,
    );
    driver.commit(&mut engine, A, attack(vec![target], B));
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);

    let (mut engine, mut driver, _) = setup(A, true);
    driver.enter_attack_declaration(&mut engine);
    driver.commit(&mut engine, A, attack(Vec::new(), B));
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);

    let (mut engine, mut driver, _) = setup(B, false);
    driver.finish_turn(&mut engine);
    driver.enter_main(&mut engine);
    driver.enter_attack_declaration(&mut engine);
    driver.commit(&mut engine, B, attack(Vec::new(), A));
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
}

#[test]
fn departed_source_does_not_skip_later_instructions() {
    use super::test_support::move_to_zone;
    use crate::AbilityActivation;
    use crate::state::ObjectRole;
    const SOURCE: &str = "00000000-0000-4000-8000-00000000cb85";
    let sources = format!(
        concat!(
            r#"{{"oracle_id":"{}","name":"Departed Attack Witness","layout":"normal","type_line":"Creature — Bear","power":"2","toughness":"4","oracle_text":"{{0}}: This creature attacks this turn if able. You gain 1 life."}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Other Creature Witness","layout":"normal","type_line":"Creature — Bear","power":"1","toughness":"4","oracle_text":""}}"#
        ),
        SOURCE, OTHER
    );
    let pack = node_fixture_pack(&sources);
    let place = |id, owner, zone| PuzzleCard {
        definition: pack.id_for_oracle(id).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let cards = vec![
        place(SOURCE, A, ZoneKind::Battlefield),
        place(OTHER, A, ZoneKind::Library),
        place(OTHER, B, ZoneKind::Library),
    ];
    let mut engine = MagicEngine::new_puzzle(
        MatchId([109; 16]),
        [109; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let source = object_in(&engine, None, ZoneKind::Battlefield, SOURCE);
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
    let command = driver.next_command;
    move_to_zone(
        &mut engine,
        source,
        ZoneKind::Graveyard,
        Some(A),
        ObjectRole::ZoneCard,
        command,
    );
    driver.next_command += 1;
    driver.resolve(&mut engine);
    assert_eq!(engine.player(A).unwrap().life.get(), 21);
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
}
