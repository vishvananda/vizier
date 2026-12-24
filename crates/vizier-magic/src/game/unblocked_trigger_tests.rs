use super::*;
use crate::state::StackAbilityKind;

const MERCHANT: &str = "00000000-0000-4000-8000-000000000248";

fn merchant_cards() -> String {
    format!(
        "{CARDS}\n{}",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000248","name":"Any Merchant","layout":"normal","mana_cost":"{U}","type_line":"Creature — Human","oracle_text":"Whenever this creature attacks and isn't blocked, you gain 2 life.","power":"0","toughness":"2"}"#,
    )
}

fn sliver_frenzy_cards() -> String {
    format!(
        "{CARDS}\n{}\n{}",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000009501","name":"Generic Sliver Frenzy Lord","layout":"normal","mana_cost":"{1}{R}","type_line":"Creature — Sliver","oracle_text":"All Sliver creatures have frenzy 1. (Whenever a Sliver attacks and isn't blocked, it gets +1/+0 until end of turn.)","power":"1","toughness":"1","keywords":[],"produced_mana":null}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000009502","name":"Generic Sliver Creature","layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Sliver","oracle_text":"","power":"2","toughness":"2","keywords":[],"produced_mana":null}"#,
    )
}

fn triggered_abilities(engine: &MagicEngine) -> usize {
    engine
        .stack_objects()
        .iter()
        .copied()
        .filter(|object| {
            matches!(
                engine.state.objects().get(*object).map(|object| &object.role),
                Some(ObjectRole::StackAbility(ability))
                    if matches!(ability.kind, StackAbilityKind::Triggered { .. })
            )
        })
        .count()
}

#[test]
fn unblocked_attacker_trigger_observes_the_blockers_boundary() {
    let cards = merchant_cards();
    let (mut engine, _, mut driver, merchant, _) =
        setup_two_creatures(MatchId(*b"unblocked-life-1"), &cards, MERCHANT, BEARS);
    declare_attack(&mut engine, &mut driver, merchant);
    driver.commit(
        &mut engine,
        PlayerId(2),
        MagicCommand::DeclareBlockers { blocks: Vec::new() },
    );

    assert_eq!(triggered_abilities(&engine), 1);
    driver.pass_window(&mut engine);
    assert_eq!(engine.player(PlayerId(1)).expect("player").life.get(), 22);

    let cards = sliver_frenzy_cards();
    let (mut engine, _, mut driver, attackers, _blockers) = setup_battlefield(
        MatchId(*b"sliver-frenzy!!!"),
        &cards,
        &[
            "00000000-0000-4000-8000-000000009501",
            "00000000-0000-4000-8000-000000009502",
        ],
        &["00000000-0000-4000-8000-000000009502"],
    );
    let [lord, sliver] = attackers.as_slice() else {
        panic!("two Sliver attackers");
    };
    driver.enter_attack_declaration(&mut engine);
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: vec![*sliver],
            defender: PlayerId(2),
            bands: Vec::new(),
        },
    );
    driver.pass_window(&mut engine);
    driver.commit(
        &mut engine,
        PlayerId(2),
        MagicCommand::DeclareBlockers { blocks: Vec::new() },
    );
    assert_eq!(triggered_abilities(&engine), 1);
    driver.pass_window(&mut engine);
    assert_eq!(
        engine
            .current_characteristics(*lord)
            .expect("Frenzy Lord")
            .power,
        Some(CheckedI64::new(1))
    );
    assert_eq!(
        engine
            .current_characteristics(*sliver)
            .expect("unblocked Sliver")
            .power,
        Some(CheckedI64::new(3))
    );
    super::super::subtype_grant_tests::assert_subtype_keywords_reach_both_controllers_and_only_matching_permanents();
    super::super::hexproof_tests::hexproof_rejects_opposing_targeting_but_allows_its_controller();
    super::super::shroud_tests::shroud_rejects_both_controllers_only_on_the_battlefield();
    assert_granted_frenzy_stacks_and_lasts_past_combat_but_not_the_turn();
}

#[test]
fn blocked_attacker_does_not_create_an_unblocked_trigger() {
    let cards = merchant_cards();
    let (mut engine, _, mut driver, merchant, blocker) =
        setup_two_creatures(MatchId(*b"blocked-no-life1"), &cards, MERCHANT, BEARS);
    declare_attack(&mut engine, &mut driver, merchant);
    driver.commit(
        &mut engine,
        PlayerId(2),
        MagicCommand::DeclareBlockers {
            blocks: vec![BlockAssignment {
                blocker,
                attacker: merchant,
            }],
        },
    );

    assert_eq!(triggered_abilities(&engine), 0);
    assert_eq!(engine.player(PlayerId(1)).expect("player").life.get(), 20);
}

fn assert_granted_frenzy_stacks_and_lasts_past_combat_but_not_the_turn() {
    let cards = sliver_frenzy_cards();
    let (mut engine, _, mut driver, attackers, _) = setup_battlefield(
        MatchId(*b"frenzy-stack-001"),
        &cards,
        &[
            "00000000-0000-4000-8000-000000009501",
            "00000000-0000-4000-8000-000000009501",
            "00000000-0000-4000-8000-000000009502",
        ],
        &[],
    );
    let attacker = attackers[2];
    declare_attack(&mut engine, &mut driver, attacker);
    driver.commit(
        &mut engine,
        PlayerId(2),
        MagicCommand::DeclareBlockers { blocks: Vec::new() },
    );
    let order = engine
        .pending_trigger_order_decision()
        .expect("two granted triggers need ordering");
    assert_eq!(order.candidates.len(), 2);
    let mut answer_meta = driver.meta(&engine, PlayerId(1));
    answer_meta.command_id = engine
        .in_flight
        .as_ref()
        .expect("ordering cursor")
        .meta
        .command_id;
    let answer = order
        .choose(order.candidates.clone())
        .expect("valid trigger order");
    assert!(matches!(
        engine.submit(answer_meta, answer),
        MagicOutcome::Committed(_)
    ));
    assert_eq!(triggered_abilities(&engine), 2);
    driver.pass_window(&mut engine);
    driver.pass_window(&mut engine);
    assert_eq!(
        engine
            .current_characteristics(attacker)
            .expect("attacker")
            .power,
        Some(CheckedI64::new(4))
    );
    for _ in 0..8 {
        if engine.active_flow().turn.phase == PhaseKind::PostcombatMain {
            break;
        }
        driver.pass_window(&mut engine);
    }
    assert_eq!(engine.active_flow().turn.phase, PhaseKind::PostcombatMain);
    assert_eq!(
        engine
            .current_characteristics(attacker)
            .expect("attacker")
            .power,
        Some(CheckedI64::new(4))
    );
    driver.finish_turn(&mut engine);
    assert_eq!(
        engine
            .current_characteristics(attacker)
            .expect("attacker")
            .power,
        Some(CheckedI64::new(2))
    );
}
