use super::super::super::MagicCommand;
use super::super::super::test_support::{BEARS, CARDS, move_to_zone, setup_battlefield};
use super::*;
use crate::state::{ObjectRole, ZoneKind};
use vizier_core::MatchId;

const SUBJECT: &str = "00000000-0000-4000-8000-00000000fac7";
fn cards() -> String {
    let source = serde_json::json!({"oracle_id":SUBJECT,"name":"Generic Pack Observer", "layout":"normal", "type_line":"Creature", "power":"2","toughness":"3","mana_cost":"{0}", "oracle_text":"Pack tactics — Whenever this creature attacks, if you attacked with creatures with total power 6 or greater this combat, put a +1/+1 counter on this creature.","keywords":["Pack tactics"]});
    format!("{CARDS}\n{source}")
}

fn pack_tactics_counts_only_declared_creatures_and_keeps_the_historical_result() {
    let (mut engine, _, mut driver, allies, _) = setup_battlefield(
        MatchId(*b"pack-tactics-sum"),
        &cards(),
        &[SUBJECT, BEARS, BEARS, BEARS],
        &[],
    );
    for (attackers, count) in [
        (vec![allies[0]], 0),
        (allies[..2].to_vec(), 0),
        (allies[..3].to_vec(), 1),
        (allies.clone(), 1),
        (allies[1..].to_vec(), 0),
    ] {
        let observed = super::super::observe_attackers(
            &engine,
            &attackers,
            PlayerId(2),
            engine.state.next_event,
        )
        .unwrap();
        assert_eq!(observed.len(), count);
    }
    driver.enter_attack_declaration(&mut engine);
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::DeclareAttackers {
            attackers: allies[..3].to_vec(),
            defender: PlayerId(2),
            attacker_defenders: vec![],
            bands: vec![],
        },
    );
    move_to_zone(
        &mut engine,
        allies[1],
        ZoneKind::Graveyard,
        Some(PlayerId(1)),
        ObjectRole::ZoneCard,
        900,
    );
    driver.pass_window(&mut engine);
    assert_eq!(
        engine.current_characteristics(allies[0]).unwrap().power,
        Some(3.into())
    );
}

