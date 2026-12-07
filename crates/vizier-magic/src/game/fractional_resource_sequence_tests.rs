use super::*;
use vizier_core::{ActorId, CheckedI64, ClientCommandId, MatchId};

use crate::state::{
    DamageState, MagicEventKind, PermanentState, RegionPlacement, RuleTag, RulesSource,
    ZoneChangeContext, ZoneChangeRequest, propose_zone_changes,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const CARDS: &str = concat!(
    r#"{"oracle_id":"539d7c1a-b5e9-4204-9109-ddb2e8dec168","name":"Pox","layout":"normal","mana_cost":"{0}","type_line":"Sorcery","oracle_text":"Each player loses a third of their life, then discards a third of the cards in their hand, then sacrifices a third of the creatures they control of their choice, then sacrifices a third of the lands they control of their choice. Round up each time."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000911","name":"Pox Test Creature","layout":"normal","mana_cost":"{0}","type_line":"Creature","oracle_text":"","power":"1","toughness":"1"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000912","name":"Pox Test Land","layout":"normal","mana_cost":"","type_line":"Basic Land — Forest","oracle_text":"({T}: Add {G}.)","keywords":[],"produced_mana":["G"]}"#,
);

fn meta(engine: &MagicEngine, player: PlayerId, command: u64) -> MagicCommandMeta {
    MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(command),
        actor: ActorId(100 + u64::from(player.0)),
        player,
        base_revision: engine.state.revision,
        origin: crate::CommandOrigin::Player,
    }
}

fn put_permanents_in_play(engine: &mut MagicEngine, definitions: &[vizier_core::ObjectId]) {
    let battlefield = engine.location(crate::state::ZoneKind::Battlefield, None);
    let timestamp = engine.state.next_timestamp;
    let game = engine.state.root_game;
    let mut requests = Vec::new();
    for &object in definitions {
        let player = engine.owner(object).expect("Pox fixture owner");
        requests.push(ZoneChangeRequest::move_to(
            object,
            game,
            battlefield,
            RegionPlacement::Top,
            ObjectRole::Permanent(PermanentState {
                base_controller: player,
                controlled_since: timestamp,
                tapped: false,
                tap_state_epoch: timestamp,
                phased_out: false,
                damage: DamageState {
                    marked: CheckedI64::ZERO,
                    deathtouch_sources: Vec::new(),
                    last_marked_at: None,
                },
                battlefield_timestamp: timestamp,
                last_declared_attacker_turn: None,
            }),
        ));
    }
    let batch = propose_zone_changes(
        &engine.state,
        &ZoneChangeContext {
            catalog: engine.pack.catalog(),
            characteristic_rules: &engine.characteristic_rules,
        },
        &requests,
    )
    .expect("Pox battlefield setup");
    let outcome = engine.commit(
        MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(0),
            actor: ActorId(1),
            player: A,
            base_revision: engine.state.revision,
            origin: crate::CommandOrigin::System,
        },
        RulesSource::Rule(RuleTag(998)),
        vec![MagicEventKind::ZoneChanged(batch)],
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    engine.batches.clear();
    engine.idempotency.clear();
    engine.initial_state = crate::game::share_state(engine.state.clone());
}

