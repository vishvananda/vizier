use std::collections::BTreeSet;

use super::*;
use vizier_core::{ActorId, CheckedI64, ClientCommandId, MatchId};

use crate::state::{
    DamageState, MagicEventKind, PermanentState, PlayerTopology, RegionPlacement, RuleTag,
    RulesSource, SeatId, TopologyDescriptor, ZoneChangeContext, ZoneChangeRequest,
    propose_zone_changes,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const C: PlayerId = PlayerId(3);
const CARDS: &str = concat!(
    r#"{"oracle_id":"9798d307-a44a-4f44-94c7-03e499b94962","name":"Sibilant Spirit","layout":"normal","mana_cost":"{0}","type_line":"Creature — Spirit","oracle_text":"Flying\nWhenever this creature attacks, defending player may draw a card.","keywords":["Flying"],"power":"5","toughness":"6"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000921","name":"Combat Partition Filler","layout":"normal","mana_cost":"{0}","type_line":"Creature","oracle_text":"","power":"1","toughness":"1"}"#,
);

pub(in crate::game) fn attack_trigger_captures_the_declared_defender_in_multiplayer() {
    let pack = crate::CardPack::from_json_lines(CARDS).expect("Sibilant Spirit pack");
    let spirit_definition = pack.id_for_name("Sibilant Spirit").expect("spirit");
    let filler = pack.id_for_name("Combat Partition Filler").expect("filler");
    let topology = TopologyDescriptor {
        players: [A, B, C]
            .into_iter()
            .enumerate()
            .map(|(seat, player)| PlayerTopology {
                seat: SeatId(u32::try_from(seat).expect("seat")),
                player,
                starting_life: CheckedI64::new(20),
            })
            .collect(),
        teams: Vec::new(),
        active_player: A,
        enabled_shared_zones: BTreeSet::from([
            ZoneKind::Battlefield,
            ZoneKind::Exile,
            ZoneKind::Command,
        ]),
    };
    let mut engine = MagicEngine::new_with_topology(
        MatchId(*b"spirit-3p-test!!"),
        [29; 32],
        pack,
        &topology,
        vec![
            (A, vec![spirit_definition]),
            (B, vec![filler]),
            (C, vec![filler]),
        ],
        1,
    )
    .expect("three-player engine");
    let hand = engine.location(ZoneKind::Hand, Some(A));
    let spirit = engine.objects_in(hand)[0];
    let battlefield = engine.location(ZoneKind::Battlefield, None);
    let timestamp = engine.state.next_timestamp;
    let request = ZoneChangeRequest::move_to(
        spirit,
        engine.state.root_game,
        battlefield,
        RegionPlacement::Top,
        ObjectRole::Permanent(PermanentState {
            base_controller: A,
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
    );
    let batch = propose_zone_changes(
        &engine.state,
        &ZoneChangeContext {
            catalog: engine.pack.catalog(),
            characteristic_rules: &engine.characteristic_rules,
        },
        &[request],
    )
    .expect("battlefield setup");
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
    let spirit = engine.objects_in(battlefield)[0];

    let observed =
        observe_attackers(&engine, &[spirit], C, engine.state.next_event).expect("attack triggers");
    assert_eq!(observed.len(), 1);
    assert_eq!(observed[0].captured, [TypedValue::Player(C)]);
}
