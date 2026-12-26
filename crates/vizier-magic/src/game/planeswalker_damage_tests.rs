use super::*;
use crate::game::test_support::{engine_with_card_source_and_opening, move_to_zone, object_in};
use crate::state::{
    DamageEvent, DamageRecipient, DamageSourceAssignment, DamageState, GameInt, MagicEventKind,
    ObjectReference, ObjectRole, PermanentState, RuleTag, RulesSource, Timestamp, ZoneKind,
};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};

const WALKER: &str = "00000000-0000-4000-8000-000000009981";
const SOURCE: &str = "00000000-0000-4000-8000-000000009982";
const SOURCES: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000009981","name":"Generic Planeswalker","layout":"normal","mana_cost":"{0}","type_line":"Planeswalker","loyalty":"5","oracle_text":"{0}: You gain 1 life."}
{"oracle_id":"00000000-0000-4000-8000-000000009982","name":"Generic Damage Source","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"{0}: You gain 1 life."}"#;

pub(super) fn planeswalker_damage_reduces_persistent_loyalty_and_zero_loyalty_moves_it_to_graveyard()
 {
    let match_id = MatchId(*b"walker-damage!!!");
    let mut engine = engine_with_card_source_and_opening(
        match_id,
        SOURCES,
        &[WALKER, SOURCE],
        &[WALKER, SOURCE],
        2,
    );
    let walker_card = object_in(&engine, Some(PlayerId(2)), ZoneKind::Hand, WALKER);
    let source_card = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, SOURCE);
    let request = super::zone_move::plan_with_tapped(
        engine.rules_query(),
        &crate::state::TargetRef::Object(walker_card),
        engine.location(ZoneKind::Battlefield, None),
        PlayerId(2),
        false,
    )
    .expect("planeswalker entry plan")
    .expect("planeswalker entry request");
    let batch = engine
        .zone_batch(&[request])
        .expect("planeswalker entry batch");
    commit_event(
        &mut engine,
        1_001,
        RulesSource::Rule(RuleTag(91_001)),
        MagicEventKind::ZoneChanged(batch),
    );
    let walker = object_in(&engine, None, ZoneKind::Battlefield, WALKER);
    let timestamp = engine.state.next_timestamp;
    move_to_zone(
        &mut engine,
        source_card,
        ZoneKind::Battlefield,
        None,
        permanent(PlayerId(1), timestamp),
        1_002,
    );
    let source = object_in(&engine, None, ZoneKind::Battlefield, SOURCE);

    assert_eq!(loyalty(&engine, walker), Some(5_i64.into()));
    deal_damage(&mut engine, 1_003, source, walker, 3);
    assert_eq!(loyalty(&engine, walker), Some(2_i64.into()));

    let ObjectRole::Permanent(permanent) = &engine.state.objects().get(walker).unwrap().role else {
        panic!("planeswalker permanent");
    };
    let before = permanent.damage.clone();
    commit_event(
        &mut engine,
        1_004,
        RulesSource::Rule(RuleTag(91_004)),
        MagicEventKind::DamageChanged {
            object: walker,
            before,
            after: DamageState {
                marked: 0_i64.into(),
                deathtouch_sources: Vec::new(),
                last_marked_at: None,
            },
        },
    );
    assert_eq!(loyalty(&engine, walker), Some(2_i64.into()));

    deal_damage(&mut engine, 1_005, source, walker, 2);
    assert!(engine.state.objects().get(walker).is_none());
    object_in(&engine, Some(PlayerId(2)), ZoneKind::Graveyard, WALKER);
}

fn loyalty(engine: &MagicEngine, object: vizier_core::ObjectId) -> Option<GameInt> {
    engine
        .state
        .objects()
        .get(object)
        .and_then(|state| state.counters.get(&crate::state::LOYALTY_COUNTER).copied())
}

fn permanent(controller: PlayerId, timestamp: Timestamp) -> ObjectRole {
    ObjectRole::Permanent(PermanentState {
        base_controller: controller,
        controlled_since: timestamp,
        tapped: false,
        tap_state_epoch: timestamp,
        phased_out: false,
        damage: DamageState {
            marked: 0_i64.into(),
            deathtouch_sources: Vec::new(),
            last_marked_at: None,
        },
        battlefield_timestamp: timestamp,
        last_declared_attacker_turn: None,
    })
}

fn deal_damage(
    engine: &mut MagicEngine,
    command: u64,
    source: vizier_core::ObjectId,
    target: vizier_core::ObjectId,
    amount: i64,
) {
    let reference = ObjectReference::Live(source);
    commit_event(
        engine,
        command,
        RulesSource::Object(reference.clone()),
        MagicEventKind::DamageDealt(DamageEvent {
            results: Vec::new(),
            assignments: vec![DamageSourceAssignment {
                source: reference,
                combat: false,
                deathtouch: false,
                infect: None,
                recipients: vec![DamageRecipient::Object {
                    object: target,
                    amount: amount.into(),
                }],
                exceptions: crate::state::DamageExceptions::default(),
            }],
            prevention: Vec::new(),
        }),
    );
}

fn commit_event(
    engine: &mut MagicEngine,
    command: u64,
    source: RulesSource,
    event: MagicEventKind,
) {
    let outcome = engine.commit(
        MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(command),
            actor: ActorId(1),
            player: PlayerId(1),
            base_revision: engine.state.revision,
            origin: CommandOrigin::System,
        },
        source,
        vec![event],
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}
