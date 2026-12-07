use super::scalars::{action, answer};
use super::*;
use crate::state::{DamageState, ObjectReference, PermanentState, TypedValue};
use crate::{SemanticDecisionKind, SemanticTargetGroup, SimulationActionKind, SimulationTarget};

const TABLET: &str = "a1ab033f-9605-4ca2-a98b-c0b2e1599609";
const STRIP: &str = "d21a89eb-7c5b-459a-acc7-12b20b13bf79";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";

fn initial() -> SemanticPosition {
    let pack = CardPack::from_json_lines(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/analysis/activation-captures.jsonl"
    )))
    .unwrap();
    let tablet = pack.id_for_oracle(TABLET).unwrap();
    let strip = pack.id_for_oracle(STRIP).unwrap();
    let island = pack.id_for_oracle(ISLAND).unwrap();
    let mut topology = crate::state::TopologyDescriptor::standard_two_player(
        [PlayerId(1), PlayerId(2)],
        20.into(),
    );
    topology.enabled_shared_zones.insert(ZoneKind::Ante);
    let engine = MagicEngine::new_with_topology(
        MatchId([96; 16]),
        [96; 32],
        pack,
        &topology,
        vec![
            (
                PlayerId(1),
                vec![tablet, island, island, island, island, island],
            ),
            (PlayerId(2), vec![strip, island]),
        ],
        0,
    )
    .unwrap();
    let mut requests = Vec::new();
    for player in [PlayerId(1), PlayerId(2)] {
        let mut islands = 0;
        for object in engine.objects_in(engine.location(ZoneKind::Library, Some(player))) {
            if engine.card_definition(*object) == Some(island) {
                islands += 1;
                if player == PlayerId(2) || islands > 4 {
                    continue;
                }
            }
            requests.push(ZoneChangeRequest::move_to(
                *object,
                engine.state.active_game_id(),
                engine.location(ZoneKind::Battlefield, None),
                RegionPlacement::Top,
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
            ));
        }
    }
    let batch = engine.zone_batch(&requests).unwrap();
    let mut setup = crate::game::semantic_setup::SemanticSetup::new(engine).unwrap();
    setup
        .stage(vec![MagicEventKind::ZoneChanged(batch)])
        .unwrap();
    HypotheticalPosition::new(setup.finish().unwrap(), 96, BTreeMap::new())
        .into_semantic_position()
        .unwrap()
}

fn handle(position: &SemanticPosition, oracle: &str) -> AnalysisHandle {
    let engine = &position.position.engine;
    let definition = engine.pack.id_for_oracle(oracle).unwrap();
    let object = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .find(|object| engine.card_definition(**object) == Some(definition))
        .unwrap();
    position
        .context(position.actor())
        .unwrap()
        .bound_object(*object)
        .unwrap()
}

fn activate(position: &SemanticPosition, oracle: &str, target: AnalysisHandle) -> SemanticPosition {
    let source = handle(position, oracle);
    let offered = position.legal_actions(1024).unwrap().actions.into_iter().find(|action|
        matches!(action.kind, SimulationActionKind::ActivateAbility { source: candidate, .. } if candidate == source))
        .expect("fixture ability must be offered");
    let position = action(position, offered.kind);
    let group_id = position
        .observe(position.actor())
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
            targets: vec![SimulationTarget::Card(target)],
            divisions: vec![],
        }]),
    );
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

#[test]
fn semantic_activated_captures_follow_information_without_reviving_a_target() {
    let position = initial();
    let target = handle(&position, STRIP);
    let position = activate(&position, TABLET, target);
    let position = action(&position, SimulationActionKind::Pass);
    assert_eq!(position.actor(), PlayerId(2));
    let target = handle(&position, ISLAND);
    let position = activate(&position, STRIP, target);
    let position = action(
        &action(&position, SimulationActionKind::Pass),
        SimulationActionKind::Pass,
    );
    let engine = &position.position.engine;
    let object = engine.objects_in(engine.location(ZoneKind::Stack, None))[0];
    let ObjectRole::StackAbility(ability) = &engine.rules_query().object(object).unwrap().role
    else {
        panic!("ability")
    };
    assert!(matches!(
        ability.captured.as_slice(),
        [
            TypedValue::Object(ObjectReference::Live(_)),
            TypedValue::Object(ObjectReference::LastKnown(_))
        ]
    ));
    let mut corrupted = (**engine).clone();
    let ObjectRole::StackAbility(changed) =
        &mut corrupted.state.objects_mut().get_mut(object).unwrap().role
    else {
        panic!("ability")
    };
    changed.captured[1] = changed.captured[0].clone();
    assert_eq!(
        corrupted.semantic_reference_graph(PlayerId(1)).unwrap_err(),
        crate::SimulationError::IncompleteKnowledge
    );
    let mapped = super::activations::reconstructed(&position);
    for child in [&position, &mapped] {
        let resolved = action(
            &action(child, SimulationActionKind::Pass),
            SimulationActionKind::Pass,
        );
        assert!(resolved.observe(PlayerId(1)).unwrap().stack.is_empty());
        let tablet = handle(&resolved, TABLET);
        let context = resolved.context(resolved.actor()).unwrap();
        assert!(
            resolved
                .position
                .engine
                .rules_query()
                .object(context.object(tablet).unwrap())
                .is_some()
        );
        assert!(
            resolved
                .position
                .engine
                .player(PlayerId(1))
                .unwrap()
                .mana
                .is_empty()
        );
        assert_eq!(
            resolved
                .position
                .engine
                .player(PlayerId(2))
                .unwrap()
                .life
                .get(),
            20
        );
    }
}
