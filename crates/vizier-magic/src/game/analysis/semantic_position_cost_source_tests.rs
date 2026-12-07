use super::scalars::{action, answer};
use super::*;
use crate::game::semantic_setup::SemanticSetup;
use crate::state::{
    DamageState, ManaRequirement, ObjectReference, PermanentState, VisibilityScope,
};
use crate::{
    SemanticCostSource, SemanticDecisionKind, SemanticObjectReference, SemanticTargetGroup,
    SimulationActionKind, SimulationError, SimulationTarget,
};

const TOME: &str = "39ee576a-0803-4063-9c84-f2b537e4d44c";
const POWER: &str = "9a8c8d52-1701-4ae0-9d2d-cce4e476673b";
const DISENCHANT: &str = "a7e97fa9-4b72-4548-b854-5be5f18a6f1a";

fn initial(churn: bool) -> SemanticPosition {
    let pack = CardPack::from_json_lines(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/analysis/cost-source-closure.jsonl"
    )))
    .unwrap();
    let tome = pack.id_for_oracle(TOME).unwrap();
    let power = pack.id_for_oracle(POWER).unwrap();
    let disenchant = pack.id_for_oracle(DISENCHANT).unwrap();
    let island = pack
        .id_for_oracle("b2c6aa39-2d2a-459c-a555-fb48ba993373")
        .unwrap();
    let plains = pack
        .id_for_oracle("bc71ebf6-2056-41f7-be35-b2e5c34afa99")
        .unwrap();
    let engine = MagicEngine::new(
        MatchId([93; 16]),
        [93; 32],
        pack,
        [
            (
                PlayerId(1),
                vec![island, island, island, island, island, tome, power],
            ),
            (PlayerId(2), vec![plains, plains, plains, disenchant]),
        ],
    )
    .unwrap();
    let mut requests = Vec::new();
    for player in [PlayerId(1), PlayerId(2)] {
        let mut lands = 0;
        for object in engine.objects_in(engine.location(ZoneKind::Library, Some(player))) {
            let definition = engine.card_definition(*object).unwrap();
            let permanent = if definition == island || definition == plains {
                lands += 1;
                if lands > if player == PlayerId(1) { 4 } else { 2 } {
                    continue;
                }
                true
            } else {
                definition == tome
            };
            let (zone, owner, role) = if permanent {
                (
                    ZoneKind::Battlefield,
                    None,
                    ObjectRole::Permanent(PermanentState {
                        base_controller: player,
                        controlled_since: engine.active_flow().turn.started_at,
                        tapped: false,
                        tap_state_epoch: engine.state.next_timestamp,
                        phased_out: false,
                        damage: DamageState {
                            marked: 0.into(),
                            deathtouch_sources: vec![],
                            last_marked_at: None,
                        },
                        battlefield_timestamp: engine.state.next_timestamp,
                        last_declared_attacker_turn: None,
                    }),
                )
            } else {
                (ZoneKind::Hand, Some(player), ObjectRole::ZoneCard)
            };
            requests.push(ZoneChangeRequest::move_to(
                *object,
                engine.state.active_game_id(),
                engine.location(zone, owner),
                RegionPlacement::Top,
                role,
            ));
        }
    }
    let batch = engine.zone_batch(&requests).unwrap();
    let mut setup = SemanticSetup::new(engine).unwrap();
    setup
        .stage(vec![MagicEventKind::ZoneChanged(batch)])
        .unwrap();
    if churn {
        let engine = setup.engine();
        let location = engine.location(ZoneKind::Library, Some(PlayerId(1)));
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
    HypotheticalPosition::new(setup.finish().unwrap(), 93, BTreeMap::new())
        .into_semantic_position()
        .unwrap()
}

fn card(
    position: &SemanticPosition,
    oracle: &str,
    zone: ZoneKind,
    owner: PlayerId,
) -> AnalysisHandle {
    let engine = &position.position.engine;
    let definition = engine.pack.id_for_oracle(oracle).unwrap();
    let location = engine.location(zone, (zone != ZoneKind::Battlefield).then_some(owner));
    let object = engine
        .objects_in(location)
        .iter()
        .find(|object| engine.card_definition(**object) == Some(definition))
        .unwrap();
    position
        .context(position.actor())
        .unwrap()
        .bound_object(*object)
        .unwrap()
}

fn pay(mut position: SemanticPosition) -> SemanticPosition {
    for _ in 0..8 {
        if position
            .observe(position.actor())
            .unwrap()
            .payment
            .is_none()
        {
            return position;
        }
        position = super::pay_whole(&position);
    }
    panic!("payment did not complete")
}

fn cast(position: &SemanticPosition, oracle: &str, target: AnalysisHandle) -> SemanticPosition {
    let spell = card(position, oracle, ZoneKind::Hand, position.actor());
    let position = action(position, SimulationActionKind::Cast(spell));
    let group_id = position
        .observe(position.actor())
        .unwrap()
        .decision
        .as_ref()
        .unwrap()
        .groups[0]
        .id;
    pay(answer(
        &position,
        SemanticDecisionKind::Targets(vec![SemanticTargetGroup {
            group_id,
            targets: vec![SimulationTarget::Card(target)],
            divisions: vec![],
        }]),
    ))
}

fn resolve(position: &SemanticPosition) -> SemanticPosition {
    action(
        &action(position, SimulationActionKind::Pass),
        SimulationActionKind::Pass,
    )
}

pub(super) fn attached(churn: bool) -> SemanticPosition {
    let position = initial(churn);
    let tome = card(&position, TOME, ZoneKind::Battlefield, PlayerId(1));
    let position = resolve(&cast(&position, POWER, tome));
    let tome = card(&position, TOME, ZoneKind::Battlefield, PlayerId(1));
    pay(action(
        &position,
        SimulationActionKind::ActivateAbility {
            source: tome,
            ordinal: 0,
        },
    ))
}

