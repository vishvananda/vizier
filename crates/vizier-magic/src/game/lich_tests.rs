use super::*;
use crate::ObjectGroupChoiceKind;
use crate::state::{EndReason, ZoneMoveReason};

const LICH: &str = "5b7515f2-7a5a-4e2a-9784-6cbacd768172";
const GAIN_THREE: &str = "00000000-0000-4000-8000-000000000251";

fn cards() -> String {
    format!(
        "{CARDS}\n{}\n{}",
        r#"{"oracle_id":"5b7515f2-7a5a-4e2a-9784-6cbacd768172","name":"Lich","layout":"normal","mana_cost":"{0}","type_line":"Enchantment","oracle_text":"As this enchantment enters, you lose life equal to your life total.\nYou don't lose the game for having 0 or less life.\nIf you would gain life, draw that many cards instead.\nWhenever you're dealt damage, sacrifice that many nontoken permanents. If you can't, you lose the game.\nWhen this enchantment is put into a graveyard from the battlefield, you lose the game.","keywords":[]}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000251","name":"Test Salve","layout":"normal","mana_cost":"{0}","type_line":"Sorcery","oracle_text":"Target player gains 3 life.","keywords":[]}"#,
    )
}

fn resolve_zero_cost_permanent(engine: &mut MagicEngine, driver: &mut Driver, oracle: &str) {
    let object = object_in(engine, Some(PlayerId(1)), ZoneKind::Hand, oracle);
    driver.commit(engine, PlayerId(1), MagicCommand::CastSpell { object });
    driver.pass_window(engine);
}

#[test]
fn entry_loses_the_current_life_total_without_losing_the_game() {
    let source = cards();
    let mut engine = engine_with_card_source_and_opening(
        MatchId(*b"lich-entry-test1"),
        &source,
        &[BEARS, BEARS, LICH],
        &[BEARS, BEARS, BEARS],
        1,
    );
    let mut driver = Driver::new();
    let definition = engine.pack.id_for_oracle(LICH).expect("Lich definition");
    let abilities = engine
        .pack
        .abilities(definition)
        .iter()
        .map(|ability| ability.id)
        .collect::<Vec<_>>();
    assert_eq!(engine.pack.entry_event_programs(&abilities).len(), 1);
    let initial = engine.state.clone();
    resolve_zero_cost_permanent(&mut engine, &mut driver, LICH);

    assert_eq!(engine.player(PlayerId(1)).expect("player").life.get(), 0);
    assert!(matches!(
        engine.state.status,
        crate::state::MatchStatus::InProgress
    ));
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
        engine.state
    );
}

#[test]
fn life_gain_is_replaced_once_with_individual_draws() {
    let source = cards();
    let mut engine = engine_with_card_source_and_opening(
        MatchId(*b"lich-gain-test01"),
        &source,
        &[BEARS, BEARS, BEARS, BEARS, GAIN_THREE, LICH],
        &[BEARS; 6],
        2,
    );
    let mut driver = Driver::new();
    resolve_zero_cost_permanent(&mut engine, &mut driver, LICH);
    let hand_before = engine
        .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))
        .len();
    let spell = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, GAIN_THREE);
    driver.cast_target(&mut engine, PlayerId(1), spell, Target::Player(PlayerId(1)));
    driver.pass_window(&mut engine);

    assert_eq!(engine.player(PlayerId(1)).expect("player").life.get(), 0);
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))
            .len(),
        hand_before - 1 + 3
    );
    let last = engine.batches().last().expect("gain resolution");
    assert_eq!(
        last.events
            .iter()
            .filter(|event| matches!(event.kind, MagicEventKind::CardsDrawn { .. }))
            .count(),
        3
    );
    assert!(last
        .events
        .iter()
        .all(|event| !matches!(event.kind, MagicEventKind::LifeChanged { after, before, .. } if after > before)));
}

