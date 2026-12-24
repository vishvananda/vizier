//! Source-only combat modifiers follow the attacking object.
use super::test_support::{
    CARDS, FOREST, assert_recipient_roots, node_fixture_pack, setup_battlefield_with_pack,
};
use crate::{MagicCommand, MagicEngine};
use vizier_core::{MatchId, PlayerId};

#[test]
fn attacking_turns_on_only_the_attackers_own_static_modifier() {
    const SOURCE: &str = "00000000-0000-4000-8000-00000000f8a1";
    let source = serde_json::json!({"oracle_id":SOURCE,"name":"Attack Guard","layout":"normal","mana_cost":"{0}","type_line":"Creature — Human","power":"2","toughness":"2","oracle_text":"This creature gets +1/+0 as long as it's attacking.\nThis creature has first strike as long as it's attacking."});
    let forest = CARDS.lines().find(|line| line.contains(FOREST)).unwrap();
    let pack = node_fixture_pack(&format!("{source}\n{forest}"));
    let (mut engine, _, mut driver, first, _) =
        setup_battlefield_with_pack(MatchId([130; 16]), pack, &[SOURCE, SOURCE], &[]);
    let first_strike = engine
        .card_pack()
        .catalog()
        .registries
        .keywords
        .id_for("First strike")
        .unwrap();
    let stats = |engine: &MagicEngine, id| {
        let c = engine.current_characteristics(id).unwrap();
        (c.power.unwrap().get(), c.keywords.contains(&first_strike))
    };
    assert_eq!(stats(&engine, first[0]), (2, false));
    assert_eq!(stats(&engine, first[1]), (2, false));
    assert_recipient_roots(&engine);
    driver.enter_attack_declaration(&mut engine);
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: vec![first[0]],
            defender: PlayerId(2),
            bands: Vec::new(),
        },
    );
    assert_eq!(stats(&engine, first[0]), (3, true));
    assert_eq!(stats(&engine, first[1]), (2, false));
    assert_recipient_roots(&engine);
    driver.pass_window(&mut engine);
    driver.finish_turn(&mut engine);
    assert_eq!(stats(&engine, first[0]), (2, false));
    assert_recipient_roots(&engine);
}

#[test]
fn a_counter_on_the_attacker_lifts_its_restriction_on_attacking_alone() {
    use crate::{AbilityActivation, MagicOutcome, Target};
    const SOURCE: &str = "08a5445b-e9e6-44c3-9bc4-aff1b91c18a7";
    const ALLY: &str = "00000000-0000-4000-8000-00000000f8a2";
    let source = serde_json::json!({
        "oracle_id": SOURCE, "name": "Pipsqueak, Rebel Strongarm", "layout": "normal",
        "mana_cost": "{2}{W}", "type_line": "Legendary Creature — Human Rebel Ally",
        "oracle_text": "Pipsqueak can't attack alone unless he has a +1/+1 counter on him.",
        "power": "4", "toughness": "4"
    });
    let ally = serde_json::json!({
        "oracle_id": ALLY, "name": "Counter Giver", "layout": "normal",
        "mana_cost": "{0}", "type_line": "Creature", "power": "1", "toughness": "1",
        "oracle_text": "{0}: Put a +1/+1 counter on target creature."
    });
    let forest = CARDS.lines().find(|line| line.contains(FOREST)).unwrap();
    let pack = node_fixture_pack(&format!("{source}\n{ally}\n{forest}"));
    let player = PlayerId(1);
    for recipient in [0, 1] {
        let (mut engine, _, mut driver, first, _) =
            setup_battlefield_with_pack(MatchId([132; 16]), pack.clone(), &[SOURCE, ALLY], &[]);
        driver.enter_main(&mut engine);
        let activation = AbilityActivation {
            source: first[1],
            ability_ordinal: 0,
        };
        let MagicOutcome::Suspended(choice) = driver.submit(
            &mut engine,
            player,
            MagicCommand::ActivateAbility { activation },
            String::new(),
        ) else {
            panic!("counter recipient");
        };
        driver.commit(
            &mut engine,
            player,
            choice
                .choose_single(Target::Object(first[recipient]))
                .unwrap(),
        );
        driver.resolve(&mut engine);
        driver.enter_attack_declaration(&mut engine);
        let attack = |attackers| MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers,
            defender: PlayerId(2),
            bands: Vec::new(),
        };
        let alone = attack(vec![first[0]]);
        if recipient == 0 {
            driver.commit(&mut engine, player, alone);
        } else {
            driver.rejected(
                &mut engine,
                player,
                alone,
                super::CommandRejection::IllegalAttacker,
            );
            driver.commit(&mut engine, player, attack(first));
        }
        assert_recipient_roots(&engine);
    }
}
