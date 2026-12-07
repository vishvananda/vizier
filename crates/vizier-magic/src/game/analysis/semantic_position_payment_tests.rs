use super::*;
use crate::state::{DamageState, PermanentState};
use crate::{SemanticDecisionKind, SemanticPaymentAnswer, SimulationActionKind};

fn position() -> SemanticPosition {
    let pack = CardPack::from_json_lines(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/analysis/payment-sacrifices.jsonl"
    )))
    .unwrap();
    let atog = pack
        .id_for_oracle("3095f2cf-05c3-4381-929f-c526b6fc30a7")
        .unwrap();
    let ring = pack
        .id_for_oracle("6ad8011d-3471-4369-9d68-b264cc027487")
        .unwrap();
    let engine = MagicEngine::new_with_opening_hands(
        MatchId([75; 16]),
        [75; 32],
        pack,
        [
            (PlayerId(1), vec![atog, ring, ring]),
            (PlayerId(2), vec![atog, ring, ring]),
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
                .map(move |object| (player, *object))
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
    let engine = setup.finish().unwrap();
    let position = HypotheticalPosition::new(engine, 75, BTreeMap::new())
        .into_semantic_position()
        .unwrap();
    let context = position.context(PlayerId(1)).unwrap();
    let source = context
        .view
        .battlefield
        .iter()
        .find(|card| {
            let object = context
                .object(context.handle(card.handle).unwrap())
                .unwrap();
            position.position.engine.card_definition(object) == Some(atog)
                && card.controller == PlayerId(1)
        })
        .unwrap();
    action(
        &position,
        SimulationActionKind::ActivateAbility {
            source: context.handle(source.handle).unwrap(),
            ordinal: 0,
        },
    )
}

fn action(position: &SemanticPosition, kind: SimulationActionKind) -> SemanticPosition {
    let SemanticTransition::Complete { position, .. } = position
        .fork_after(
            &SimulationAction {
                player: position.actor(),
                kind,
            },
            4096,
        )
        .unwrap()
    else {
        panic!("work limit")
    };
    *position
}

fn pay(position: &SemanticPosition, kind: SemanticPaymentAnswer) -> SemanticPosition {
    let SemanticTransition::Complete { position, .. } = position
        .fork_after_answer(
            &SemanticDecisionAnswer {
                player: position.actor(),
                kind: SemanticDecisionKind::Payment(kind),
            },
            4096,
        )
        .unwrap()
    else {
        panic!("work limit")
    };
    *position
}

fn payments(position: &SemanticPosition) -> Vec<SemanticPaymentAnswer> {
    let domain = position.pending_answers(1024).unwrap();
    assert!(domain.complete);
    domain
        .choices
        .into_iter()
        .map(|answer| match answer.kind {
            SemanticDecisionKind::Payment(payment) => payment,
            _ => panic!("payment"),
        })
        .collect()
}

/// A payment of sacrifices alone.
fn sacrificing(sacrifices: Vec<AnalysisHandle>) -> SemanticPaymentAnswer {
    SemanticPaymentAnswer::Pay(crate::SimulationPaymentSelection {
        sacrifices,
        ..crate::SimulationPaymentSelection::default()
    })
}

/// The permanents the payment offers to sacrifice, by handle.
fn sacrifice_offers(position: &SemanticPosition) -> Vec<AnalysisHandle> {
    let context = position.context(PlayerId(1)).unwrap();
    context
        .view
        .payment
        .as_ref()
        .unwrap()
        .sacrifices
        .iter()
        .map(|offer| context.handle(offer.object).unwrap())
        .collect()
}

#[test]
fn semantic_payment_sacrifices_use_production_selection_commit_and_resolution() {
    let position = position();
    let before = position.position.engine.serialization_record();
    // Nothing is paid until a whole payment names its sacrifice.
    assert_eq!(payments(&position), [SemanticPaymentAnswer::Cancel]);
    let offers = sacrifice_offers(&position);
    assert_eq!(offers.len(), 2);
    for offer in offers {
        let cancelled = pay(&position, SemanticPaymentAnswer::Cancel);
        assert_eq!(cancelled.observe(PlayerId(1)).unwrap().battlefield.len(), 6);
        assert!(cancelled.observe(PlayerId(1)).unwrap().stack.is_empty());
        let committed = pay(&position, sacrificing(vec![offer]));
        assert_eq!(committed.observe(PlayerId(1)).unwrap().battlefield.len(), 5);
        assert_eq!(committed.observe(PlayerId(1)).unwrap().stack.len(), 1);
        let resolved = action(
            &action(&committed, SimulationActionKind::Pass),
            SimulationActionKind::Pass,
        );
        let view = resolved.observe(PlayerId(1)).unwrap();
        assert!(view.stack.is_empty());
        assert!(
            view.battlefield
                .iter()
                .any(|card| card.power == Some(3) && card.toughness == Some(4))
        );
    }
    assert_eq!(position.position.engine.serialization_record(), before);
}

#[test]
fn semantic_payment_rejects_unpaid_costs_foreign_sacrifices_and_reused_selections() {
    let position = position();
    let context = position.context(PlayerId(1)).unwrap();
    assert_eq!(context.payment_costs_satisfied, Some(false));
    assert_eq!(
        position
            .context(PlayerId(2))
            .unwrap()
            .payment_costs_satisfied,
        None
    );
    let enemy = context
        .view
        .battlefield
        .iter()
        .find(|card| card.controller == PlayerId(2))
        .unwrap();
    let offer = sacrifice_offers(&position)[0];
    for payment in [
        sacrificing(Vec::new()),
        sacrificing(vec![AnalysisHandle(u64::MAX)]),
        sacrificing(vec![context.handle(enemy.handle).unwrap()]),
        sacrificing(vec![offer, offer]),
    ] {
        assert!(
            position
                .fork_after_answer(
                    &SemanticDecisionAnswer {
                        player: PlayerId(1),
                        kind: SemanticDecisionKind::Payment(payment),
                    },
                    4096
                )
                .is_err()
        );
    }
    let paid = SemanticDecisionAnswer {
        player: PlayerId(1),
        kind: SemanticDecisionKind::Payment(sacrificing(vec![offer])),
    };
    let mut wrong_player = paid.clone();
    wrong_player.player = PlayerId(2);
    assert!(position.fork_after_answer(&wrong_player, 4096).is_err());
    assert!(matches!(
        position.fork_after_answer(&paid, 0).unwrap(),
        SemanticTransition::WorkLimit { work_used: 0 }
    ));
}

#[test]
fn semantic_payment_prefixes_are_bounded_and_independent_of_offer_fences() {
    use crate::game::analysis::semantic_choices::{answers, command};
    let position = position();
    let first =
        Context::from_engine(&position.position.engine, &BTreeMap::new(), PlayerId(1)).unwrap();
    let mut second =
        Context::from_engine(&position.position.engine, &BTreeMap::new(), PlayerId(1)).unwrap();
    let request = second.view.payment.as_mut().unwrap();
    request.sources.reverse();
    request.sacrifices.reverse();
    request.id = vizier_core::DecisionId(999);
    request.revision = vizier_core::StateRevision(4321);
    for offer in &mut request.sources {
        offer.id += 123;
    }
    for offer in &mut request.sacrifices {
        offer.id += 456;
    }
    for limit in [0, 1, 2, 4, 1024] {
        assert_eq!(
            answers(&first, limit).unwrap(),
            answers(&second, limit).unwrap()
        );
    }
    assert!(!answers(&first, 0).unwrap().complete);
    let prefix = answers(&first, 1).unwrap();
    assert_eq!(
        prefix.choices[0].kind,
        SemanticDecisionKind::Payment(SemanticPaymentAnswer::Cancel)
    );
    second.view.payment.as_mut().unwrap().cancelable = false;
    assert!(command(&second, &prefix.choices[0]).is_err());
    assert!(
        !answers(&second, 1024)
            .unwrap()
            .choices
            .contains(&prefix.choices[0])
    );
    assert!(matches!(
        answers(&first, 1025),
        Err(SimulationError::WorkBudget)
    ));
    let offer = second.view.payment.as_ref().unwrap().sacrifices[0].clone();
    second.view.payment.as_mut().unwrap().sacrifices = vec![offer; 1025];
    assert!(matches!(
        answers(&second, 0),
        Err(SimulationError::WorkBudget)
    ));
}

#[test]
fn semantic_payment_does_not_infer_cost_completion_from_an_empty_offer_list() {
    use crate::game::analysis::semantic_choices::answers;
    let position = position();
    let mut context =
        Context::from_engine(&position.position.engine, &BTreeMap::new(), PlayerId(1)).unwrap();
    // Projection contract regression: an impossible additional cost and a paid
    // one can both have zero candidates. Only production eligibility decides.
    context.view.payment.as_mut().unwrap().sacrifices.clear();
    assert!(
        !answers(&context, 1024)
            .unwrap()
            .choices
            .iter()
            .any(|answer| {
                answer.kind == SemanticDecisionKind::Payment(sacrificing(Vec::new()))
            })
    );
    context.payment_costs_satisfied = None;
    assert!(matches!(
        answers(&context, 1024),
        Err(SimulationError::InvalidAction)
    ));
}