#[test]
fn multiple_liches_replace_one_life_event_only_once() {
    let source = cards();
    let (engine, _, _, _, _) =
        setup_battlefield(MatchId(*b"lich-multiple-01"), &source, &[LICH, LICH], &[]);
    let player = PlayerId(1);
    let before = engine.player(player).expect("player").life;
    let plan = super::super::life_replacement::plan(
        &engine,
        super::super::command::BoundaryPlan {
            reveal_grants: Vec::new(),
            payment_prefix: Vec::new(),
            before: vec![MagicEventKind::LifeChanged {
                game: engine.state.root_game,
                player,
                before,
                after: before.checked_add(3_i64.into()).expect("life"),
            }],
            before_zone_change_batches: Vec::new(),
            middle: Vec::new(),
            middle_zone_change_batches: Vec::new(),
            post_middle: Vec::new(),
            conditional_zone_moves: Vec::new(),
            library_edits: Vec::new(),
            draws: Vec::new(),
            lifelink: None,
            ordered_draws: Vec::new(),
            random_discards: Vec::new(),
            zone_change_batches: Vec::new(),
            post_zone_change_library_edits: Vec::new(),
            after: Vec::new(),
            mana_activations: Vec::new(),
        },
    )
    .expect("life replacement");
    assert!(plan.before.is_empty());
    assert_eq!(plan.draws.len(), 1);
    assert_eq!(plan.draws[0].count, 3);
}

#[test]
fn damage_uses_one_exact_simultaneous_nontarget_sacrifice_choice() {
    let source = cards();
    let (mut engine, _, mut driver, first, second) = setup_battlefield(
        MatchId(*b"lich-damage-tst1"),
        &source,
        &[LICH, BEARS, BEARS, BEARS],
        &[BEARS],
    );
    engine.batches.clear();
    engine.idempotency.clear();
    engine.initial_state = crate::game::share_state(engine.state.clone());
    let initial = engine.state.clone();
    deal_damage_to_player(&mut engine, second[0], PlayerId(1), 2, 900);
    let decision = resolve_top_to_group(&mut engine, &mut driver);
    assert_eq!(decision.kind, ObjectGroupChoiceKind::SacrificePermanents);
    assert_eq!((decision.minimum, decision.maximum), (2, 2));
    assert!(!decision.ordered);
    assert!(decision.choose(Vec::new()).is_none());
    let selected = vec![first[1], first[2]];
    let command = decision.choose(selected.clone()).expect("exact sacrifice");
    let meta = driver.meta(&engine, decision.player);
    let outcome = engine.submit(meta, command.clone());
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert_eq!(
        engine.submit(meta, command),
        outcome,
        "resume is idempotent"
    );
    driver.next_command += 1;

    let sacrifice_batch = engine
        .batches()
        .last()
        .expect("resolution")
        .events
        .iter()
        .find_map(|event| match &event.kind {
            MagicEventKind::ZoneChanged(batch)
                if batch
                    .transitions
                    .iter()
                    .any(|transition| selected.contains(&transition.old_object)) =>
            {
                Some(batch)
            }
            _ => None,
        })
        .expect("simultaneous sacrifice batch");
    assert_eq!(sacrifice_batch.transitions.len(), 2);
    assert!(
        sacrifice_batch
            .transitions
            .iter()
            .all(|transition| transition.reason == ZoneMoveReason::Sacrifice)
    );
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
        engine.state
    );
}

#[test]
fn putting_lich_in_a_graveyard_causes_a_rule_directed_loss() {
    let source = cards();
    let (mut engine, _, mut driver, first, _) =
        setup_battlefield(MatchId(*b"lich-leaves-test"), &source, &[LICH], &[]);
    move_permanent_to_graveyard(&mut engine, first[0], 901);
    driver.pass_window(&mut engine);
    assert!(matches!(
        engine.player(PlayerId(1)).expect("player").participation,
        crate::state::PlayerParticipation::Lost {
            reason: EndReason::Rule(super::super::loss::DIRECTED_LOSS_RULE),
            ..
        }
    ));
}

