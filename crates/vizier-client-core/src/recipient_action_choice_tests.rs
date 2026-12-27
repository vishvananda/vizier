use super::*;

#[test]
fn maps_single_object_scalar_and_interception_choices() {
    let decision_id = 71;
    let decision_revision = 4;
    let cases = vec![
        (
            Kind::ChooseObject(9),
            Request::ObjectChoice(mtg::ObjectSelectionRequest {
                chosen: Vec::new(),
                candidates: vec![core::ViewHandle { value: 9 }],
            }),
            UiIntent::ChooseObject {
                decision_id,
                decision_revision,
                object: 9,
            },
        ),
        (
            Kind::ChooseTappedState(action::TappedStateAction {
                target: 9,
                tapped: true,
            }),
            Request::TapState(mtg::TapStateSelectionRequest {
                target: Some(core::ViewHandle { value: 9 }),
                options: vec![mtg::TapState::Tapped as i32, mtg::TapState::Untapped as i32],
            }),
            UiIntent::ChooseTappedState {
                decision_id,
                decision_revision,
                tapped: true,
            },
        ),
        (
            Kind::ChooseBasicLandType(mtg::BasicLandType::Forest as i32),
            Request::BasicLandType(mtg::BasicLandTypeSelectionRequest {
                options: [
                    mtg::BasicLandType::Plains,
                    mtg::BasicLandType::Island,
                    mtg::BasicLandType::Swamp,
                    mtg::BasicLandType::Mountain,
                    mtg::BasicLandType::Forest,
                ]
                .map(|v| v as i32)
                .to_vec(),
            }),
            UiIntent::ChooseBasicLandType {
                decision_id,
                decision_revision,
                land_type: mtg::BasicLandType::Forest as i32,
            },
        ),
        (
            Kind::ChooseDamageInterception(2),
            Request::DamageInterception(mtg::DamageInterceptionSelectionRequest {
                options: vec![
                    mtg::DamageInterceptionOption {
                        basis: None,
                        option_id: 2,
                        kind: mtg::DamageInterceptionKind::Prevention as i32,
                        source: None,
                        source_definition: None,
                        prevention_capacity: None,
                        share: None,
                    },
                    mtg::DamageInterceptionOption {
                        basis: None,
                        option_id: 3,
                        kind: mtg::DamageInterceptionKind::Prevention as i32,
                        source: None,
                        source_definition: None,
                        prevention_capacity: None,
                        share: None,
                    },
                ],
                given: Vec::new(),
            }),
            UiIntent::ChooseDamageInterception {
                decision_id,
                decision_revision,
                option_id: 2,
            },
        ),
        (
            Kind::ChooseReplacement(2),
            Request::Replacement(mtg::ReplacementSelectionRequest {
                options: vec![mtg::ReplacementOption {
                    option_id: 2,
                    kind: mtg::ReplacementChoiceKind::SkipDraw as i32,
                    source: None,
                    source_definition: None,
                }],
            }),
            UiIntent::ChooseReplacement {
                decision_id,
                decision_revision,
                option_id: 2,
            },
        ),
    ];
    for (kind, request, intent) in cases {
        same_command(kernel_with(Some(request), vec![]), kind, intent);
    }
}

#[test]
fn maps_typed_mana_ability_and_outside_definition_without_display_lookup() {
    let source = mtg::ManaSourceOffer {
        offer_id: Some(mtg::ManaSourceOfferId { value: 91 }),
        source: Some(core::ViewHandle { value: 9 }),
        ability_ordinal: 2,
        mana_kind: Some(mtg::ManaKind::Green as i32),
        ability: "unrelated label".into(),
        output: "{G}".into(),
        ..mtg::ManaSourceOffer::default()
    };
    same_command(
        kernel_with(
            Some(Request::ManaAbility(mtg::ManaAbilitySelectionRequest {
                sources: vec![source],
            })),
            vec![],
        ),
        Kind::ChooseManaAbility(action::ManaAction {
            source: 9,
            ordinal: 2,
            mana: Some(mtg::ManaKind::Green as i32),
            mana_combination: None,
            triggered_mana: None,
            sacrifice: None,
            counters_removed: None,
        }),
        UiIntent::ChooseManaAbility {
            decision_id: 71,
            decision_revision: 4,
            offer_id: 91,
        },
    );
    let request = Request::Component(mtg::ComponentSelectionRequest {
        candidates: [19, 20, 19]
            .into_iter()
            .enumerate()
            .map(|(index, definition)| mtg::OutsideGameCardCandidate {
                component: None,
                definition: Some(mtg::CardDefinitionId { value: definition }),
                choice_id: u32::try_from(index + 1).unwrap(),
            })
            .collect(),
    });
    same_command(
        kernel_with(Some(request.clone()), vec![]),
        Kind::ChooseComponentDefinition(19),
        UiIntent::ChooseComponent {
            decision_id: 71,
            decision_revision: 4,
            component: 1,
        },
    );
    let mut kernel = kernel_with(Some(request), vec![]);
    assert_eq!(
        kernel
            .model()
            .decision
            .as_ref()
            .unwrap()
            .component_candidates
            .iter()
            .map(|c| c.component)
            .collect::<Vec<_>>(),
        vec![1, 2, 3]
    );
    rejects(&mut kernel, 2, &bytes(Kind::ChooseComponentDefinition(21)));
}

