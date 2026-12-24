use super::scalars::{action, answer};
use super::*;
use crate::state::{DamageState, ManaKind, PermanentState};
use crate::{
    SemanticDecisionKind, SemanticManaAbility, SemanticTargetGroup, SimulationActionKind,
    SimulationTarget,
};

fn pending() -> SemanticPosition {
    let pack = CardPack::from_json_lines(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/analysis/mana-decisions.jsonl"
    )))
    .unwrap();
    let island = pack
        .id_for_oracle("b2c6aa39-2d2a-459c-a555-fb48ba993373")
        .unwrap();
    let dual = pack
        .id_for_oracle("c718911c-c955-4eb9-9e16-be4bd49a4e4e")
        .unwrap();
    let drain = pack
        .id_for_oracle("0669172d-396b-4f5a-9703-129c5c849b55")
        .unwrap();
    let engine = MagicEngine::new_with_opening_hands(
        MatchId([77; 16]),
        [77; 32],
        pack,
        [
            (PlayerId(1), vec![island, island, drain]),
            (PlayerId(2), vec![dual, dual, dual]),
        ],
        3,
    )
    .unwrap();
    let requests = [PlayerId(1), PlayerId(2)]
        .into_iter()
        .flat_map(|player| {
            engine
                .objects_in(engine.location(ZoneKind::Hand, Some(player)))
                .iter()
                .copied()
                .filter(|object| engine.card_definition(*object) != Some(drain))
                .take(2)
                .map(move |object| (player, object))
        })
        .map(|(player, object)| {
            ZoneChangeRequest::move_to(
                object,
                engine.state.active_game_id(),
                engine.location(ZoneKind::Battlefield, None),
                RegionPlacement::Top,
                ObjectRole::Permanent(PermanentState {
                    base_controller: player,
                    controlled_since: engine.state.next_timestamp,
                    tapped: false,
                    tap_state_epoch: engine.state.next_timestamp,
                    phased_out: false,
                    damage: DamageState {
                        marked: 0.into(),
                        deathtouch_sources: Vec::new(),
                        last_marked_at: None,
                    },
                    battlefield_timestamp: engine.state.next_timestamp,
                    last_declared_attacker_turn: None,
                }),
            )
        })
        .collect::<Vec<_>>();
    let batch = engine.zone_batch(&requests).unwrap();
    let mut setup = crate::game::semantic_setup::SemanticSetup::new(engine).unwrap();
    setup
        .stage(vec![MagicEventKind::ZoneChanged(batch)])
        .unwrap();
    let mut position = HypotheticalPosition::new(setup.finish().unwrap(), 77, BTreeMap::new())
        .into_semantic_position()
        .unwrap();
    let spell = hand(position.context(PlayerId(1)).unwrap())[0];
    position = action(&position, SimulationActionKind::Cast(spell));
    let group_id = position
        .observe(PlayerId(1))
        .unwrap()
        .decision
        .as_ref()
        .unwrap()
        .groups[0]
        .id;
    position = answer(
        &position,
        SemanticDecisionKind::Targets(vec![SemanticTargetGroup {
            group_id,
            targets: vec![SimulationTarget::Player(PlayerId(2))],
            divisions: vec![],
        }]),
    );
    if position.observe(PlayerId(1)).unwrap().payment.is_some() {
        position = super::pay_whole(&position);
    }
    position = action(&position, SimulationActionKind::Pass);
    action(&position, SimulationActionKind::Pass)
}

