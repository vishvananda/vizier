use super::*;
use vizier_content_magic::BasicLandType;
use vizier_core::{DenseId, PlayerId};
use vizier_magic::state::{
    Color, DecisionValue, GameInt, ManaKind, ModeId, TextWordSubstitution, VariableId,
};
use vizier_magic::{
    AnalysisHandle, SemanticEffectHandle, SemanticTargetGroup, SimulationActionKind,
    SimulationDamage, SimulationDecision, SimulationTarget,
};

fn request() -> SimulationSearchRequest {
    SimulationSearchRequest {
        root_epoch: 2,
        declared_decks: [1, 2]
            .into_iter()
            .map(|player| SimulationDecklist {
                player: PlayerId(player),
                definitions: vec![DenseId::from_index(0); 40],
            })
            .collect(),
        independent_seed: [8; 32],
        samples: 3,
        limits: SearchLimits::default(),
    }
}

fn action_kinds() -> Vec<SimulationActionKind> {
    let one = AnalysisHandle(1);
    let two = AnalysisHandle(2);
    vec![
        SimulationActionKind::PlayLand(one),
        SimulationActionKind::Cast(two),
        SimulationActionKind::Attack {
            attacker_defenders: Vec::new(),
            attackers: vec![one, two],
            defender: PlayerId(2),
        },
        SimulationActionKind::Attack {
            attacker_defenders: Vec::new(),
            attackers: Vec::new(),
            defender: PlayerId(2),
        },
        SimulationActionKind::Block(vec![(one, two)]),
        SimulationActionKind::Damage(vec![
            SimulationDamage {
                source: one,
                target: SimulationTarget::Card(two),
                amount: 2,
            },
            SimulationDamage {
                source: two,
                target: SimulationTarget::Player(PlayerId(1)),
                amount: 3,
            },
        ]),
        SimulationActionKind::SelectCards(vec![one]),
        SimulationActionKind::SelectCards(vec![two, one]),
        SimulationActionKind::ChooseDiscardPlacement(vec![two, one]),
        SimulationActionKind::PaySource {
            source: one,
            ordinal: 2,
            mana: Some(ManaKind::Blue.into()),
            accepted: None,
            sacrifice: Some(two),
            counters_removed: None,
        },
        SimulationActionKind::PaySpecial(SemanticEffectHandle(2)),
        SimulationActionKind::PaySource {
            source: one,
            ordinal: 0,
            mana: None,
            accepted: None,
            sacrifice: None,
            counters_removed: None,
        },
        SimulationActionKind::ActivateMana {
            source: two,
            ordinal: 1,
            mana: Some(ManaKind::Colorless.into()),
            accepted: None,
        },
        SimulationActionKind::CommitPayment,
        SimulationActionKind::CancelPayment,
        SimulationActionKind::Pay(vizier_magic::SimulationPaymentSelection {
            assist_player: None,
            assist_amount: None,
            special_sources: vec![SemanticEffectHandle(3), SemanticEffectHandle(3)],
            floating: vec![0],
            floating_assignments: vec![vizier_magic::FloatingManaAssignment {
                pick: 0,
                requirement: vizier_magic::state::CostComponentId(2),
            }],
            ..vizier_magic::SimulationPaymentSelection::default()
        }),
        SimulationActionKind::Pass,
        SimulationActionKind::Keep,
        SimulationActionKind::Mulligan,
        SimulationActionKind::ActivateAbility {
            source: one,
            ordinal: 0,
        },
        SimulationActionKind::ChooseTarget(SimulationTarget::Card(two)),
        SimulationActionKind::ChooseTarget(SimulationTarget::Player(PlayerId(2))),
        SimulationActionKind::CancelTarget,
        SimulationActionKind::ChooseVariables(vec![(VariableId(0), GameInt::new(3))]),
        SimulationActionKind::ChooseVariables(vec![
            (VariableId(0), GameInt::new(0)),
            (VariableId(1), GameInt::new(-2)),
        ]),
        SimulationActionKind::ChooseModes(vec![ModeId(1)]),
        SimulationActionKind::ChooseObject(two),
        SimulationActionKind::ChooseComponent(vizier_content_magic::CardDefId::from_index(2)),
        SimulationActionKind::ChooseManaAbility {
            source: one,
            ordinal: 1,
            mana: Some(ManaKind::Green.into()),
        },
        SimulationActionKind::SacrificeForPayment(one),
        SimulationActionKind::ChooseTappedState {
            target: two,
            tapped: true,
        },
        SimulationActionKind::ChooseBasicLandType(BasicLandType::Swamp),
        SimulationActionKind::ChooseVenture(crate::VentureOption::Dungeon(
            vizier_content_magic::CardDefId::from_index(2),
        )),
        SimulationActionKind::ChooseVenture(crate::VentureOption::Room(
            vizier_content_magic::dungeon::DungeonRoomId(u16::MAX),
        )),
        SimulationActionKind::ChooseBoolean(false),
        SimulationActionKind::ChooseBoolean(true),
        SimulationActionKind::ChooseScalar(DecisionValue::Color(Color::Blue)),
        SimulationActionKind::ChooseTextWord {
            target: one,
            substitution: TextWordSubstitution::Color {
                from: Color::Red,
                to: Color::Blue,
            },
        },
        SimulationActionKind::ChooseDamageInterception(2),
        SimulationActionKind::ChooseReplacement(0),
        SimulationActionKind::OrderTriggers(vec![1, 0]),
        SimulationActionKind::CancelChoice,
        SimulationActionKind::ChooseTargets(vec![
            SemanticTargetGroup {
                group_id: 0,
                targets: vec![
                    SimulationTarget::Player(PlayerId(2)),
                    SimulationTarget::Card(one),
                ],
                divisions: vec![1, 3],
            },
            SemanticTargetGroup {
                group_id: 1,
                targets: Vec::new(),
                divisions: Vec::new(),
            },
        ]),
    ]
}