#[test]
fn insufficient_permanents_sacrifices_all_and_loses_in_the_same_resolution() {
    for damage in [5, 70_000] {
        assert_sacrifice_shortfall(damage);
    }
}

fn assert_sacrifice_shortfall(damage: i64) {
    let source = cards();
    let (mut engine, _, mut driver, first, second) = setup_battlefield(
        MatchId(*b"lich-shortage-01"),
        &source,
        &[LICH, BEARS],
        &[BEARS],
    );
    deal_damage_to_player(&mut engine, second[0], PlayerId(1), damage, 902);
    let PriorityState::Window { holder, .. } = engine.active_flow().priority else {
        panic!("trigger priority")
    };
    driver.commit(&mut engine, holder, MagicCommand::PassPriority);
    let PriorityState::Window { holder, .. } = engine.active_flow().priority else {
        panic!("second trigger priority")
    };
    let outcome = driver.submit(
        &mut engine,
        holder,
        MagicCommand::PassPriority,
        "resolve insufficient Lich sacrifice".to_owned(),
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert!(matches!(
        engine.player(PlayerId(1)).expect("player").participation,
        crate::state::PlayerParticipation::Lost {
            reason: EndReason::Rule(super::super::loss::DIRECTED_LOSS_RULE),
            ..
        }
    ));
    let sacrificed = engine
        .batches()
        .last()
        .expect("resolution")
        .events
        .iter()
        .find_map(|event| match &event.kind {
            MagicEventKind::ZoneChanged(batch)
                if batch
                    .transitions
                    .iter()
                    .any(|transition| first.contains(&transition.old_object)) =>
            {
                Some(batch)
            }
            _ => None,
        })
        .expect("all available permanents sacrificed");
    assert_eq!(sacrificed.transitions.len(), 4);
}

fn deal_damage_to_player(
    engine: &mut MagicEngine,
    source: ObjectId,
    player: PlayerId,
    amount: i64,
    command: u64,
) {
    let damage = crate::state::DamageEvent {
        results: Vec::new(),
        assignments: vec![crate::state::DamageSourceAssignment {
            source: ObjectReference::Live(source),
            combat: false,
            deathtouch: false,
            infect: None,
            recipients: vec![crate::state::DamageRecipient::Player {
                game: engine.state.root_game,
                player,
                amount: amount.into(),
            }],
            exceptions: crate::state::DamageExceptions::default(),
        }],
        prevention: Vec::new(),
    };
    let outcome = engine.commit_with_state_based(
        MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(command),
            actor: ActorId(1),
            player: PlayerId(1),
            base_revision: engine.state.revision,
            origin: crate::CommandOrigin::System,
        },
        RulesSource::Rule(RuleTag(999)),
        vec![MagicEventKind::DamageDealt(damage)],
        engine.active_player().expect("active player"),
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

fn resolve_top_to_group(
    engine: &mut MagicEngine,
    driver: &mut Driver,
) -> crate::PendingObjectGroupDecision {
    let PriorityState::Window { holder, .. } = engine.active_flow().priority else {
        panic!("trigger priority")
    };
    driver.commit(engine, holder, MagicCommand::PassPriority);
    let PriorityState::Window { holder, .. } = engine.active_flow().priority else {
        panic!("second trigger priority")
    };
    let outcome = driver.submit(
        engine,
        holder,
        MagicCommand::PassPriority,
        "resolve Lich damage trigger".to_owned(),
    );
    let MagicOutcome::SuspendedObjectGroup(decision) = outcome else {
        panic!("Lich sacrifice choice: {outcome:?}")
    };
    decision
}

fn move_permanent_to_graveyard(engine: &mut MagicEngine, object: ObjectId, command: u64) {
    let owner = engine.owner(object).expect("owner");
    let request = ZoneChangeRequest::move_to(
        object,
        engine.state.root_game,
        engine.location(ZoneKind::Graveyard, Some(owner)),
        RegionPlacement::Top,
        ObjectRole::ZoneCard,
    );
    let batch = engine.zone_batch(&[request]).expect("zone batch");
    let outcome = engine.commit_with_state_based(
        MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(command),
            actor: ActorId(1),
            player: PlayerId(1),
            base_revision: engine.state.revision,
            origin: crate::CommandOrigin::System,
        },
        RulesSource::Rule(RuleTag(999)),
        vec![MagicEventKind::ZoneChanged(batch)],
        engine.active_player().expect("active player"),
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

/// The lifelink gain of combat damage becomes draws, and the first of them may
/// be dredged (rules 614.1a, 702.15b, 702.52a).
#[test]
fn a_lich_draw_for_combat_lifelink_asks_for_the_dredge() {
    const DREDGER: &str = "00000000-0000-4000-8000-000000000253";
    const LIFELINKER: &str = "00000000-0000-4000-8000-000000000254";
    let source = format!(
        "{}\n{}\n{}",
        cards(),
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000253","name":"Test Dredger","layout":"normal","mana_cost":"{0}","type_line":"Creature — Zombie","oracle_text":"Dredge 2","power":"1","toughness":"1","keywords":["Dredge"]}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000254","name":"Test Lifelinker","layout":"normal","mana_cost":"{0}","type_line":"Creature — Knight","oracle_text":"Lifelink","power":"2","toughness":"2","keywords":["Lifelink"]}"#,
    );
    let pack = crate::CardPack::from_json_lines(&source).expect("card pack");
    let card = |oracle: &str, owner, zone| crate::PuzzleCard {
        definition: pack.id_for_oracle(oracle).expect("definition"),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut cards = vec![
        card(LICH, PlayerId(1), ZoneKind::Battlefield),
        card(LIFELINKER, PlayerId(1), ZoneKind::Battlefield),
        card(DREDGER, PlayerId(1), ZoneKind::Graveyard),
    ];
    for _ in 0..4 {
        cards.push(card(BEARS, PlayerId(1), ZoneKind::Library));
        cards.push(card(BEARS, PlayerId(2), ZoneKind::Library));
    }
    let attacker = pack.id_for_oracle(LIFELINKER).expect("definition");
    let mut engine = MagicEngine::new_puzzle(
        MatchId(*b"lich-dredge-cmbt"),
        [53; 32],
        pack,
        &crate::PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .expect("puzzle");
    let attacker = *engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .find(|object| engine.card_definition(**object) == Some(attacker))
        .expect("lifelink creature");
    let mut driver = Driver::new();
    declare_attack(&mut engine, &mut driver, attacker);
    driver.commit(
        &mut engine,
        PlayerId(2),
        MagicCommand::DeclareBlockers { blocks: Vec::new() },
    );
    for _ in 0..4 {
        if engine.pending_replacement_decision().is_some() {
            break;
        }
        driver.pass_holder(&mut engine);
    }
    let decision = engine.pending_replacement_decision().expect("dredge offer");
    assert_eq!(decision.player, PlayerId(1));
    if let Some(pending) = engine.pending_command_id() {
        driver.next_command = pending.0;
    }
    // Option 1 skips the draw; the dredge replacement then mills.
    let command = decision.choose(1).expect("dredge");
    driver.commit(&mut engine, PlayerId(1), command);

    let zone = |engine: &MagicEngine, kind| {
        engine
            .objects_in(engine.location(kind, Some(PlayerId(1))))
            .len()
    };
    assert_eq!(engine.player(PlayerId(1)).expect("player").life.get(), 20);
    assert_eq!(engine.player(PlayerId(2)).expect("defender").life.get(), 18);
    // The dredged card, then one ordinary draw of the two.
    assert_eq!(zone(&engine, ZoneKind::Hand), 2);
    assert_eq!(zone(&engine, ZoneKind::Library), 1);
    assert_eq!(zone(&engine, ZoneKind::Graveyard), 2);
}