#[test]
fn semantic_mana_choices_execute_all_dual_land_sequences() {
    let position = pending();
    assert_eq!(position.actor(), PlayerId(2));
    assert!(
        position
            .observe(PlayerId(1))
            .unwrap()
            .mana_ability
            .is_none()
    );
    let before = position.position.engine.serialization_record();
    let first = position.pending_answers(1024).unwrap();
    assert!(first.complete);
    assert_eq!(first.choices.len(), 4);
    let mut paths = 0;
    let mut pools = BTreeMap::new();
    for first in first.choices {
        let next = answer(&position, first.kind.clone());
        // The projection previews the chosen tap; authoritative mutations remain
        // staged until every land has a selection.
        assert_eq!(
            next.observe(PlayerId(2))
                .unwrap()
                .battlefield
                .iter()
                .filter(|card| card.controller == PlayerId(2) && card.tapped)
                .count(),
            1
        );
        assert_eq!(
            next.position.engine.state.canonical_hash(),
            position.position.engine.state.canonical_hash()
        );
        let second = next.pending_answers(1024).unwrap();
        assert!(second.complete);
        assert_eq!(second.choices.len(), 2);
        assert!(next.fork_after_answer(&first, 4096).is_err());
        for second in second.choices {
            let end = answer(&next, second.kind);
            assert!(end.observe(PlayerId(2)).unwrap().mana_ability.is_none());
            assert!(
                end.observe(PlayerId(2))
                    .unwrap()
                    .battlefield
                    .iter()
                    .filter(|card| card.controller == PlayerId(2))
                    .all(|card| card.tapped)
            );
            let mana = &end.position.engine.player(PlayerId(1)).unwrap().mana;
            assert_eq!(mana.iter().map(|unit| unit.amount.get()).sum::<i64>(), 2);
            let amount = |kind| {
                mana.iter()
                    .filter(|unit| unit.kind == kind)
                    .map(|unit| unit.amount.get())
                    .sum::<i64>()
            };
            *pools
                .entry((amount(ManaKind::Blue), amount(ManaKind::Red)))
                .or_insert(0) += 1;
            assert!(
                end.position
                    .engine
                    .player(PlayerId(2))
                    .unwrap()
                    .mana
                    .is_empty()
            );
            assert!(end.observe(PlayerId(1)).unwrap().stack.is_empty());
            paths += 1;
        }
    }
    assert_eq!(paths, 8);
    assert_eq!(
        pools,
        BTreeMap::from([((2, 0), 2), ((1, 1), 4), ((0, 2), 2)])
    );
    assert_eq!(position.position.engine.serialization_record(), before);
}

#[test]
fn semantic_mana_choices_rebind_fences_and_bound_canonical_prefixes() {
    use crate::game::analysis::semantic_choices::{answers, command};
    let position = pending();
    let first = position.context(PlayerId(2)).unwrap();
    let mut twin =
        Context::from_engine(&position.position.engine, &BTreeMap::new(), PlayerId(2)).unwrap();
    let request = twin.view.mana_ability.as_mut().unwrap();
    request.id = vizier_core::DecisionId(999);
    request.revision = vizier_core::StateRevision(888);
    request.sources.reverse();
    for limit in [0, 1, 2, 4, 1024] {
        let choices = answers(first, limit).unwrap();
        assert_eq!(choices, answers(&twin, limit).unwrap());
        assert!(choices.choices.len() <= limit);
        assert_eq!(choices.complete, limit >= 4);
    }
    let choice = answers(first, 4).unwrap().choices.remove(0);
    assert!(matches!(
        command(&twin, &choice).unwrap(),
        MagicCommand::ChooseManaAbility {
            decision_id: vizier_core::DecisionId(999),
            decision_revision: vizier_core::StateRevision(888),
            ..
        }
    ));
    let SemanticDecisionKind::ManaAbility(source) = choice.kind else {
        panic!("mana")
    };
    for forged in [
        SemanticManaAbility {
            source: AnalysisHandle(u64::MAX),
            ..source
        },
        SemanticManaAbility {
            ordinal: u32::MAX,
            ..source
        },
        SemanticManaAbility {
            mana: Some(ManaKind::Green.into()),
            ..source
        },
    ] {
        assert!(
            command(
                &twin,
                &SemanticDecisionAnswer {
                    player: PlayerId(2),
                    kind: SemanticDecisionKind::ManaAbility(forged),
                }
            )
            .is_err()
        );
    }
    assert!(
        command(
            &twin,
            &SemanticDecisionAnswer {
                player: PlayerId(1),
                kind: SemanticDecisionKind::ManaAbility(source),
            }
        )
        .is_err()
    );
    assert!(
        command(
            &twin,
            &SemanticDecisionAnswer {
                player: PlayerId(2),
                kind: SemanticDecisionKind::CancelTargets,
            }
        )
        .is_err()
    );
    assert!(matches!(
        answers(first, 1025),
        Err(SimulationError::WorkBudget)
    ));
    let request = twin.view.mana_ability.as_mut().unwrap();
    request.sources = vec![request.sources[0].clone(); 1025];
    assert!(matches!(
        answers(&twin, 0),
        Err(SimulationError::WorkBudget)
    ));
}