fn report(kind: SimulationActionKind) -> BeliefSearchReport<SimulationAction> {
    let action = SimulationAction {
        player: PlayerId(1),
        kind,
    };
    BeliefSearchReport {
        action: Some(action.clone()),
        candidates: vec![BeliefActionValue {
            action,
            score_sum: 100,
            worst: SearchScore::LOSS,
            best: SearchScore::WIN,
            proven: false,
        }],
        completed_depth: 2,
        samples: 3,
        interrupted: true,
        truncated_actions: true,
        no_progress: false,
        excluded_actions: Vec::new(),
        static_action: None,
        stats: SearchStats {
            nodes: 40,
            transitions: 39,
            evaluations: 20,
            rules_work: 120,
            cache_hits: 2,
            cutoffs: 5,
            planning_steps: 10,
            cycle_exclusions: 3,
        },
    }
}

#[test]
fn v8_search_rejects_retired_engine_local_auto_payment() {
    use vizier_protocol::vizier::analysis::v7 as old;
    let encoded = encode_simulation_search_response(2, &report(SimulationActionKind::Pass));
    let mut response = old::SearchResponse::decode(encoded.as_slice()).unwrap();
    // Keep the current outer schema while injecting the retired nested tag.
    // Unknown fields must never become a pass or an inferred payment plan.
    response.action.as_mut().unwrap().kind =
        Some(old::simulation_action::Kind::AutoPay(old::EmptyAction {}));
    assert!(decode_simulation_search_response(&response.encode_to_vec()).is_err());
}

#[test]
fn planning_exclusions_and_no_progress_round_trip_without_invented_scores() {
    let mut progress = report(SimulationActionKind::Pass);
    progress.excluded_actions.push(SimulationAction {
        player: PlayerId(1),
        kind: SimulationActionKind::Cast(AnalysisHandle(77)),
    });
    let bytes = encode_simulation_search_response(2, &progress);
    let (_, decoded) = decode_simulation_search_response(&bytes).unwrap();
    assert_eq!(decoded.excluded_actions, progress.excluded_actions);
    assert_eq!(decoded.stats, progress.stats);
    assert!(!decoded.no_progress);

    progress.action = None;
    progress.candidates.clear();
    progress.completed_depth = 0;
    progress.interrupted = false;
    progress.no_progress = true;
    let bytes = encode_simulation_search_response(2, &progress);
    let (_, decoded) = decode_simulation_search_response(&bytes).unwrap();
    assert!(decoded.no_progress);
    assert!(decoded.action.is_none() && decoded.candidates.is_empty());
    assert_eq!(decoded.excluded_actions, progress.excluded_actions);

    let base = wire::SearchResponse::decode(bytes.as_slice()).unwrap();
    for edit in [
        |value: &mut wire::SearchResponse| value.no_progress = false,
        |value: &mut wire::SearchResponse| value.completed_depth = 1,
        |value: &mut wire::SearchResponse| value.interrupted = true,
        |value: &mut wire::SearchResponse| value.excluded_actions.clear(),
        |value: &mut wire::SearchResponse| value.action = Some(value.excluded_actions[0].clone()),
        |value: &mut wire::SearchResponse| {
            value
                .excluded_actions
                .push(value.excluded_actions[0].clone());
        },
    ] {
        let mut invalid = base.clone();
        edit(&mut invalid);
        assert!(decode_simulation_search_response(&invalid.encode_to_vec()).is_err());
    }
}

