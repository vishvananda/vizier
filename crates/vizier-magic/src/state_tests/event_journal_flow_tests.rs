use super::{life_event, state_with_damage_sources};
use crate::state::{
    CombatId, CombatStage, CombatState, Duration, EventApplyError, EventTransaction, FlowStatus,
    KnowledgeGrantId, KnowledgeMask, MagicEventKind, MagicState, ObjectKnowledgeGrant,
    ObjectReference, PendingTrigger, PendingTriggerOrigin, PriorityState, RuleTag, RulesSource,
    StepKind, TriggerPlacement, TurnIdRef,
};
use std::collections::BTreeSet;
use vizier_core::PlayerId;

fn changes(state: &MagicState) -> Vec<MagicEventKind> {
    let address = state.active_flow_address();
    let game = address.game;
    let flow = address.flow;
    let current = state.active_instance().flows.get(flow).unwrap();
    let source = state.active_objects().next().unwrap().0;
    let mut turn = current.turn.clone();
    turn.step = Some(StepKind::Draw);
    turn.step_ordinal += 1;
    vec![
        MagicEventKind::PriorityChanged {
            game,
            flow,
            before: current.priority.clone(),
            after: PriorityState::TriggerPlacement {
                holder: PlayerId(2),
            },
        },
        MagicEventKind::TurnChanged {
            game,
            flow,
            before: current.turn.clone(),
            after: turn,
        },
        MagicEventKind::CombatChanged {
            game,
            flow,
            before: current.combat.clone(),
            after: Some(vizier_core::Shared::new(CombatState {
                id: CombatId(1),
                phase_owner: PlayerId(1),
                attacking_players: vec![PlayerId(1)],
                defending_players: vec![PlayerId(2)],
                declared_defenders: std::collections::BTreeSet::new(),
                player_attacks: BTreeSet::new(),
                had_attackers: false,
                stage: CombatStage::Beginning,
                attackers: Vec::new(),
                blockers: Vec::new(),
                damage_step: None,
            })),
        },
        MagicEventKind::StackResolvingChanged {
            game,
            flow,
            before: None,
            after: Some(source),
            observed_start: None,
            observed_draw_floor: None,
            illegal_slots: Vec::new(),
        },
        MagicEventKind::FlowStatusChanged {
            game,
            flow,
            before: current.status.clone(),
            after: FlowStatus::Complete {
                event: state.next_event,
            },
        },
        MagicEventKind::PendingTriggersChanged {
            game,
            flow,
            before: current.pending_triggers.clone(),
            after: [PendingTrigger {
                origin: PendingTriggerOrigin::Card {
                    ability: vizier_content_magic::AbilityDefId::from_index(0),
                    program: vizier_content_magic::ProgramId::from_index(0),
                    source: ObjectReference::Live(source),
                },
                id: state.next_trigger,
                placement: TriggerPlacement::Ready,
                controller: PlayerId(1),
                caused_by: state.next_event,
                captured: Vec::new(),
            }]
            .into(),
        },
    ]
}

#[test]
fn failed_flow_prefixes_restore_fields_knowledge_and_trigger_cursor() {
    let (mut initial, sources) = state_with_damage_sources();
    let address = initial.active_flow_address();
    let grant = ObjectKnowledgeGrant {
        id: KnowledgeGrantId(991),
        game: address.game,
        object: sources[0],
        facts: KnowledgeMask::ALL,
        source: RulesSource::Rule(RuleTag(1)),
        created_at: initial.next_timestamp,
        duration: Duration::ForecastReveal {
            source: ObjectReference::Live(sources[0]),
            scope: TurnIdRef {
                game: address.game,
                flow: address.flow,
                turn: initial
                    .active_instance()
                    .flows
                    .get(address.flow)
                    .unwrap()
                    .turn
                    .turn,
            },
        },
    };
    initial
        .instances
        .get_mut(address.game)
        .unwrap()
        .knowledge
        .viewers
        .get_mut(&PlayerId(2))
        .unwrap()
        .object_grants
        .push(grant);
    let mutations = changes(&initial);
    for production in [false, true] {
        for count in 1..=mutations.len() {
            let mut state = initial.clone();
            {
                let mut transaction = if production {
                    EventTransaction::new_production(&mut state, 32)
                } else {
                    EventTransaction::new(&mut state, 32)
                };
                // Exercise reducer write sets before a later event aborts.
                // The partial flow is never committed as a settled game.
                for kind in &mutations[..count] {
                    let mut event = life_event(transaction.state(), 20, 20);
                    event.kind = kind.clone();
                    transaction.stage(&event).unwrap();
                }
                assert_ne!(transaction.state(), &initial);
                if count >= 2 {
                    assert!(
                        transaction.state().active_instance().knowledge.viewers[&PlayerId(2)]
                            .object_grants
                            .is_empty(),
                        "turn replacement expires Forecast knowledge"
                    );
                }
                if count == mutations.len() {
                    assert_eq!(
                        transaction.state().next_trigger.0,
                        initial.next_trigger.0 + 1
                    );
                }
                let invalid = life_event(transaction.state(), 99, 20);
                assert_eq!(
                    transaction.stage(&invalid),
                    Err(EventApplyError::Precondition)
                );
            }
            assert_eq!(state, initial, "production={production}, prefix={count}");
            assert_eq!(state.canonical_hash(), initial.canonical_hash());
        }
    }
}