pub(super) fn departed(churn: bool) -> SemanticPosition {
    let position = attached(churn);
    let position = action(&position, SimulationActionKind::Pass);
    assert_eq!(position.actor(), PlayerId(2));
    let power = card(&position, POWER, ZoneKind::Battlefield, PlayerId(1));
    resolve(&cast(&position, DISENCHANT, power))
}

fn retired_cost_source(position: &SemanticPosition) -> (ObjectId, crate::state::LastKnownId) {
    let engine = &position.position.engine;
    let object = engine.objects_in(engine.location(ZoneKind::Stack, None))[0];
    let ObjectRole::StackAbility(ability) = &engine.rules_query().object(object).unwrap().role
    else {
        panic!("ability")
    };
    let cost = ability.activation_cost.as_ref().unwrap();
    assert_eq!(cost.reductions[0].amount.get(), 2);
    assert!(cost.components.iter().any(|component| matches!(component.kind,
        crate::state::CostComponentKind::Mana(ManaRequirement::Generic(amount)) if amount.get() == 2)));
    let RulesSource::Object(ObjectReference::Live(source)) = cost.reductions[0].source else {
        panic!("historical source")
    };
    assert!(engine.rules_query().object(source).is_none());
    (source, engine.state.last_known.latest_for(source).unwrap())
}

#[test]
fn semantic_cost_source_uses_production_retired_information_without_repricing() {
    let position = departed(false);
    let before = position.position.engine.serialization_record();
    let (_, snapshot) = retired_cost_source(&position);
    let graph = position.references(PlayerId(1)).unwrap();
    assert_eq!(graph.snapshots.len(), 1);
    assert_eq!(
        graph.snapshots[0].representation.card_definition().unwrap(),
        position.position.engine.pack.id_for_oracle(POWER).unwrap()
    );
    let facts = graph.stack[0].references.paid_cost.as_ref().unwrap();
    assert_eq!(
        facts.locked.as_ref().unwrap().reductions[0].source,
        SemanticCostSource::Object(SemanticObjectReference::Snapshot(graph.snapshots[0].handle))
    );
    let engine = &position.position.engine;
    let object = engine.objects_in(engine.location(ZoneKind::Stack, None))[0];
    let ObjectRole::StackAbility(ability) = &engine.rules_query().object(object).unwrap().role
    else {
        panic!("ability")
    };
    let events = facts
        .payment
        .payments
        .iter()
        .zip(&ability.payment.payments)
        .map(|(fact, local)| (fact.produced_by, local.produced_by))
        .collect::<BTreeMap<_, _>>();
    let (cost, payment) = facts
        .reconstruct(
            |source| match source {
                SemanticCostSource::Object(SemanticObjectReference::Snapshot(handle))
                    if *handle == graph.snapshots[0].handle =>
                {
                    Ok(RulesSource::Object(ObjectReference::LastKnown(snapshot)))
                }
                SemanticCostSource::Object(SemanticObjectReference::Present(handle)) => {
                    Ok(RulesSource::Object(ObjectReference::Live(
                        position.context(PlayerId(1)).unwrap().object(*handle)?,
                    )))
                }
                _ => Err(SimulationError::IncompleteKnowledge),
            },
            |event| Ok(events[event]),
        )
        .unwrap();
    assert_eq!(payment, ability.payment);
    let mut mapped = (**engine).clone();
    let ObjectRole::StackAbility(ability) =
        &mut mapped.state.objects_mut().get_mut(object).unwrap().role
    else {
        panic!("ability")
    };
    ability.activation_cost = cost;
    ability.payment = payment;
    vizier_core::ValidateDomain::validate(&mapped.state).unwrap();
    let mapped = HypotheticalPosition::new(mapped, 94, BTreeMap::new())
        .into_semantic_position()
        .unwrap();
    for child in [&position, &mapped] {
        let resolved = resolve(child);
        assert_eq!(hand(resolved.context(PlayerId(1)).unwrap()).len(), 1);
        assert!(resolved.observe(PlayerId(1)).unwrap().stack.is_empty());
        assert!(
            resolved
                .position
                .engine
                .player(PlayerId(1))
                .unwrap()
                .mana
                .is_empty()
        );
        assert!(
            resolved
                .observe(PlayerId(1))
                .unwrap()
                .battlefield
                .iter()
                .filter(|card| card.controller == PlayerId(1))
                .all(|card| card.tapped)
        );
    }
    assert_eq!(position.position.engine.serialization_record(), before);
}

#[test]
fn semantic_cost_source_resumption_preserves_scope_and_hidden_history() {
    let original = departed(false);
    let twin = departed(true);
    assert_ne!(
        original.position.engine.state.canonical_hash(),
        twin.position.engine.state.canonical_hash()
    );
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
    let (_, snapshot) = retired_cost_source(&original);
    for kind in 0..4 {
        let mut engine = (*original.position.engine).clone();
        std::sync::Arc::make_mut(&mut engine.state.last_known).edit(snapshot, |state| match kind {
            0 => state.visibility = VisibilityScope::Private,
            1 => state.visibility = VisibilityScope::Players(vec![PlayerId(1)]),
            2 => state.game = crate::state::GameInstanceId::from_index(99),
            _ => state.object.game = crate::state::GameInstanceId::from_index(99),
        });
        for viewer in [PlayerId(1), PlayerId(2)] {
            let result = engine.semantic_reference_graph(viewer);
            if kind == 1 && viewer == PlayerId(1) {
                result.unwrap();
            } else {
                assert!(matches!(result, Err(SimulationError::IncompleteKnowledge)));
            }
        }
    }
}
