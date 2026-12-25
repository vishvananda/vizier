use vizier_core::{MatchId, PlayerId};
use vizier_rules::DurationEvent;

use crate::game::query_environment::RulesEnvironment;
use crate::game::test_support::object_in;
use crate::state::{
    AffectedSetPolicy, CauseRef, CharacteristicEffectOperation, ContinuousEffect, ContinuousLayer,
    Duration, EffectId, EffectKind, EffectKindId, EffectState, EventTransaction, LayerPart,
    MagicEventKind, ObjectReference, ObjectRole, PowerToughnessLayer, RegionPlacement, RulesSource,
    TurnIdRef, TypedValue, ZoneChangeRequest, ZoneKind,
};
use crate::{CardPack, MagicEngine, PuzzleCard, PuzzleSetup};

const PLANE: &str = "00000000-0000-4000-8000-00000000d0c1";
const BEAR: &str = "00000000-0000-4000-8000-00000000d0c2";
const OPERATION: EffectKindId = EffectKindId(60_733);

fn puzzle() -> MagicEngine {
    let cards = concat!(
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000d0c1","name":"Generic Plane","layout":"planar","type_line":"Plane — Dominaria","oracle_text":"All creatures have vigilance."}"#,
        "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000d0c2","name":"Generic Bear","layout":"normal","mana_cost":"{0}","type_line":"Creature — Bear","power":"2","toughness":"2","oracle_text":""}"#,
    );
    let pack = CardPack::from_json_lines(cards).unwrap();
    let cards = [(PLANE, ZoneKind::Hand), (BEAR, ZoneKind::Battlefield)]
        .into_iter()
        .map(|(oracle, zone)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner: PlayerId(1),
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let mut engine = MagicEngine::new_puzzle(
        MatchId([74; 16]),
        [74; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    std::sync::Arc::make_mut(&mut engine.characteristic_rules)
        .register_effect_operation(
            OPERATION,
            CharacteristicEffectOperation::AddPowerToughness {
                target_capture: 0,
                power_capture: 1,
                toughness_capture: 2,
            },
        )
        .unwrap();
    engine
}

/// One pump of the bear that waits for `event`.
fn waiting_effect(engine: &mut MagicEngine, event: DurationEvent) -> EffectId {
    let bear = object_in(engine, None, ZoneKind::Battlefield, BEAR);
    let timestamp = engine.state.next_timestamp;
    let id = engine.state.effects().next_ids(1).unwrap()[0];
    let effect = EffectState {
        id,
        game: engine.state.active_game_id(),
        flow: None,
        source: RulesSource::Rule(crate::game::state_based::STATE_BASED_RULE),
        controller: Some(PlayerId(1)),
        created_at: timestamp,
        duration: Duration::UntilOccurrence {
            scope: TurnIdRef {
                game: engine.state.active_game_id(),
                flow: engine.active_flow_id(),
                turn: engine.active_flow().turn.turn,
            },
            event,
        },
        program: vizier_content_magic::ProgramId::from_index(0),
        kind: EffectKind::Continuous(ContinuousEffect {
            affected: AffectedSetPolicy::Locked(vec![ObjectReference::Live(bear)]),
            duration_conditions: Vec::new(),
            parts: vec![LayerPart {
                layer: ContinuousLayer::PowerToughness(PowerToughnessLayer::Modify),
                operation: OPERATION,
                capture_range: 0..3,
                timestamp,
                depends_on: Vec::new(),
                reads: Vec::new(),
                writes: Vec::new(),
            }],
        }),
        captured: vec![
            TypedValue::Object(ObjectReference::Live(bear)),
            TypedValue::Integer(1_i64.into()),
            TypedValue::Integer(1_i64.into()),
        ],
    };
    let mut setup = EventTransaction::new_production(&mut engine.state, 32);
    let event = crate::game::command::boundary_event(
        setup.state(),
        RulesSource::Rule(crate::game::state_based::STATE_BASED_RULE),
        CauseRef::Rule(crate::game::state_based::STATE_BASED_RULE),
        None,
        MagicEventKind::EffectCreated(Box::new(effect)),
    );
    setup.stage(&event).unwrap();
    setup.commit().unwrap();
    id
}

/// The removals for the move of one card of player 1.
fn ended_by(engine: &MagicEngine, oracle: &str, from: ZoneKind, to: ZoneKind) -> Vec<EffectId> {
    let owner = (from == ZoneKind::Hand).then_some(PlayerId(1));
    let card = object_in(engine, owner, from, oracle);
    let batch = engine
        .zone_batch(&[ZoneChangeRequest::move_to(
            card,
            engine.state.root_game,
            engine.location(to, (to == ZoneKind::Graveyard).then_some(PlayerId(1))),
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )])
        .unwrap();
    let queries = RulesEnvironment::new(&engine.pack, &engine.characteristic_rules, None);
    super::after_event(&engine.state, queries, &MagicEventKind::ZoneChanged(batch))
        .unwrap()
        .into_iter()
        .map(|removal| match removal {
            MagicEventKind::EffectRemoved { effect, .. } => effect,
            other => panic!("only removals: {other:?}"),
        })
        .collect()
}

#[test]
fn a_planeswalk_ends_only_the_effects_that_wait_for_one() {
    let mut engine = puzzle();
    let planeswalk = waiting_effect(&mut engine, DurationEvent::Planeswalk);
    waiting_effect(&mut engine, DurationEvent::CreatureSpellCast);
    // A plane that turns face up is a planeswalk (rule 701.31b).
    assert_eq!(
        ended_by(&engine, PLANE, ZoneKind::Hand, ZoneKind::Command),
        vec![planeswalk]
    );
    // Another move is neither a planeswalk nor a cast.
    assert_eq!(
        ended_by(&engine, BEAR, ZoneKind::Battlefield, ZoneKind::Graveyard),
        Vec::new()
    );
}