#[test]
fn pox_resolves_life_then_hand_creature_and_land_choices_in_order() {
    let pack = crate::CardPack::from_json_lines(CARDS).expect("Pox pack");
    let pox = pack.id_for_name("Pox").expect("Pox");
    let creature = pack.id_for_name("Pox Test Creature").expect("creature");
    let land = pack.id_for_name("Pox Test Land").expect("land");
    let deck_a = vec![
        creature, land, creature, land, creature, creature, creature, pox,
    ];
    let deck_b = vec![
        creature, land, creature, land, creature, creature, creature, creature,
    ];
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"pox-seq-test-001"),
        [20; 32],
        pack,
        [(A, deck_a), (B, deck_b)],
        8,
    )
    .expect("engine");

    let mut permanents = Vec::new();
    for player in [A, B] {
        let hand = engine.objects_in(engine.location(crate::state::ZoneKind::Hand, Some(player)));
        for definition in [creature, land] {
            permanents.extend(
                hand.iter()
                    .copied()
                    .filter(|object| engine.card_definition(*object) == Some(definition))
                    .take(2),
            );
        }
    }
    assert_eq!(permanents.len(), 8);
    put_permanents_in_play(&mut engine, &permanents);
    let spell = engine
        .objects_in(engine.location(crate::state::ZoneKind::Hand, Some(A)))
        .iter()
        .copied()
        .find(|object| engine.card_definition(*object) == Some(pox))
        .expect("Pox in hand");

    assert!(matches!(
        engine.submit(
            meta(&engine, A, 1),
            MagicCommand::CastSpell { object: spell }
        ),
        MagicOutcome::Committed(_)
    ));
    assert!(matches!(
        engine.submit(meta(&engine, A, 2), MagicCommand::PassPriority),
        MagicOutcome::Committed(_)
    ));
    // Each player finishes one step before the next step starts: both hands,
    // then both creature sets, then both land sets.
    let mut outcome = engine.submit(meta(&engine, B, 3), MagicCommand::PassPriority);
    assert_eq!(engine.player(A).expect("A").life.get(), 13);
    assert_eq!(engine.player(B).expect("B").life.get(), 13);
    let mut kinds = Vec::new();
    for (index, expected_player) in [A, B, A, B, A, B].into_iter().enumerate() {
        let MagicOutcome::SuspendedObjectGroup(decision) = outcome else {
            panic!("Pox choice: {outcome:?}");
        };
        assert_eq!(decision.player, expected_player);
        assert_eq!(decision.minimum, decision.maximum);
        kinds.push(decision.kind);
        let selected = decision.candidates[..decision.minimum as usize].to_vec();
        let answer = decision.choose(selected).expect("Pox choice");
        let pending_command = engine.pending_command_id().expect("pending command").0;
        let answer_meta = meta(&engine, expected_player, pending_command);
        let before = engine.state.canonical_hash();
        let mut wrong_decision = answer.clone();
        if let MagicCommand::ChooseObjectGroup { decision_id, .. } = &mut wrong_decision {
            *decision_id = vizier_core::DecisionId(u64::MAX);
        }
        assert!(matches!(
            engine.submit(answer_meta, wrong_decision),
            MagicOutcome::Rejected(_)
        ));
        assert_eq!(engine.state.canonical_hash(), before);
        outcome = engine.submit(answer_meta, answer.clone());
        if index == 1 {
            for player in [A, B] {
                assert_eq!(
                    engine
                        .objects_in(engine.location(crate::state::ZoneKind::Hand, Some(player)))
                        .len(),
                    2
                );
            }
        }
        if index == 3 {
            assert_eq!(
                engine
                    .objects_in(engine.location(crate::state::ZoneKind::Battlefield, None))
                    .len(),
                6
            );
        }
        let after = engine.state.canonical_hash();
        assert_eq!(engine.submit(answer_meta, answer), outcome);
        assert_eq!(engine.state.canonical_hash(), after);
    }
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert_eq!(
        kinds,
        [
            ObjectGroupChoiceKind::CleanupDiscard,
            ObjectGroupChoiceKind::CleanupDiscard,
            ObjectGroupChoiceKind::SacrificePermanents,
            ObjectGroupChoiceKind::SacrificePermanents,
            ObjectGroupChoiceKind::SacrificePermanents,
            ObjectGroupChoiceKind::SacrificePermanents,
        ]
    );
    // Twenty life rounds up to a seven-point loss.
    assert_eq!(engine.player(A).expect("A").life.get(), 13);
    assert_eq!(engine.player(B).expect("B").life.get(), 13);
    assert_eq!(
        engine
            .objects_in(engine.location(crate::state::ZoneKind::Battlefield, None))
            .len(),
        4,
    );
    assert_eq!(
        engine
            .objects_in(engine.location(crate::state::ZoneKind::Graveyard, Some(A)))
            .len(),
        4
    );
    assert_eq!(
        engine
            .objects_in(engine.location(crate::state::ZoneKind::Graveyard, Some(B)))
            .len(),
        4
    );
    assert!(engine.stack_objects().is_empty());
    assert!(engine.in_flight.is_none());
    let simultaneous_steps = engine
        .batches()
        .iter()
        .flat_map(|batch| &batch.events)
        .filter(|event| {
            matches!(&event.kind, MagicEventKind::ZoneChanged(batch) if batch.transitions.len() > 1)
        })
        .count();
    assert_eq!(simultaneous_steps, 3);
}