#[test]
fn maps_boolean_and_scalar_choices_with_the_deployed_encoding() {
    for value in [false, true] {
        let id = if value {
            vizier_protocol::BOOLEAN_TRUE_CARD_NAME
        } else {
            vizier_protocol::BOOLEAN_FALSE_CARD_NAME
        };
        let scalar = mtg::DecisionValue {
            kind: Some(mtg::decision_value::Kind::CardName(mtg::CardNameId {
                value: id,
            })),
        };
        let request = Request::ValueChoice(mtg::ValueSelectionRequest {
            candidates: vec![scalar],
            labels: vec!["Don't parse me".into()],
        });
        let expected = UiIntent::ChooseValue {
            decision_id: 71,
            decision_revision: 4,
            domain: "card_name".into(),
            value: id,
        };
        same_command(
            kernel_with(Some(request.clone()), vec![]),
            Kind::ChooseBoolean(value),
            expected.clone(),
        );
        same_command(
            kernel_with(Some(request), vec![]),
            Kind::ChooseScalar(scalar),
            expected,
        );
    }
    let scalar = mtg::DecisionValue {
        kind: Some(mtg::decision_value::Kind::Color(mtg::Color::Green as i32)),
    };
    same_command(
        kernel_with(
            Some(Request::ValueChoice(mtg::ValueSelectionRequest {
                candidates: vec![scalar],
                labels: vec!["Display label".into()],
            })),
            vec![],
        ),
        Kind::ChooseScalar(scalar),
        UiIntent::ChooseValue {
            decision_id: 71,
            decision_revision: 4,
            domain: "color".into(),
            value: mtg::Color::Green as u32,
        },
    );
}

#[test]
fn maps_text_substitution_by_typed_domain_and_bound_target() {
    let request = Request::TextWordSubstitution(mtg::TextWordSubstitutionRequest {
        target: Some(core::ViewHandle { value: 9 }),
        domain: mtg::TextWordDomain::Color as i32,
        color_options: [
            mtg::Color::White,
            mtg::Color::Blue,
            mtg::Color::Black,
            mtg::Color::Red,
            mtg::Color::Green,
        ]
        .map(|v| v as i32)
        .to_vec(),
        basic_land_type_options: vec![],
    });
    let action = action::TextWordAction {
        target: 9,
        substitution: Some(mtg::TextWordSubstitution {
            kind: Some(mtg::text_word_substitution::Kind::Color(
                mtg::ColorSubstitution {
                    from: mtg::Color::Red as i32,
                    to: mtg::Color::Green as i32,
                },
            )),
        }),
    };
    same_command(
        kernel_with(Some(request.clone()), vec![]),
        Kind::ChooseTextWord(action),
        UiIntent::ChooseTextWordSubstitution {
            decision_id: 71,
            decision_revision: 4,
            domain: mtg::TextWordDomain::Color as i32,
            from: mtg::Color::Red as i32,
            to: mtg::Color::Green as i32,
        },
    );
    let mut kernel = kernel_with(Some(request), vec![]);
    let mut wrong = action;
    wrong.target = 11;
    rejects(&mut kernel, 2, &bytes(Kind::ChooseTextWord(wrong)));
}

