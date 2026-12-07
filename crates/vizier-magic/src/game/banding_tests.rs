use super::*;

fn declare_band(engine: &mut MagicEngine, driver: &mut Driver, attackers: Vec<ObjectId>) {
    let active = engine.active_player().expect("active player");
    let defender = engine.next_player(active);
    driver.enter_attack_declaration(engine);
    driver.commit(
        engine,
        active,
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            bands: vec![AttackBand {
                attackers: attackers.clone(),
            }],
            attackers,
            defender,
        },
    );
    driver.pass_window(engine);
}

#[test]
fn attack_band_requires_banding_and_at_most_one_nonbanding_member() {
    let cards = combat_keyword_cards();
    let (mut engine, _, mut driver, creatures, _) = setup_battlefield(
        MatchId(*b"band-admit-00001"),
        &cards,
        &[BEARS, BEARS, BANDER],
        &[BEARS],
    );
    let first_bear = creatures[0];
    let second_bear = creatures[1];
    let bander = creatures[2];
    driver.enter_attack_declaration(&mut engine);
    driver.rejected(
        &mut engine,
        PlayerId(1),
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: vec![first_bear, second_bear],
            defender: PlayerId(2),
            bands: vec![AttackBand {
                attackers: vec![first_bear, second_bear],
            }],
        },
        CommandRejection::IllegalAttacker,
    );
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: vec![bander, first_bear],
            defender: PlayerId(2),
            bands: vec![AttackBand {
                attackers: vec![bander, first_bear],
            }],
        },
    );
    let combat = engine.active_flow().combat.as_ref().expect("combat");
    assert_eq!(combat.attackers[0].band, combat.attackers[1].band);
    assert!(combat.attackers[0].band.is_some());
    super::bands_with_other::legendary_bands_with_other_grant_admits_different_names_but_rejects_nonmatches();
}

#[test]
fn blocking_a_ground_bandmate_also_blocks_the_flying_bander() {
    let cards = combat_keyword_cards();
    let (mut engine, initial, mut driver, attackers, blockers) = setup_battlefield(
        MatchId(*b"band-flying-0001"),
        &cards,
        &[FLYING_BANDER, BEARS],
        &[BEARS],
    );
    let flyer = attackers[0];
    let ground = attackers[1];
    let blocker = blockers[0];
    declare_band(&mut engine, &mut driver, vec![flyer, ground]);
    let mut projection = ViewerProjection::new(PlayerId(2), 1);
    let view = engine.project_with(&mut projection);
    let preview = view
        .actions
        .iter()
        .find(|a| a.kind == VisibleActionKind::DeclareBlockers)
        .and_then(|a| a.preview.as_ref())
        .expect("public block preview");
    assert_eq!(preview.blocks.len(), 1);
    let group = &preview.blocks[0].groups[0];
    assert_eq!(projection.resolve(group.attacker), Some(ground));
    assert_eq!(
        group
            .members
            .iter()
            .map(|h| projection.resolve(*h).unwrap())
            .collect::<Vec<_>>(),
        vec![flyer, ground]
    );

    driver.commit(
        &mut engine,
        PlayerId(2),
        MagicCommand::DeclareBlockers {
            blocks: vec![BlockAssignment {
                blocker,
                attacker: ground,
            }],
        },
    );
    let combat = engine.active_flow().combat.as_ref().expect("combat");
    assert_eq!(combat.blockers[0].attackers, vec![flyer, ground]);
    assert!(combat.attackers.iter().all(|attacker| matches!(
        attacker.block_status,
        crate::state::BlockStatus::BecameBlocked { .. }
    )));
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
        engine.state
    );
}

#[test]
fn banding_damage_waits_for_active_and_defending_authorities() {
    let cards = combat_keyword_cards();
    let (mut engine, initial, mut driver, attackers, blockers) = setup_battlefield(
        MatchId(*b"band-authority01"),
        &cards,
        &[BANDER, BEARS],
        &[BANDER],
    );
    let attacking_bander = attackers[0];
    let attacking_bear = attackers[1];
    let blocking_bander = blockers[0];
    declare_band(
        &mut engine,
        &mut driver,
        vec![attacking_bander, attacking_bear],
    );
    driver.commit(
        &mut engine,
        PlayerId(2),
        MagicCommand::DeclareBlockers {
            blocks: vec![BlockAssignment {
                blocker: blocking_bander,
                attacker: attacking_bear,
            }],
        },
    );
    driver.pass_window(&mut engine);
    let active_sources = engine
        .project(PlayerId(1))
        .actions
        .iter()
        .filter(|offer| offer.kind == VisibleActionKind::AssignCombatDamage)
        .filter_map(|offer| offer.source)
        .collect::<Vec<_>>();
    let defending_sources = engine
        .project(PlayerId(2))
        .actions
        .iter()
        .filter(|offer| offer.kind == VisibleActionKind::AssignCombatDamage)
        .filter_map(|offer| offer.source)
        .collect::<Vec<_>>();
    assert_eq!(active_sources.len(), 1);
    assert_eq!(defending_sources.len(), 2);

    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::AssignCombatDamage {
            assignments: vec![
                CombatDamageChoice {
                    source: blocking_bander,
                    recipient: CombatDamageTarget::Object(attacking_bander),
                    amount: 1,
                },
                CombatDamageChoice {
                    source: blocking_bander,
                    recipient: CombatDamageTarget::Object(attacking_bear),
                    amount: 0,
                },
            ],
        },
    );
    assert!(
        engine
            .batches()
            .last()
            .expect("partial batch")
            .events
            .iter()
            .all(|event| !matches!(event.kind, MagicEventKind::DamageDealt(_)))
    );
    driver.commit(
        &mut engine,
        PlayerId(2),
        MagicCommand::AssignCombatDamage {
            assignments: vec![
                CombatDamageChoice {
                    source: attacking_bander,
                    recipient: CombatDamageTarget::Object(blocking_bander),
                    amount: 1,
                },
                CombatDamageChoice {
                    source: attacking_bear,
                    recipient: CombatDamageTarget::Object(blocking_bander),
                    amount: 2,
                },
            ],
        },
    );
    assert!(
        engine
            .batches()
            .last()
            .expect("damage batch")
            .events
            .iter()
            .any(|event| matches!(event.kind, MagicEventKind::DamageDealt(_)))
    );
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
        engine.state
    );
}
