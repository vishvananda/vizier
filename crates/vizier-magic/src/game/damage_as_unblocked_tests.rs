#[path = "damage_as_unblocked_view_tests.rs"]
mod views;

use super::*;

pub(super) fn assert_contract() {
    optional_assignment_offers_defender_and_preserves_blocker_damage();
    assignment_permission_does_not_allow_partial_player_damage();
    a_departed_blocker_does_not_remove_the_permission_or_force_its_use();
    views::assignment_views_roundtrip_roots_and_bind_issued_choices();
}

const SUBJECT: &str = "00000000-0000-4000-8000-00000000f722";
pub(in crate::game) const TEXT: &str =
    "You may have this creature assign its combat damage as though it weren't blocked.";

pub(in crate::game) fn prepared(
    text: &str,
    count: usize,
) -> (MagicEngine, Driver, ObjectId, Vec<ObjectId>) {
    let cards = format!(
        "{CARDS}\n{}",
        serde_json::json!({
            "oracle_id": SUBJECT, "name": "Generic Assignment Creature", "layout": "normal",
            "mana_cost": "{2}", "type_line": "Creature", "oracle_text": text,
            "power": "3", "toughness": "6"
        })
    );
    let (mut engine, _, mut driver, attackers, blockers) = setup_battlefield(
        MatchId(*b"assign-unblock01"),
        &cards,
        &[SUBJECT],
        &vec![BEARS; count],
    );
    let attacker = attackers[0];
    declare_attack(&mut engine, &mut driver, attacker);
    driver.commit(
        &mut engine,
        PlayerId(2),
        MagicCommand::DeclareBlockers {
            blocks: blockers
                .iter()
                .map(|blocker| BlockAssignment {
                    blocker: *blocker,
                    attacker,
                })
                .collect(),
        },
    );
    driver.pass_window(&mut engine);
    (engine, driver, attacker, blockers)
}

fn optional_assignment_offers_defender_and_preserves_blocker_damage() {
    for count in [1, 2] {
        for accept in [true, false] {
            let (mut engine, mut driver, attacker, blockers) = prepared(TEXT, count);
            let combat = engine.active_flow().combat.as_ref().unwrap();
            assert!(matches!(
                combat.attackers[0].block_status,
                crate::state::BlockStatus::BecameBlocked { .. }
            ));
            for player in [PlayerId(1), PlayerId(2)] {
                let view = engine.project(player);
                let offer = view
                    .actions
                    .iter()
                    .find(|offer| offer.kind == VisibleActionKind::AssignCombatDamage);
                if player == PlayerId(1) {
                    let offer = offer.expect("attacker chooses");
                    assert_eq!(offer.object_candidates.len(), count);
                    assert_eq!(offer.player_candidates, [PlayerId(2)]);
                    assert_eq!(offer.damage_defaults.len(), 1);
                    assert_eq!(offer.damage_defaults[0].amount, 3);
                } else {
                    assert!(offer.is_none());
                }
            }
            let assignments = if accept {
                vec![CombatDamageChoice {
                    source: attacker,
                    recipient: CombatDamageTarget::Player(PlayerId(2)),
                    amount: 3,
                }]
            } else {
                blockers
                    .iter()
                    .enumerate()
                    .map(|(i, blocker)| CombatDamageChoice {
                        source: attacker,
                        recipient: CombatDamageTarget::Object(*blocker),
                        amount: if i == 0 { 3 } else { 0 },
                    })
                    .collect()
            };
            driver.commit(
                &mut engine,
                PlayerId(1),
                MagicCommand::AssignCombatDamage { assignments },
            );
            assert_eq!(
                engine.player(PlayerId(2)).unwrap().life,
                CheckedI64::new(if accept { 17 } else { 20 })
            );
            let ObjectRole::Permanent(permanent) =
                &engine.state.objects().get(attacker).unwrap().role
            else {
                panic!("attacker survives")
            };
            assert_eq!(
                permanent.damage.marked,
                CheckedI64::new(2 * i64::try_from(count).unwrap())
            );
        }
    }
}

fn assignment_permission_does_not_allow_partial_player_damage() {
    let (mut engine, mut driver, attacker, blockers) = prepared(TEXT, 1);
    let choices = [
        CombatDamageChoice {
            source: attacker,
            recipient: CombatDamageTarget::Object(blockers[0]),
            amount: 1,
        },
        CombatDamageChoice {
            source: attacker,
            recipient: CombatDamageTarget::Player(PlayerId(2)),
            amount: 2,
        },
    ];
    driver.rejected(
        &mut engine,
        PlayerId(1),
        MagicCommand::AssignCombatDamage {
            assignments: choices.to_vec(),
        },
        CommandRejection::IllegalCombatDamageRecipient,
    );
    let (mut engine, mut driver, attacker, blockers) = prepared(&format!("Trample\n{TEXT}"), 1);
    let choices = [
        CombatDamageChoice {
            source: attacker,
            recipient: CombatDamageTarget::Object(blockers[0]),
            amount: 2,
        },
        CombatDamageChoice {
            source: attacker,
            recipient: CombatDamageTarget::Player(PlayerId(2)),
            amount: 1,
        },
    ];
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::AssignCombatDamage {
            assignments: choices.to_vec(),
        },
    );
    assert_eq!(engine.player(PlayerId(2)).unwrap().life.get(), 19);
    let (engine, _, _, _) = prepared("", 1);
    assert!(
        engine
            .project(PlayerId(1))
            .actions
            .iter()
            .all(|offer| offer.kind != VisibleActionKind::AssignCombatDamage)
    );
}

fn a_departed_blocker_does_not_remove_the_permission_or_force_its_use() {
    for accept in [true, false] {
        let (mut engine, mut driver, attacker, blockers) =
            prepared(&format!("Double strike\n{TEXT}"), 1);
        driver.commit(
            &mut engine,
            PlayerId(1),
            MagicCommand::AssignCombatDamage {
                assignments: vec![CombatDamageChoice {
                    source: attacker,
                    recipient: CombatDamageTarget::Object(blockers[0]),
                    amount: 3,
                }],
            },
        );
        driver.pass_window(&mut engine);
        assert!(
            engine
                .project(PlayerId(1))
                .actions
                .iter()
                .any(|offer| offer.kind == VisibleActionKind::AssignCombatDamage)
        );
        driver.commit(
            &mut engine,
            PlayerId(1),
            MagicCommand::AssignCombatDamage {
                assignments: vec![CombatDamageChoice {
                    source: attacker,
                    recipient: CombatDamageTarget::Player(PlayerId(2)),
                    amount: if accept { 3 } else { 0 },
                }],
            },
        );
        assert_eq!(
            engine.player(PlayerId(2)).unwrap().life.get(),
            if accept { 17 } else { 20 }
        );
    }
}