#[test]
fn maps_ordered_groups_targets_variables_and_modes() {
    let decision_id = 71;
    let decision_revision = 4;
    let request = grouped_target_request().request.unwrap();
    let groups = vec![
        TargetGroupInput {
            group_id: 3,
            targets: vec![TargetInput::Player(2), TargetInput::Player(1)],
            divisions: vec![],
        },
        TargetGroupInput {
            group_id: 8,
            targets: vec![TargetInput::Player(1)],
            divisions: vec![],
        },
    ];
    same_command(
        kernel_with(Some(request), vec![]),
        Kind::ChooseTargets(action::TargetGroupsAction {
            groups: groups
                .iter()
                .map(|g| action::TargetGroupSelection {
                    group: g.group_id,
                    targets: g
                        .targets
                        .iter()
                        .map(|t| {
                            let TargetInput::Player(player) = t else {
                                panic!()
                            };
                            action::SimulationTarget {
                                kind: Some(action::simulation_target::Kind::Player(*player)),
                            }
                        })
                        .collect(),
                    divisions: g.divisions.clone(),
                })
                .collect(),
        }),
        UiIntent::ChooseTargets {
            decision_id,
            decision_revision,
            groups,
        },
    );
    same_command(
        kernel_with(variable_request().request, vec![]),
        Kind::ChooseVariables(action::VariablesAction {
            variables: vec![action::VariableAssignment {
                variable: 0,
                value: 3,
            }],
        }),
        UiIntent::ChooseVariables {
            decision_id,
            decision_revision,
            variables: vec![VariableInput {
                variable: 0,
                value: 3,
            }],
        },
    );
    let request = Request::Modes(mtg::ModeSelectionRequest {
        allow_repetition: false,
        budget: None,
        weights: vec![],
        minimum: 1,
        maximum: 1,
        modes: vec![1, 2],
        labels: vec![],
    });
    same_command(
        kernel_with(Some(request), vec![]),
        Kind::ChooseModes(action::ModesAction { modes: vec![2] }),
        UiIntent::ChooseModes {
            decision_id,
            decision_revision,
            modes: vec![2],
        },
    );
    let request = Request::ObjectGroup(mtg::ObjectGroupSelectionRequest {
        kind: mtg::ObjectGroupChoiceKind::OpeningHandBottom as i32,
        minimum: 2,
        maximum: 2,
        ordered: true,
        candidates: [9, 11].map(|value| core::ViewHandle { value }).to_vec(),
        ..mtg::ObjectGroupSelectionRequest::default()
    });
    same_command(
        kernel_with(Some(request), vec![]),
        Kind::SelectCards(action::CardHandles { cards: vec![11, 9] }),
        UiIntent::ChooseObjectGroup {
            decision_id,
            decision_revision,
            objects: vec![11, 9],
        },
    );
}

/// A budget of five: two plus three is at the limit, three plus three is over
/// it (rule 700.2i).
#[test]
fn mode_weights_stay_within_the_budget() {
    let request = Request::Modes(mtg::ModeSelectionRequest {
        allow_repetition: true,
        budget: Some(5),
        weights: vec![2, 3],
        minimum: 0,
        maximum: 5,
        modes: vec![1, 2],
        labels: vec![],
    });
    let chosen = |modes: Vec<u32>| Kind::ChooseModes(action::ModesAction { modes });
    same_command(
        kernel_with(Some(request.clone()), vec![]),
        chosen(vec![1, 2]),
        UiIntent::ChooseModes {
            decision_id: 71,
            decision_revision: 4,
            modes: vec![1, 2],
        },
    );
    rejects(
        &mut kernel_with(Some(request), vec![]),
        2,
        &bytes(chosen(vec![2, 2])),
    );
}

#[test]
fn target_divisions_survive_recipient_action_binding() {
    let mut request = grouped_target_request().request.unwrap();
    let Request::Targets(groups) = &mut request else {
        panic!("target request")
    };
    groups.groups.truncate(1);
    groups.groups[0].division_total = Some(5);
    let action = action::TargetGroupsAction {
        groups: vec![action::TargetGroupSelection {
            group: 3,
            targets: [2, 1]
                .map(|value| action::SimulationTarget {
                    kind: Some(action::simulation_target::Kind::Player(value)),
                })
                .to_vec(),
            divisions: vec![2, 3],
        }],
    };
    same_command(
        kernel_with(Some(request.clone()), vec![]),
        Kind::ChooseTargets(action.clone()),
        UiIntent::ChooseTargets {
            decision_id: 71,
            decision_revision: 4,
            groups: vec![TargetGroupInput {
                group_id: 3,
                targets: vec![TargetInput::Player(2), TargetInput::Player(1)],
                divisions: vec![2, 3],
            }],
        },
    );
    for divisions in [vec![], vec![5], vec![0, 5], vec![2, 2]] {
        let mut invalid = action.clone();
        invalid.groups[0].divisions = divisions;
        rejects(
            &mut kernel_with(Some(request.clone()), vec![]),
            2,
            &bytes(Kind::ChooseTargets(invalid)),
        );
    }
}