#[test]
fn search_request_and_all_semantic_actions_round_trip() {
    let expected = encode_simulation_search_request(&request());
    let decoded = decode_simulation_search_request(&expected).unwrap();
    assert_eq!(encode_simulation_search_request(&decoded), expected);
    for kind in action_kinds() {
        let mut report = report(kind);
        // A terminal value carries distance as well as the decided outcome.
        // The wire must preserve that ordering between two wins or losses.
        report.candidates[0].worst = SearchScore::LOSS.at_distance(3);
        report.candidates[0].best = SearchScore::WIN.at_distance(5);
        let expected = encode_simulation_search_response(2, &report);
        let (epoch, decoded) = decode_simulation_search_response(&expected).unwrap();
        assert_eq!(epoch, 2);
        assert_eq!(decoded.action, report.action);
        assert_eq!(decoded.candidates, report.candidates);
        assert_eq!(decoded.stats, report.stats);
        assert_eq!(encode_simulation_search_response(epoch, &decoded), expected);
    }
}

#[test]
fn payment_action_rejects_zero_effect_handle() {
    let action = wire::SimulationAction {
        player: 1,
        kind: Some(wire::simulation_action::Kind::Pay(wire::PaymentAction {
            floating_assignments: Vec::new(),
            assist_player: None,
            assist_amount: None,
            phyrexian_life: 0,
            sources: Vec::new(),
            floating: Vec::new(),
            sacrifices: Vec::new(),
            counters: Vec::new(),
            special_sources: vec![0],
        })),
    };
    assert!(super::analysis_action::decode(action).is_err());
    assert!(
        super::analysis_action::decode(wire::SimulationAction {
            player: 1,
            kind: Some(wire::simulation_action::Kind::PaySpecial(0)),
        })
        .is_err()
    );
}

#[test]
fn search_wire_preserves_unscored_interruption_without_a_fake_value() {
    let mut report = report(SimulationActionKind::Pass);
    report.candidates.clear();
    report.completed_depth = 0;
    let (_, decoded) =
        decode_simulation_search_response(&encode_simulation_search_response(8, &report)).unwrap();
    assert!(decoded.candidates.is_empty());
    assert!(decoded.interrupted);
    assert_eq!(decoded.completed_depth, 0);
    assert_eq!(decoded.action, report.action);
    // A deadline before the first scored depth carries no recommendation.
    report.action = None;
    let bytes = encode_simulation_search_response(8, &report);
    let (_, decoded) = decode_simulation_search_response(&bytes).unwrap();
    assert_eq!(encode_simulation_search_response(8, &decoded), bytes);
    report.interrupted = false;
    assert!(
        decode_simulation_search_response(&encode_simulation_search_response(8, &report)).is_err()
    );
}

#[test]
fn search_wire_rejects_bad_versions_epochs_seeds_and_oversized_inputs() {
    let base = wire::SearchRequest::decode(encode_simulation_search_request(&request()).as_slice())
        .unwrap();
    for edit in [
        |v: &mut wire::SearchRequest| v.schema_version = 2,
        |v: &mut wire::SearchRequest| v.schema_version = 3,
        |v: &mut wire::SearchRequest| v.schema_version = 4,
        |v: &mut wire::SearchRequest| v.root_epoch = 0,
        |v: &mut wire::SearchRequest| v.independent_seed.truncate(31),
        |v: &mut wire::SearchRequest| v.declared_decks[0].definitions.resize(4097, 0),
        |v: &mut wire::SearchRequest| v.limits.as_mut().unwrap().max_depth = u32::MAX,
    ] {
        let mut invalid = base.clone();
        edit(&mut invalid);
        assert!(decode_simulation_search_request(&invalid.encode_to_vec()).is_err());
    }
    assert!(
        decode_simulation_search_request(&vec![
            0;
            super::super::MAXIMUM_ANALYSIS_OBSERVATION_BYTES + 1
        ])
        .is_err()
    );
    assert!(decode_simulation_search_response(&[255]).is_err());
}

#[test]
fn search_results_reject_missing_actions_bad_targets_and_impossible_scores() {
    let base = wire::SearchResponse::decode(
        encode_simulation_search_response(2, &report(SimulationActionKind::Pass)).as_slice(),
    )
    .unwrap();
    for edit in [
        |v: &mut wire::SearchResponse| v.schema_version = 3,
        |v: &mut wire::SearchResponse| v.schema_version = 4,
        |v: &mut wire::SearchResponse| v.action = None,
        |v: &mut wire::SearchResponse| v.action.as_mut().unwrap().kind = None,
        |v: &mut wire::SearchResponse| v.action.as_mut().unwrap().player = 0,
        |v: &mut wire::SearchResponse| v.candidates[0].score_sum = i64::MAX,
        |v: &mut wire::SearchResponse| v.candidates[0].worst = i32::MIN,
        |v: &mut wire::SearchResponse| v.samples = 33,
        |v: &mut wire::SearchResponse| v.completed_depth = 0,
        |v: &mut wire::SearchResponse| {
            v.action.as_mut().unwrap().kind = Some(wire::simulation_action::Kind::Cast(0));
        },
    ] {
        let mut invalid = base.clone();
        edit(&mut invalid);
        assert!(decode_simulation_search_response(&invalid.encode_to_vec()).is_err());
    }
}

