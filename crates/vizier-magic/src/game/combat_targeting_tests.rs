use super::test_support::{BEARS, CARDS, setup_battlefield};
use super::{MagicCommand, MagicOutcome, Target};
use crate::BlockAssignment;
use vizier_core::{MatchId, PlayerId};

const SOURCE: &str = "00000000-0000-4000-8000-000000009995";

pub(super) fn activated_ability_can_target_an_attacker_or_blocker() {
    let cards = format!(
        "{CARDS}\n{}",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000009995","name":"Combat Target Source","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"{0}: This artifact deals 1 damage to target attacking or blocking creature.","keywords":[],"produced_mana":null}"#,
    );
    let (mut engine, _, mut driver, attackers, blockers) = setup_battlefield(
        MatchId(*b"combat-targeting"),
        &cards,
        &[SOURCE, BEARS, BEARS],
        &[BEARS],
    );
    let [source, attacker, bystander] = attackers.as_slice() else {
        panic!("source and attacker");
    };
    let [blocker] = blockers.as_slice() else {
        panic!("blocker");
    };

    super::test_support::declare_attack(&mut engine, &mut driver, *attacker);
    driver.commit(
        &mut engine,
        PlayerId(2),
        MagicCommand::DeclareBlockers {
            blocks: vec![BlockAssignment {
                blocker: *blocker,
                attacker: *attacker,
            }],
        },
    );

    let player = engine.priority_holder().expect("combat priority");
    let command = MagicCommand::ActivateAbility {
        activation: super::AbilityActivation {
            source: *source,
            ability_ordinal: 0,
        },
    };
    let outcome = driver.submit(&mut engine, player, command, "combat target query".into());
    let MagicOutcome::Suspended(decision) = outcome else {
        panic!("target selection should be available: {outcome:?}");
    };

    assert!(decision.choose_single(Target::Object(*bystander)).is_none());
    assert!(
        decision
            .choose_single(Target::Player(PlayerId(2)))
            .is_none()
    );
    assert!(
        decision.choose_single(Target::Object(*attacker)).is_some(),
        "attacking creature should be a legal target"
    );
    assert!(
        decision.choose_single(Target::Object(*blocker)).is_some(),
        "blocking creature should be a legal target"
    );
}

pub(super) fn targeted_prevention_protects_a_recipient_from_combat_damage() {
    const PREVENTER: &str = "00000000-0000-4000-8000-000000009996";
    const SOURCE: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000009996","name":"Combat Shield Source","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"{0}: Prevent the next 1 damage that would be dealt to any target this turn.","keywords":[],"produced_mana":null}"#;
    let cards = format!("{CARDS}\n{SOURCE}");
    let (mut engine, _, mut driver, permanents, _) = setup_battlefield(
        MatchId(*b"combat-shield-01"),
        &cards,
        &[PREVENTER, BEARS],
        &[],
    );
    let [preventer, attacker] = permanents.as_slice() else {
        panic!("preventer and attacker");
    };

    super::test_support::declare_attack(&mut engine, &mut driver, *attacker);
    driver.commit(
        &mut engine,
        PlayerId(2),
        MagicCommand::DeclareBlockers { blocks: Vec::new() },
    );
    let player = engine.priority_holder().expect("combat priority");
    let command = MagicCommand::ActivateAbility {
        activation: super::AbilityActivation {
            source: *preventer,
            ability_ordinal: 0,
        },
    };
    let MagicOutcome::Suspended(decision) = driver.submit(
        &mut engine,
        player,
        command,
        "target combat damage recipient".into(),
    ) else {
        panic!("prevention target selection");
    };
    let answer = decision
        .choose_single(Target::Player(PlayerId(2)))
        .expect("defending player is a legal prevention target");
    driver.commit(&mut engine, player, answer);
    driver.resolve(&mut engine);
    driver.pass_window(&mut engine);

    assert_eq!(
        engine.player(PlayerId(2)).expect("defender").life.get(),
        19,
        "the shield prevents one of the attacker's two damage"
    );
}