#[test]
fn maps_trigger_order_discard_placement_and_single_target() {
    let decision_id = 71;
    let decision_revision = 4;
    let request = Request::TriggerOrder(mtg::TriggerOrderRequest {
        candidates: [1, 2]
            .map(|option_id| mtg::TriggerOrderCandidate {
                option_id,
                source: None,
                ability: Some(mtg::AbilityDefinitionId { value: 1 }),
                rules_text: vec![],
                rules_text_complete: false,
            })
            .to_vec(),
    });
    same_command(
        kernel_with(Some(request), vec![]),
        Kind::OrderTriggers(action::TriggerOrderAction { order: vec![2, 1] }),
        UiIntent::ChooseTriggerOrder {
            decision_id,
            decision_revision,
            order: vec![2, 1],
        },
    );
    let request = Request::DiscardPlacement(mtg::DiscardPlacementSelectionRequest {
        cards: [9, 11].map(|value| core::ViewHandle { value }).to_vec(),
    });
    same_command(
        kernel_with(Some(request), vec![]),
        Kind::ChooseDiscardPlacement(action::CardHandles { cards: vec![11] }),
        UiIntent::ChooseDiscardPlacement {
            decision_id,
            decision_revision,
            library_top: vec![11],
        },
    );
    let mut request = grouped_target_request().request.unwrap();
    let Request::Targets(r) = &mut request else {
        panic!()
    };
    r.groups.truncate(1);
    same_command(
        kernel_with(Some(request), vec![]),
        Kind::ChooseTarget(action::SimulationTarget {
            kind: Some(action::simulation_target::Kind::Player(2)),
        }),
        UiIntent::ChooseTargets {
            decision_id,
            decision_revision,
            groups: vec![TargetGroupInput {
                group_id: 3,
                targets: vec![TargetInput::Player(2)],
                divisions: vec![],
            }],
        },
    );
}

#[test]
fn cancellations_use_the_public_abort_form_and_wrong_prompts_refuse() {
    let request = payment_request(71).request;
    same_command(
        kernel_with(request.clone(), vec![]),
        Kind::CancelPayment(action::EmptyAction {}),
        UiIntent::CancelDecision {
            decision_id: 71,
            decision_revision: 4,
        },
    );
    let mut kernel = kernel_with(request, vec![]);
    for kind in [
        Kind::CancelTarget(action::EmptyAction {}),
        Kind::ChooseObject(9),
        Kind::Pass(action::EmptyAction {}),
    ] {
        rejects(&mut kernel, 2, &bytes(kind));
    }
    let mut view = view();
    view.client.as_mut().unwrap().decision = Some(payment_request(71));
    view.client
        .as_mut()
        .unwrap()
        .decision
        .as_mut()
        .unwrap()
        .cancelable = false;
    view.decision_parent = Some(core::ClientCommandId { value: 100 });
    kernel.ingest_server_frame(&frame(3, &view)).unwrap();
    rejects(
        &mut kernel,
        3,
        &bytes(Kind::CancelChoice(action::EmptyAction {})),
    );
}

#[test]
fn binds_proliferate_subsets_to_the_current_mixed_prompt() {
    let request = Request::Proliferate(mtg::ProliferateSelectionRequest {
        permanents: vec![core::ViewHandle { value: 9 }],
        players: vec![core::PlayerId { value: 2 }],
    });
    for (objects, players) in [(vec![], vec![]), (vec![9], vec![2])] {
        same_command(
            kernel_with(Some(request.clone()), vec![]),
            Kind::ChooseProliferate(action::ProliferateAction {
                objects: objects.clone(),
                players: players.clone(),
            }),
            UiIntent::ChooseProliferate {
                decision_id: 71,
                decision_revision: 4,
                objects,
                players,
            },
        );
    }
    let mut kernel = kernel_with(Some(request), vec![]);
    for (objects, players) in [
        (vec![11], vec![]),
        (vec![], vec![1]),
        (vec![9, 9], vec![]),
        (vec![], vec![2, 2]),
    ] {
        rejects(
            &mut kernel,
            2,
            &bytes(Kind::ChooseProliferate(action::ProliferateAction {
                objects,
                players,
            })),
        );
    }
    rejects(
        &mut kernel,
        1,
        &bytes(Kind::ChooseProliferate(action::ProliferateAction {
            objects: vec![9],
            players: vec![2],
        })),
    );
}
