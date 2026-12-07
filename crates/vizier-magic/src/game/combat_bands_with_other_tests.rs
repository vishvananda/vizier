use super::*;

const SOURCE: &str = "00000000-0000-4000-8000-00000000b001";
const RED_ONE: &str = "00000000-0000-4000-8000-00000000b002";
const RED_TWO: &str = "00000000-0000-4000-8000-00000000b003";
const RED_NONLEGEND: &str = "00000000-0000-4000-8000-00000000b004";
const BLUE_LEGEND: &str = "00000000-0000-4000-8000-00000000b005";

fn cards() -> String {
    format!(
        "{CARDS}\n{}\n{}\n{}\n{}\n{}",
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000b001","name":"Generic Red Legend Stronghold","layout":"normal","type_line":"Land","oracle_text":"Red legendary creatures you control have \"bands with other legendary creatures.\""}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000b002","name":"Generic Red Legend One","layout":"normal","mana_cost":"{R}","type_line":"Legendary Creature — Soldier","oracle_text":"","power":"2","toughness":"2"}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000b003","name":"Generic Red Legend Two","layout":"normal","mana_cost":"{R}","type_line":"Legendary Creature — Warrior","oracle_text":"","power":"2","toughness":"2"}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000b004","name":"Generic Red Nonlegend","layout":"normal","mana_cost":"{R}","type_line":"Creature — Warrior","oracle_text":"","power":"2","toughness":"2"}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000b005","name":"Generic Blue Legend","layout":"normal","mana_cost":"{U}","type_line":"Legendary Creature — Wizard","oracle_text":"","power":"2","toughness":"2"}"#,
    )
}

fn legendary_damage_authority_needs_a_qualifying_pair_instead_of_the_whole_group() {
    let (engine, _, _, objects, opponents) = setup_battlefield(
        MatchId(*b"legend-damage-01"),
        &cards(),
        &[SOURCE, RED_ONE, BLUE_LEGEND, RED_NONLEGEND],
        &[RED_TWO, BLUE_LEGEND],
    );
    let [_, red, blue, nonlegend] = objects.as_slice() else {
        panic!("all permanents");
    };
    assert!(!engine.valid_bands_with_other(&[*red, *blue, *nonlegend]));
    for members in [
        [*red, *blue, *nonlegend],
        [*nonlegend, *red, *blue],
        [*blue, *nonlegend, *red],
    ] {
        assert!(engine.bands_with_other_damage_authority(&members));
    }
    assert!(!engine.bands_with_other_damage_authority(&[*red]));
    assert!(!engine.bands_with_other_damage_authority(&[*red, *nonlegend]));
    assert!(!engine.bands_with_other_damage_authority(&[*blue, opponents[0]]));
    assert!(!engine.bands_with_other_damage_authority(&[*red, opponents[1]]));
    assert!(!engine.bands_with_other_damage_authority(&opponents));
}

fn named_damage_authority_also_survives_an_unrelated_recipient() {
    let named = "00000000-0000-4000-8000-00000000b006";
    let cards = format!(
        "{}\n{}",
        cards(),
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000b006","name":"Generic Named Bander","layout":"normal","mana_cost":"{0}","type_line":"Creature","oracle_text":"This creature has \"bands with other creatures named Generic Named Bander.\"","power":"1","toughness":"2"}"#,
    );
    let (engine, _, _, objects, _) = setup_battlefield(
        MatchId(*b"named-damage-001"),
        &cards,
        &[named, named, RED_NONLEGEND],
        &[],
    );
    assert!(engine.bands_with_other_damage_authority(&objects));
    assert!(!engine.valid_bands_with_other(&objects));
    assert!(!engine.bands_with_other_damage_authority(&[objects[0], objects[2]]));
}

pub(super) fn legendary_bands_with_other_grant_admits_different_names_but_rejects_nonmatches() {
    legendary_damage_authority_needs_a_qualifying_pair_instead_of_the_whole_group();
    named_damage_authority_also_survives_an_unrelated_recipient();
    let (mut engine, _, mut driver, objects, blockers) = setup_battlefield(
        MatchId(*b"legend-band-tst1"),
        &cards(),
        &[SOURCE, RED_ONE, RED_TWO, RED_NONLEGEND, BLUE_LEGEND],
        &[BEARS],
    );
    let [_, red_one, red_two, red_nonlegend, blue_legend] = objects.as_slice() else {
        panic!("all permanents");
    };
    assert!(engine.object_has_keyword(*red_one, "Bands with Other Legendary Creatures"));
    assert!(engine.object_has_keyword(*red_two, "Bands with Other Legendary Creatures"));
    assert!(!engine.object_has_keyword(*red_nonlegend, "Bands with Other Legendary Creatures"));
    assert!(!engine.object_has_keyword(*blue_legend, "Bands with Other Legendary Creatures"));
    assert!(engine.valid_bands_with_other(&[*red_one, *red_two]));
    assert!(!engine.valid_bands_with_other(&[*red_one, *red_nonlegend]));
    assert!(engine.valid_bands_with_other(&[*red_one, *blue_legend]));

    driver.enter_attack_declaration(&mut engine);
    driver.rejected(
        &mut engine,
        PlayerId(1),
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: vec![*red_one, *red_nonlegend],
            defender: PlayerId(2),
            bands: vec![AttackBand {
                attackers: vec![*red_one, *red_nonlegend],
            }],
        },
        CommandRejection::IllegalAttacker,
    );
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: vec![*red_one, *red_two],
            defender: PlayerId(2),
            bands: vec![AttackBand {
                attackers: vec![*red_one, *red_two],
            }],
        },
    );
    driver.pass_window(&mut engine);
    driver.commit(
        &mut engine,
        PlayerId(2),
        MagicCommand::DeclareBlockers {
            blocks: vec![BlockAssignment {
                blocker: blockers[0],
                attacker: *red_one,
            }],
        },
    );
    driver.pass_window(&mut engine);
    let combat = engine.active_flow().combat.as_ref().expect("combat");
    let authorities = engine
        .combat_damage_authorities(combat)
        .expect("damage authorities");
    assert_eq!(authorities.get(&blockers[0]), Some(&PlayerId(1)));
}
