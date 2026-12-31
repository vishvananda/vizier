use super::scalars::{action, answer};
use super::*;
use crate::game::semantic_setup::SemanticSetup;
use crate::state::{CastMethod, DamageState, PermanentState, SpellState, TargetRef, VariableId};
use crate::{
    SemanticCostSource, SemanticDecisionKind, SemanticObjectReference, SemanticReferenceTarget,
    SemanticTargetGroup, SimulationActionKind, SimulationTarget,
};

fn setup(tapped: bool, churn: bool) -> SemanticSetup {
    let pack = CardPack::from_json_lines(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/analysis/generic-decisions.jsonl"
    )))
    .unwrap();
    let mountain = pack
        .id_for_oracle("a3fb7228-e76b-4e96-a40e-20b5fed75685")
        .unwrap();
    let fireball = pack
        .id_for_oracle("aa7714b0-2bfb-458a-8ebf-37ec2c53383e")
        .unwrap();
    let engine = MagicEngine::new(
        MatchId([91; 16]),
        [91; 32],
        pack,
        [
            (PlayerId(1), vec![mountain, mountain, mountain, fireball]),
            (PlayerId(2), vec![mountain; 4]),
        ],
    )
    .unwrap();
    let mut setup = SemanticSetup::new(engine).unwrap();
    if churn {
        let engine = setup.engine();
        let location = engine.location(ZoneKind::Library, Some(PlayerId(2)));
        let batch = engine
            .zone_batch(&[ZoneChangeRequest::move_to(
                engine.objects_in(location)[0],
                engine.state.active_game_id(),
                location,
                RegionPlacement::Bottom,
                ObjectRole::ZoneCard,
            )])
            .unwrap();
        setup
            .stage(vec![MagicEventKind::ZoneChanged(batch)])
            .unwrap();
    }
    let engine = setup.engine();
    let library = engine.location(ZoneKind::Library, Some(PlayerId(1)));
    let requests = engine
        .objects_in(library)
        .iter()
        .map(|object| {
            let (zone, owner, role) = if engine.card_definition(*object) == Some(mountain) {
                (
                    ZoneKind::Battlefield,
                    None,
                    ObjectRole::Permanent(PermanentState {
                        base_controller: PlayerId(1),
                        controlled_since: engine.active_flow().turn.started_at,
                        tapped,
                        // Preexisting public timestamps must be identical in hidden-churn twins.
                        tap_state_epoch: engine.active_flow().turn.started_at,
                        phased_out: false,
                        damage: DamageState {
                            marked: 0.into(),
                            deathtouch_sources: vec![],
                            last_marked_at: None,
                        },
                        battlefield_timestamp: engine.active_flow().turn.started_at,
                        last_declared_attacker_turn: None,
                    }),
                )
            } else {
                (ZoneKind::Hand, Some(PlayerId(1)), ObjectRole::ZoneCard)
            };
            ZoneChangeRequest::move_to(
                *object,
                engine.state.active_game_id(),
                engine.location(zone, owner),
                RegionPlacement::Top,
                role,
            )
        })
        .collect::<Vec<_>>();
    let batch = engine.zone_batch(&requests).unwrap();
    setup
        .stage(vec![MagicEventKind::ZoneChanged(batch)])
        .unwrap();
    setup
}

fn paid(churn: bool) -> SemanticPosition {
    let position =
        HypotheticalPosition::new(setup(false, churn).finish().unwrap(), 91, BTreeMap::new())
            .into_semantic_position()
            .unwrap();
    let spell = hand(position.context(PlayerId(1)).unwrap())[0];
    let position = action(&position, SimulationActionKind::Cast(spell));
    let position = answer(
        &position,
        SemanticDecisionKind::Variables(vec![(VariableId(0), 2.into())]),
    );
    let group_id = position
        .observe(PlayerId(1))
        .unwrap()
        .decision
        .as_ref()
        .unwrap()
        .groups[0]
        .id;
    let mut position = answer(
        &position,
        SemanticDecisionKind::Targets(vec![SemanticTargetGroup {
            group_id,
            targets: vec![SimulationTarget::Player(PlayerId(2))],
            divisions: vec![],
        }]),
    );
    for _ in 0..8 {
        if position.observe(PlayerId(1)).unwrap().payment.is_none() {
            return position;
        }
        position = super::pay_whole(&position);
    }
    panic!("payment did not complete")
}

