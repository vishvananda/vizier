use super::*;

const LIMITED: &str = "00000000-0000-4000-8000-00000000f731";

fn cards(extra: &str) -> String {
    let attacker = serde_json::json!({
        "oracle_id": LIMITED, "name": "Generic Limited Attacker", "layout": "normal",
        "mana_cost": "{2}", "type_line": "Creature", "power": "2", "toughness": "5",
        "oracle_text": format!("This creature can't be blocked by more than one creature.{extra}")
    });
    format!("{CARDS}\n{attacker}")
}

pub(super) fn zero_and_one_blocker_are_legal_but_multiple_blockers_are_rejected() {
    let cards = cards("");
    for count in 0..=3 {
        let (mut engine, _, mut driver, attackers, blockers) = setup_battlefield(
            MatchId(*b"block-limit-0001"),
            &cards,
            &[LIMITED],
            &[BEARS, BEARS, BEARS],
        );
        declare_attack(&mut engine, &mut driver, attackers[0]);
        let command = MagicCommand::DeclareBlockers {
            blocks: blockers
                .iter()
                .take(count)
                .map(|blocker| BlockAssignment {
                    blocker: *blocker,
                    attacker: attackers[0],
                })
                .collect(),
        };
        if count <= 1 {
            driver.commit(&mut engine, PlayerId(2), command);
        } else {
            driver.rejected(
                &mut engine,
                PlayerId(2),
                command,
                CommandRejection::IllegalBlocker,
            );
        }
    }
}

pub(super) fn mandatory_blocks_maximize_only_legal_declarations() {
    for extra in [
        "\nAll creatures able to block this creature do so.",
        "\nMenace\nAll creatures able to block this creature do so.",
    ] {
        let cards = cards(extra);
        let (mut engine, _, mut driver, attackers, blockers) = setup_battlefield(
            MatchId(*b"block-limit-0002"),
            &cards,
            &[LIMITED],
            &[BEARS, BEARS],
        );
        declare_attack(&mut engine, &mut driver, attackers[0]);
        if extra.contains("Menace") {
            for count in 1..=2 {
                driver.rejected(
                    &mut engine,
                    PlayerId(2),
                    MagicCommand::DeclareBlockers {
                        blocks: blockers
                            .iter()
                            .take(count)
                            .map(|blocker| BlockAssignment {
                                blocker: *blocker,
                                attacker: attackers[0],
                            })
                            .collect(),
                    },
                    CommandRejection::IllegalBlocker,
                );
            }
        } else {
            driver.rejected(
                &mut engine,
                PlayerId(2),
                MagicCommand::DeclareBlockers { blocks: Vec::new() },
                CommandRejection::IllegalBlocker,
            );
        }
        let blocks = if extra.contains("Menace") {
            Vec::new()
        } else {
            vec![BlockAssignment {
                blocker: blockers[0],
                attacker: attackers[0],
            }]
        };
        driver.commit(
            &mut engine,
            PlayerId(2),
            MagicCommand::DeclareBlockers { blocks },
        );
    }
}

#[test]
fn all_defending_creatures_constrains_each_attackers_blocks_separately() {
    let evader = serde_json::json!({
        "oracle_id": LIMITED, "name": "Generic Group Evader", "layout": "normal",
        "mana_cost": "{2}", "type_line": "Creature", "power": "2", "toughness": "5",
        "oracle_text": "This creature can't be blocked unless all creatures defending player controls block it."
    });
    let (mut engine, _, mut driver, attackers, blockers) = setup_battlefield(
        MatchId([73; 16]),
        &format!("{CARDS}\n{evader}"),
        &[LIMITED, BEARS],
        &[BEARS, BEARS, BEARS],
    );
    driver.enter_attack_declaration(&mut engine);
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: attackers.clone(),
            defender: PlayerId(2),
            bands: Vec::new(),
        },
    );
    driver.pass_window(&mut engine);
    let declare = |count| MagicCommand::DeclareBlockers {
        blocks: blockers
            .iter()
            .enumerate()
            .map(|(index, blocker)| BlockAssignment {
                blocker: *blocker,
                attacker: attackers[usize::from(index >= count)],
            })
            .collect(),
    };
    for count in [1, 2] {
        driver.rejected(
            &mut engine,
            PlayerId(2),
            declare(count),
            CommandRejection::IllegalBlocker,
        );
    }
    driver.commit(&mut engine, PlayerId(2), declare(3));
}