#[test]
fn decision_search_responses_round_trip_and_keep_first_steps_for_old_readers() {
    let step = |kind| SimulationAction {
        player: PlayerId(1),
        kind,
    };
    let cast = SimulationDecision {
        steps: vec![
            step(SimulationActionKind::Cast(AnalysisHandle(2))),
            step(SimulationActionKind::ChooseVariables(vec![(
                VariableId(0),
                GameInt::new(3),
            )])),
            step(SimulationActionKind::ChooseTargets(vec![
                SemanticTargetGroup {
                    group_id: 1,
                    targets: vec![SimulationTarget::Player(PlayerId(2))],
                    divisions: Vec::new(),
                },
            ])),
            step(SimulationActionKind::PaySource {
                source: AnalysisHandle(1),
                ordinal: 0,
                mana: None,
                accepted: None,
                sacrifice: None,
                counters_removed: None,
            }),
            step(SimulationActionKind::CommitPayment),
        ],
    };
    let pass = SimulationDecision {
        steps: vec![step(SimulationActionKind::Pass)],
    };
    let decisions = BeliefSearchReport {
        action: Some(cast.clone()),
        candidates: vec![
            BeliefActionValue {
                action: cast.clone(),
                score_sum: 300,
                worst: SearchScore::heuristic(100),
                best: SearchScore::heuristic(100),
                proven: false,
            },
            BeliefActionValue {
                action: pass.clone(),
                score_sum: 30,
                worst: SearchScore::heuristic(10),
                best: SearchScore::heuristic(10),
                proven: false,
            },
        ],
        completed_depth: 3,
        samples: 3,
        interrupted: false,
        truncated_actions: false,
        no_progress: false,
        excluded_actions: Vec::new(),
        static_action: None,
        stats: SearchStats::default(),
    };
    let bytes = encode_decision_search_response(5, &decisions);
    let (epoch, decoded) = decode_decision_search_response(&bytes).unwrap();
    assert_eq!(epoch, 5);
    assert_eq!(decoded.action, decisions.action);
    assert_eq!(decoded.candidates, decisions.candidates);
    assert_eq!(encode_decision_search_response(epoch, &decoded), bytes);
    // A reader of the single-action envelope sees each decision's first step.
    let (_, old) = decode_simulation_search_response(&bytes).unwrap();
    assert_eq!(old.action, Some(cast.steps[0].clone()));
    assert_eq!(old.candidates[1].action, pass.steps[0]);
    // A single-action envelope reads as one-step decisions.
    let single = encode_simulation_search_response(2, &report(SimulationActionKind::Pass));
    let (_, decisions) = decode_decision_search_response(&single).unwrap();
    assert_eq!(decisions.action.unwrap().steps.len(), 1);
}

#[test]
fn interrupted_decision_search_retains_an_explicit_static_plan() {
    let (_, mut report) = decode_decision_search_response(&encode_simulation_search_response(
        5,
        &report(SimulationActionKind::Pass),
    ))
    .unwrap();
    let fallback = report.action.take().unwrap();
    report.candidates.clear();
    report.completed_depth = 0;
    report.interrupted = true;
    report.static_action = Some(fallback.clone());
    let bytes = encode_decision_search_response(5, &report);
    let (epoch, decoded) = decode_decision_search_response(&bytes).unwrap();
    assert_eq!(epoch, 5);
    assert_eq!(decoded.static_action, Some(fallback));
    assert_eq!(decoded.action, None);
    assert_eq!(encode_decision_search_response(epoch, &decoded), bytes);
    assert!(
        decode_simulation_search_response(&bytes)
            .unwrap()
            .1
            .action
            .is_none()
    );
    let base = wire::SearchResponse::decode(bytes.as_slice()).unwrap();
    for malformed in 0..5 {
        let mut invalid = base.clone();
        match malformed {
            0 => {
                invalid.completed_depth = 1;
            }
            1 => {
                invalid.interrupted = false;
            }
            2 => {
                invalid.no_progress = true;
            }
            3 => {
                invalid.plan = invalid.static_plan.clone();
            }
            _ => {
                invalid.static_plan.as_mut().unwrap().steps.clear();
            }
        }
        assert!(decode_decision_search_response(&invalid.encode_to_vec()).is_err());
    }
}