fn reconstruct(position: &SemanticPosition) -> SemanticPosition {
    let graph = position.references(PlayerId(1)).unwrap();
    assert!(graph.snapshots.is_empty());
    // Manual source previews share the final payment transaction's event anchor.
    assert_eq!(graph.event_order.len(), 1);
    let paid = &graph.stack[0]
        .references
        .paid_cost
        .as_ref()
        .unwrap()
        .payment;
    assert_eq!(paid.payments.len(), 3);
    assert_eq!(
        paid.payments
            .iter()
            .map(|entry| entry.amount.get())
            .sum::<i64>(),
        3
    );
    let mut setup = setup(true, true);
    // This fixture binds the public battlefield order into a fresh allocation.
    // It is a cost-component roundtrip, not a general root importer.
    let original = position.context(PlayerId(1)).unwrap();
    let fresh = setup
        .engine()
        .objects_in(setup.engine().location(ZoneKind::Battlefield, None));
    let bindings = original
        .view
        .battlefield
        .iter()
        .zip(fresh)
        .map(|(card, object)| (original.handle(card.handle).unwrap(), *object))
        .collect::<BTreeMap<_, _>>();
    let mut events = BTreeMap::new();
    for event in &graph.event_order {
        let engine = setup.engine();
        events.insert(*event, engine.state.next_event);
        // Allocate independent event anchors through the real reducer. The
        // same-priority initialization event spends or refunds no mana.
        let priority = engine.active_flow().priority.clone();
        setup
            .stage(vec![MagicEventKind::PriorityChanged {
                game: engine.state.active_game_id(),
                flow: engine.active_flow_id(),
                before: priority.clone(),
                after: priority,
            }])
            .unwrap();
    }
    let references = &graph.stack[0].references;
    let choices = references
        .choices
        .as_ref()
        .unwrap()
        .reconstruct(
            references,
            |target| match target {
                SemanticReferenceTarget::Player(player) => Ok(TargetRef::Player(*player)),
                _ => Err(crate::SimulationError::IncompleteKnowledge),
            },
            |_| Err(crate::SimulationError::IncompleteKnowledge),
        )
        .unwrap();
    let (cost, payment) = references
        .paid_cost
        .as_ref()
        .unwrap()
        .reconstruct(
            |source| match source {
                SemanticCostSource::Object(SemanticObjectReference::Present(handle)) => {
                    Ok(RulesSource::Object(crate::state::ObjectReference::Live(
                        *bindings.get(handle).unwrap(),
                    )))
                }
                _ => Err(crate::SimulationError::IncompleteKnowledge),
            },
            |event| Ok(*events.get(event).unwrap()),
        )
        .unwrap();
    let engine = setup.engine();
    let location = engine.location(ZoneKind::Hand, Some(PlayerId(1)));
    let object = engine.objects_in(location)[0];
    let role = ObjectRole::Spell(vizier_core::Shared::new(SpellState {
        controller: PlayerId(1),
        cast_from: location,
        cast_via: CastMethod::Normal,
        program: engine.spell_program_with_choices(object, &choices),
        choices,
        cost: cost.unwrap(),
        payment,
        cast_event: engine.state.next_event,
    }));
    let batch = engine
        .zone_batch(&[ZoneChangeRequest::move_to(
            object,
            engine.state.active_game_id(),
            engine.location(ZoneKind::Stack, None),
            RegionPlacement::Top,
            role,
        )])
        .unwrap();
    setup
        .stage(vec![MagicEventKind::ZoneChanged(batch)])
        .unwrap();
    HypotheticalPosition::new(setup.finish().unwrap(), 92, BTreeMap::new())
        .into_semantic_position()
        .unwrap()
}

#[test]
fn semantic_paid_cost_reconstructs_nonzero_fireball_in_fresh_engine() {
    let original = paid(false);
    let before = original.position.engine.serialization_record();
    let rebuilt = reconstruct(&original);
    assert_ne!(
        original.position.engine.state.canonical_hash(),
        rebuilt.position.engine.state.canonical_hash()
    );
    for mut position in [original.clone(), rebuilt] {
        vizier_core::ValidateDomain::validate(&position.position.engine.state).unwrap();
        assert!(
            position
                .observe(PlayerId(1))
                .unwrap()
                .battlefield
                .iter()
                .all(|card| card.tapped)
        );
        assert!(
            position
                .position
                .engine
                .player(PlayerId(1))
                .unwrap()
                .mana
                .is_empty()
        );
        position = action(&position, SimulationActionKind::Pass);
        position = action(&position, SimulationActionKind::Pass);
        assert!(position.observe(PlayerId(1)).unwrap().stack.is_empty());
        assert_eq!(
            position
                .position
                .engine
                .player(PlayerId(2))
                .unwrap()
                .life
                .get(),
            18
        );
        assert!(
            position
                .observe(PlayerId(1))
                .unwrap()
                .battlefield
                .iter()
                .all(|card| card.tapped)
        );
        assert!(
            position
                .position
                .engine
                .player(PlayerId(1))
                .unwrap()
                .mana
                .is_empty()
        );
    }
    assert_eq!(original.position.engine.serialization_record(), before);
    let twin = paid(true);
    for viewer in [PlayerId(1), PlayerId(2)] {
        assert_eq!(
            original
                .position
                .engine
                .semantic_reference_graph(viewer)
                .unwrap(),
            twin.position
                .engine
                .semantic_reference_graph(viewer)
                .unwrap()
        );
    }
}

#[test]
fn semantic_paid_cost_rejects_hidden_and_unmapped_payment_sources() {
    let position = paid(false);
    let original = &position.position.engine;
    let stack = original.objects_in(original.location(ZoneKind::Stack, None))[0];
    let hidden = original.objects_in(original.location(ZoneKind::Library, Some(PlayerId(2))))[0];
    for source in [
        RulesSource::Object(crate::state::ObjectReference::Live(hidden)),
        RulesSource::Ability(crate::state::AbilityInstanceId(900)),
    ] {
        let mut engine = (**original).clone();
        let ObjectRole::Spell(spell) = &mut engine.state.objects_mut().get_mut(stack).unwrap().role
        else {
            panic!("spell");
        };
        spell.payment.payments[0].source = source;
        assert!(matches!(
            engine.semantic_reference_graph(PlayerId(1)),
            Err(crate::SimulationError::IncompleteKnowledge)
        ));
    }
}
