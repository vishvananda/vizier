//! A live rule asks its predicate of one permanent at the time of each rules
//! question, so it binds permanents that enter after the effect began (rule
//! 611.2c) and keeps nothing for each of them.
use vizier_content_magic::{StaticOperation, decode_static_operation};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};
use vizier_rules::{LiveRule, ProhibitedAct};

use super::{binds, effect};
use crate::CardPack;
use crate::game::evaluator::{ProgramCapture, ProgramCaptureValue};
use crate::game::{CommandOrigin, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{
    DamageState, MagicEventKind, ObjectReference, ObjectRole, PermanentState, RegionPlacement,
    RuleTag, RulesSource, TargetRef, ZoneChangeRequest, ZoneKind,
};

const CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000006401","name":"Generic Attack Caller","layout":"normal","mana_cost":"{1}{R}","type_line":"Creature — Goblin","power":"2","toughness":"1","oracle_text":"{T}: Each creature attacks this turn if able.","keywords":[]}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000006402","name":"Generic Walker","layout":"normal","mana_cost":"{0}","type_line":"Creature","power":"1","toughness":"1","oracle_text":"","keywords":[]}"#,
);

fn commit(engine: &mut MagicEngine, command: u64, events: Vec<MagicEventKind>) {
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(command),
        actor: ActorId(1),
        player: PlayerId(1),
        base_revision: engine.state.revision,
        origin: CommandOrigin::System,
    };
    let outcome = engine.commit(meta, RulesSource::Rule(RuleTag(998)), events);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

#[test]
fn a_thousand_permanents_that_enter_later_are_bound() {
    let pack = CardPack::from_json_lines(CARDS).unwrap();
    let caller = pack.id_for_name("Generic Attack Caller").unwrap();
    let walker = pack.id_for_name("Generic Walker").unwrap();
    let mut engine = MagicEngine::new_configured(
        MatchId([66; 16]),
        [66; 32],
        pack,
        [
            (PlayerId(1), [vec![caller], vec![walker; 1_000]].concat()),
            (PlayerId(2), vec![walker]),
        ],
        0,
        20,
    )
    .unwrap();
    let (program, tags) = engine
        .pack
        .catalog()
        .abilities
        .iter()
        .flat_map(|ability| &ability.programs.continuous)
        .find_map(|program| {
            match decode_static_operation(engine.pack.catalog().program(*program)?) {
                Ok(StaticOperation::RuleMatching {
                    value_captures,
                    act: ProhibitedAct::Live(LiveRule::AttacksIfAble, _),
                    ..
                }) => Some((*program, value_captures)),
                _ => None,
            }
        })
        .unwrap();
    let cards = engine
        .objects_in(engine.location(ZoneKind::Library, Some(PlayerId(1))))
        .to_vec();
    assert_eq!(cards.len(), 1_001);
    let captures = [ProgramCapture {
        tag: tags[0],
        value: ProgramCaptureValue::Target(TargetRef::Player(PlayerId(1))),
    }];
    let id = engine.state.effects().next_ids(1).unwrap()[0];
    let created = effect(
        engine.rules_query(),
        id,
        &ObjectReference::Live(cards[0]),
        PlayerId(1),
        program,
        (&tags, &captures),
    )
    .unwrap();
    commit(&mut engine, 1, vec![created]);

    let timestamp = engine.state.next_timestamp;
    let battlefield = engine.location(ZoneKind::Battlefield, None);
    let requests = cards
        .iter()
        .map(|object| {
            ZoneChangeRequest::move_to(
                *object,
                engine.state.active_game_id(),
                battlefield,
                RegionPlacement::Top,
                ObjectRole::Permanent(PermanentState {
                    base_controller: PlayerId(1),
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
                }),
            )
        })
        .collect::<Vec<_>>();
    let batch = engine.zone_batch(&requests).unwrap();
    commit(&mut engine, 2, vec![MagicEventKind::ZoneChanged(batch)]);

    let permanents = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .to_vec();
    assert_eq!(permanents.len(), 1_001);
    for object in permanents {
        assert!(binds(&engine, object, LiveRule::AttacksIfAble));
        assert!(!binds(&engine, object, LiveRule::CantAttack));
    }
}