fn pack_tactics_hand_choice_roundtrips_and_enters_without_an_attack_trigger() {
    use super::super::super::test_support::object_in;
    use crate::game::MagicOutcome;
    const DRAGON: &str = "00000000-0000-4000-8000-00000000fac8";
    const WALKER: &str = "00000000-0000-4000-8000-00000000fac9";
    let source = cards().replace("put a +1/+1 counter on this creature.",
        "you may put a Dragon creature card from your hand onto the battlefield tapped and attacking.");
    let dragon = serde_json::json!({"oracle_id":DRAGON,"name":"Generic Chosen Dragon", "layout":"normal", "type_line":"Creature — Dragon", "power":"4","toughness":"4", "oracle_text":"Whenever this creature attacks, it gets +2/+2 until end of turn."});
    let walker = serde_json::json!({"oracle_id":WALKER,"name":"Generic Chosen Defender", "layout":"normal", "type_line":"Planeswalker", "loyalty":"5", "oracle_text":"+1: You gain 1 life."});
    let source = format!("{source}\n{dragon}\n{walker}");
    let pack = crate::CardPack::from_json_lines(&source).unwrap();
    let cards = [
        (SUBJECT, PlayerId(1), ZoneKind::Battlefield),
        (BEARS, PlayerId(1), ZoneKind::Battlefield),
        (BEARS, PlayerId(1), ZoneKind::Battlefield),
        (DRAGON, PlayerId(1), ZoneKind::Hand),
        (WALKER, PlayerId(2), ZoneKind::Hand),
    ]
    .into_iter()
    .map(|(oracle, owner, zone)| crate::PuzzleCard {
        definition: pack.id_for_oracle(oracle).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    })
    .collect();
    let mut engine = MagicEngine::new_puzzle(
        MatchId(*b"pack-tactics-put"),
        [7; 32],
        pack,
        &crate::PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let walker = object_in(&engine, Some(PlayerId(2)), ZoneKind::Hand, WALKER);
    let host = object_in(&engine, None, ZoneKind::Battlefield, SUBJECT);
    let mut role = engine.state.objects().get(host).unwrap().role.clone();
    let ObjectRole::Permanent(permanent) = &mut role else {
        panic!("permanent");
    };
    permanent.base_controller = PlayerId(2);
    let request = crate::state::ZoneChangeRequest::move_to(
        walker,
        engine.state.active_game_id(),
        engine.location(ZoneKind::Battlefield, None),
        crate::state::RegionPlacement::Top,
        role,
    )
    .with_counters(std::collections::BTreeMap::from([(
        crate::state::LOYALTY_COUNTER,
        5.into(),
    )]));
    let batch = engine.zone_batch(&[request]).unwrap();
    let setup = crate::game::MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: vizier_core::ClientCommandId(900),
        actor: vizier_core::ActorId(1),
        player: PlayerId(1),
        base_revision: engine.state.revision,
        origin: crate::CommandOrigin::System,
    };
    let initialized = engine.commit(
        setup,
        crate::state::RulesSource::Rule(crate::state::RuleTag(998)),
        vec![crate::state::MagicEventKind::ZoneChanged(batch)],
    );
    assert!(matches!(initialized, MagicOutcome::Committed(_)));
    let mut driver = super::super::super::test_support::Driver::new();
    let allies = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .filter(|object| engine.controller(*object) == Some(PlayerId(1)))
        .collect::<Vec<_>>();
    let dragon = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, DRAGON);
    driver.enter_attack_declaration(&mut engine);
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::DeclareAttackers {
            attackers: allies[..3].to_vec(),
            defender: PlayerId(2),
            attacker_defenders: vec![],
            bands: vec![],
        },
    );
    let choice = loop {
        match driver.pass_holder(&mut engine) {
            MagicOutcome::SuspendedObjectChoice(choice) => break choice,
            MagicOutcome::Committed(_) => {}
            other => panic!("expected optional hand choice: {other:?}"),
        }
    };
    assert_eq!(choice.candidates, vec![dragon]);
    driver.next_command = engine.pending_command_id().unwrap().0;
    driver.checkpoint(&engine);
    let outcome = driver.submit(
        &mut engine,
        PlayerId(1),
        choice.choose(dragon).unwrap(),
        String::new(),
    );
    let MagicOutcome::Suspended(defenders) = outcome else {
        panic!("effect-created attacker must choose its defender: {outcome:?}");
    };
    assert_public_defender_choice(&engine);
    driver.checkpoint(&engine);
    let walker = object_in(&engine, None, ZoneKind::Battlefield, WALKER);
    let command = defenders
        .choose_single(crate::game::Target::Object(walker))
        .unwrap();
    driver.commit(&mut engine, PlayerId(1), command);
    let entered = object_in(&engine, None, ZoneKind::Battlefield, DRAGON);
    let combat = engine.active_flow().combat.as_ref().unwrap();
    assert!(
        combat
            .attackers
            .iter()
            .any(|attacker| attacker.attacker == entered
                && attacker.origin == crate::state::AttackOrigin::PutAttacking)
    );
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Stack, None))
            .is_empty()
    );
    assert_eq!(
        engine.current_characteristics(entered).unwrap().power,
        Some(4.into())
    );
    driver.checkpoint(&engine);
}

pub(in crate::game) fn assert_contract() {
    pack_tactics_counts_only_declared_creatures_and_keeps_the_historical_result();
    pack_tactics_hand_choice_roundtrips_and_enters_without_an_attack_trigger();
}

fn assert_public_defender_choice(engine: &MagicEngine) {
    use crate::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
    engine.validate_in_flight().expect("defender cursor");
    for viewer in [PlayerId(1), PlayerId(2)] {
        let cursor = ObservationCursor::new(
            StreamScope {
                session: engine.match_id().0,
                recipient: viewer,
                rules: engine.card_pack().ruleset().hash(),
                content: engine.card_pack().canonical_hash(),
                schema: CURSOR_SCHEMA,
            },
            Position {
                sequence: 0,
                digest: vizier_core::Hash256::ZERO,
            },
        )
        .unwrap();
        crate::fault_capture::arm();
        let view = engine
            .player_view(
                &mut crate::ViewerProjection::for_player_view(viewer, 7),
                cursor,
                |player, kind| {
                    Some(crate::SemanticLocation {
                        region: crate::SemanticRegionHandle(
                            u64::from(player.0) * 10 + kind as u64 + 1,
                        ),
                        container: None,
                    })
                },
            )
            .unwrap_or_else(|error| {
                panic!(
                    "defender choice for {viewer:?}: {error:?}; {:?}",
                    crate::fault_capture::notes()
                )
            });
        crate::fault_capture::disarm();
        assert_eq!(
            view.recipient().graph().stack[0].references.ordered.len(),
            1
        );
    }
}
