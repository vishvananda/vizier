use super::*;

#[test]
fn entry_value_mode_labels_cover_unique_opaque_options() {
    let mut request = mtg::ModeSelectionRequest {
        allow_repetition: false,
        budget: None,
        weights: vec![],
        minimum: 1,
        maximum: 1,
        modes: vec![1, 2],
        labels: vec![],
    };
    validate_mode_request(&request).expect("unlabeled existing modes");
    request.labels = vec![
        mtg::ModeOptionLabel {
            mode: 2,
            label: "Blue".to_owned(),
        },
        mtg::ModeOptionLabel {
            mode: 1,
            label: "White".to_owned(),
        },
    ];
    validate_mode_request(&request).expect("labels key by ID, not position");
    for invalid in [
        vec![request.labels[0].clone()],
        vec![request.labels[0].clone(), request.labels[0].clone()],
        vec![
            request.labels[0].clone(),
            mtg::ModeOptionLabel {
                mode: 3,
                label: "Green".to_owned(),
            },
        ],
        vec![
            request.labels[0].clone(),
            mtg::ModeOptionLabel {
                mode: 1,
                label: String::new(),
            },
        ],
        vec![
            request.labels[0].clone(),
            mtg::ModeOptionLabel {
                mode: 1,
                label: "x".repeat(4097),
            },
        ],
    ] {
        let mut bad = request.clone();
        bad.labels = invalid;
        assert!(validate_mode_request(&bad).is_err());
    }
    request.modes[0] = 2;
    assert!(validate_mode_request(&request).is_err());
}

/// "Choose up to" lets no mode be chosen (rule 700.2), and a budget has one
/// weight for each mode.
#[test]
fn mode_requests_accept_a_minimum_of_none() {
    let request = mtg::ModeSelectionRequest {
        allow_repetition: false,
        budget: None,
        weights: vec![],
        minimum: 0,
        maximum: 1,
        modes: vec![1, 2],
        labels: vec![],
    };
    validate_mode_request(&request).expect("choose up to one");
    let empty = mtg::ModeSelectionRequest {
        maximum: 0,
        ..request.clone()
    };
    assert!(validate_mode_request(&empty).is_err());
    let budget = mtg::ModeSelectionRequest {
        allow_repetition: true,
        budget: Some(5),
        weights: vec![2, 3],
        maximum: 5,
        ..request.clone()
    };
    validate_mode_request(&budget).expect("weights under a budget");
    for (total, weights) in [
        (Some(5), vec![2]),
        (Some(5), vec![2, 0]),
        (None, vec![2, 3]),
    ] {
        let bad = mtg::ModeSelectionRequest {
            budget: total,
            weights,
            ..budget.clone()
        };
        assert!(validate_mode_request(&bad).is_err());
    }
}

#[test]
fn object_cost_choices_validate_bounded_public_candidates() {
    let mut request = mtg::ObjectGroupSelectionRequest {
        kind: mtg::ObjectGroupChoiceKind::CostPayment as i32,
        minimum: 0,
        maximum: 1_025,
        ordered: false,
        candidates: (1..=1_025)
            .map(|value| core::ViewHandle { value })
            .collect(),
        prior_selections: Vec::new(),
        mulligan_again_available: None,
    };
    validate_object_group_request(&request).expect("object payment exceeds old fixture bound");
    request.maximum = 1_026;
    assert!(validate_object_group_request(&request).is_err());
    request.maximum = 1_025;
    request.kind = 99;
    assert!(validate_object_group_request(&request).is_err());
    request.kind = mtg::ObjectGroupChoiceKind::CoordinatedLandSelection as i32;
    validate_object_group_request(&request).expect("coordinated land-selection public choice kind");
    request.kind = mtg::ObjectGroupChoiceKind::CostPayment as i32;
    request.candidates[1] = request.candidates[0];
    assert!(validate_object_group_request(&request).is_err());
}

#[test]
fn full_playtest_library_fits_zone_and_search_projection() {
    use prost::Message;

    let mut view = snapshot();
    let client = view.client.as_mut().unwrap();
    let count = 9_000;
    let owner = core::PlayerId { value: 1 };
    let handles: Vec<_> = (1..=u64::from(count))
        .map(|value| core::ViewHandle { value })
        .collect();
    client.players[0].library_size = count;
    client.zones.push(mtg::VisibleZone {
        owner: Some(owner),
        kind: mtg::VisibleZoneKind::Library as i32,
        count,
        cards: handles
            .iter()
            .map(|handle| mtg::VisibleCard {
                handle: Some(*handle),
                definition: Some(mtg::CardDefinitionId { value: 1 }),
                owner: Some(owner),
                ..Default::default()
            })
            .collect(),
    });
    client.decision = Some(mtg::TypedDecision {
        decision: Some(core::DecisionId { value: 1 }),
        decision_revision: 7,
        subject: Some(owner),
        authority: Some(owner),
        prompt: "Search your library".into(),
        request: Some(mtg::typed_decision::Request::ObjectGroup(
            mtg::ObjectGroupSelectionRequest {
                kind: mtg::ObjectGroupChoiceKind::LibrarySelection as i32,
                maximum: 1,
                candidates: handles.clone(),
                ..Default::default()
            },
        )),
        ..Default::default()
    });
    validate_snapshot(&view).expect("full-library search projection");
    assert!(view.encoded_len() < crate::MAXIMUM_SERVER_FRAME_BYTES);

    let decision = view.client.as_mut().unwrap().decision.as_mut().unwrap();
    decision.request = Some(mtg::typed_decision::Request::ObjectChoice(
        mtg::ObjectSelectionRequest {
            candidates: handles,
            chosen: Vec::new(),
        },
    ));
    validate_snapshot(&view).expect("full-library object choice projection");
}

#[test]
fn mulligan_action_is_valid_and_prior_projection_schema_is_rejected() {
    let command = mtg::MagicCommand {
        kind: Some(mtg::magic_command::Kind::Mulligan(mtg::ClientEmpty {})),
    };
    validate_command(&command).expect("mulligan action");
    let mut prior = snapshot();
    prior.schema_version = MTG_SCHEMA_VERSION - 1;
    assert_error(
        &prior,
        FrameErrorKind::UnsupportedVersion,
        "snapshot.schema_version",
    );
}

#[test]
fn mulligan_shortcut_metadata_only_belongs_to_opening_hand_choices() {
    let mut request = mtg::ObjectGroupSelectionRequest {
        kind: mtg::ObjectGroupChoiceKind::OpeningHandBottom as i32,
        minimum: 1,
        maximum: 1,
        ordered: true,
        candidates: vec![core::ViewHandle { value: 1 }],
        mulligan_again_available: Some(false),
        ..Default::default()
    };
    validate_object_group_request(&request).unwrap();
    request.mulligan_again_available = Some(true);
    validate_object_group_request(&request).unwrap();
    request.kind = mtg::ObjectGroupChoiceKind::CostPayment as i32;
    assert!(validate_object_group_request(&request).is_err());
    request.mulligan_again_available = None;
    validate_object_group_request(&request).unwrap();
}

#[test]
fn stack_source_metadata_is_optional_and_rejects_unknown_handles_or_kinds() {
    let mut valid = snapshot();
    let client = valid.client.as_mut().expect("client");
    client.stack.push(mtg::VisibleStackObject {
        handle: Some(core::ViewHandle { value: 42 }),
        owner: Some(core::PlayerId { value: 1 }),
        controller: Some(core::PlayerId { value: 1 }),
        ..mtg::VisibleStackObject::default()
    });
    validate_snapshot(&valid).expect("historical ability without presentation");
    let ability = &mut valid.client.as_mut().expect("client").stack[0];
    ability.object_kind = Some(mtg::StackObjectKind::StackObjectActivatedAbility as i32);
    ability.source_definition = Some(mtg::CardDefinitionId { value: 7 });
    validate_snapshot(&valid).expect("last-known source without a live handle");
    valid.client.as_mut().expect("client").stack[0].source = Some(core::ViewHandle { value: 99 });
    assert!(validate_snapshot(&valid).is_err(), "unbound source handle");
    let ability = &mut valid.client.as_mut().expect("client").stack[0];
    ability.source = None;
    ability.object_kind = Some(99);
    assert_error(&valid, FrameErrorKind::UnknownEnum, "stack.object_kind");
    valid.client.as_mut().expect("client").stack[0].object_kind = Some(0);
    assert_error(&valid, FrameErrorKind::UnknownEnum, "stack.object_kind");
    valid.client.as_mut().expect("client").stack[0].object_kind =
        Some(mtg::StackObjectKind::StackObjectSpell as i32);
    assert_error(&valid, FrameErrorKind::InvalidShape, "stack.source");
}

#[test]
fn complete_snapshot_validation_rejects_nested_corruption() {
    let valid = snapshot();
    validate_snapshot(&valid).expect("valid snapshot");

    let mut missing_turn = valid.clone();
    missing_turn.client.as_mut().expect("client").turn = None;
    assert_error(&missing_turn, FrameErrorKind::MissingField, "client.turn");
    let mut unknown_phase = valid.clone();
    unknown_phase
        .client
        .as_mut()
        .and_then(|client| client.turn.as_mut())
        .expect("turn")
        .phase = 99;
    assert_error(&unknown_phase, FrameErrorKind::UnknownEnum, "phase");
    let mut duplicate_player = valid.clone();
    let duplicate = duplicate_player.client.as_ref().expect("client").players[0].clone();
    duplicate_player
        .client
        .as_mut()
        .expect("client")
        .players
        .push(duplicate);
    assert_error(&duplicate_player, FrameErrorKind::DuplicateKey, "player.id");
    let mut stale_offer = valid.clone();
    let client = stale_offer.client.as_mut().expect("client");
    client.priority = Some(mtg::VisiblePriorityContext {
        grant_id: Some(mtg::PriorityGrantId { value: 4 }),
        holder: Some(core::PlayerId { value: 1 }),
        cause: mtg::PriorityGrantCause::TurnBoundary as i32,
        stack_size: 0,
        has_useful_actions: false,
    });
    client.actions.push(mtg::ActionOffer {
        preview: None,
        offer_id: Some(mtg::ActionOfferId { value: 1 }),
        kind: mtg::VisibleActionKind::PassPriority as i32,
        source: None,
        ability_ordinal: None,
        ability_definition: None,
        mana_kind: None,
        mana_combination: None,
        triggered_mana_options: Vec::new(),
        effect_handle: None,
        label: "Pass priority".to_owned(),
        object_candidates: Vec::new(),
        player_candidates: Vec::new(),
        banding_candidates: Vec::new(),
        auto_payment_sources: Vec::new(),
        damage_defaults: Vec::new(),
        priority_grant_id: Some(mtg::PriorityGrantId { value: 3 }),
        expiry_revision: Some(core::StateRevision { value: 7 }),
    });
    assert_error(
        &stale_offer,
        FrameErrorKind::StaleCursor,
        "action.priority_grant",
    );
}

#[test]
fn face_down_permanent_may_hide_its_definition() {
    let mut valid = snapshot();
    let client = valid.client.as_mut().expect("client");
    client.battlefield.push(mtg::VisiblePermanent {
        lineage: 11,
        handle: Some(core::ViewHandle { value: 11 }),
        definition: None,
        token_definition: None,
        owner: Some(core::PlayerId { value: 1 }),
        controller: Some(core::PlayerId { value: 1 }),
        power: Some(2),
        toughness: Some(2),
        face_down: true,
        ..mtg::VisiblePermanent::default()
    });
    client.permanent_details.push(mtg::VisiblePermanentDetail {
        handle: Some(core::ViewHandle { value: 11 }),
        ..mtg::VisiblePermanentDetail::default()
    });

    validate_snapshot(&valid).expect("opaque face-down permanent");

    let detail = &mut valid.client.as_mut().expect("client").permanent_details[0];
    detail.protection_color_bits = Some(32);
    assert_error(
        &valid,
        FrameErrorKind::InvalidShape,
        "permanent_detail.protection_color_bits",
    );
    valid.client.as_mut().expect("client").permanent_details[0].protection_color_bits = Some(0);
    validate_snapshot(&valid).expect("computed empty protection set");

    valid.client.as_mut().expect("client").battlefield[0].face_down = false;
    assert_error(
        &valid,
        FrameErrorKind::InvalidPermanent,
        "permanent.definition",
    );
}

#[test]
fn permanent_rules_text_requires_typed_nonempty_bounded_tokens() {
    let mut valid = snapshot();
    let client = valid.client.as_mut().expect("client");
    client.battlefield.push(mtg::VisiblePermanent {
        lineage: 11,
        handle: Some(core::ViewHandle { value: 11 }),
        definition: Some(mtg::CardDefinitionId { value: 1 }),
        owner: Some(core::PlayerId { value: 1 }),
        controller: Some(core::PlayerId { value: 1 }),
        power: Some(1),
        toughness: Some(1),
        ..mtg::VisiblePermanent::default()
    });
    client.permanent_details.push(mtg::VisiblePermanentDetail {
        handle: Some(core::ViewHandle { value: 11 }),
        rules_text: vec![mtg::VisibleRulesTextBlock {
            tokens: vec![mtg::VisibleRulesTextToken {
                kind: mtg::VisibleRulesTextTokenKind::Keyword as i32,
                text: "Flying".to_owned(),
            }],
            provenance: mtg::VisibleRulesTextProvenance::Printed as i32,
            ability: None,
        }],
        rules_text_complete: true,
        ..mtg::VisiblePermanentDetail::default()
    });
    validate_snapshot(&valid).expect("typed rules text");

    valid.client.as_mut().expect("client").permanent_details[0].rules_text[0].tokens[0].kind =
        mtg::VisibleRulesTextTokenKind::Unspecified as i32;
    assert_error(&valid, FrameErrorKind::UnknownEnum, "rules_text_token.kind");
}

#[test]
fn concede_command_needs_no_priority_or_object_handle() {
    let command = mtg::MagicCommand {
        kind: Some(mtg::magic_command::Kind::Concede(mtg::ClientEmpty {})),
    };
    validate_command(&command).expect("valid concede command");
}

#[test]
fn command_and_decision_shapes_are_validated_completely() {
    super::attack_defenders::tests::overrides_require_declared_unique_attackers_and_known_defenders(
    );

    let back_face = mtg::MagicCommand {
        kind: Some(mtg::magic_command::Kind::PlayBackFace(mtg::ObjectCommand {
            object: Some(core::ViewHandle { value: 1 }),
        })),
    };
    validate_command(&back_face).expect("back-face play has a viewer handle");
    let command = mtg::MagicCommand {
        kind: Some(mtg::magic_command::Kind::CastSpell(mtg::ObjectCommand {
            object: None,
        })),
    };
    assert_eq!(
        validate_command(&command).expect_err("missing handle").kind,
        FrameErrorKind::MissingField
    );

    let mana = mtg::MagicCommand {
        kind: Some(mtg::magic_command::Kind::ActivateManaAbility(
            mtg::ManaAbilityCommand {
                source: Some(core::ViewHandle { value: 1 }),
                ability_ordinal: 0,
                mana_kind: Some(99),
                mana_combination: None,
                triggered_mana: None,
            },
        )),
    };
    assert_eq!(
        validate_command(&mana).expect_err("unknown mana kind").kind,
        FrameErrorKind::UnknownEnum
    );

    let payment = mtg::ManaPaymentDecision {
        floating_assignments: Vec::new(),
        triggered_mana: Vec::new(),
        assist_player: None,
        assist_amount: None,
        phyrexian_life: 0,
        decision: Some(core::DecisionId { value: 1 }),
        decision_revision: 2,
        choice: mtg::PaymentChoiceKind::Cancel as i32,
        payment_offer_ids: vec![mtg::ManaSourceOfferId { value: 3 }],
        counter_payments: Vec::new(),
        prospective_sources: Vec::new(),
    };
    assert_eq!(
        validate_payment_answer(&payment)
            .expect_err("extraneous offer")
            .kind,
        FrameErrorKind::InvalidShape
    );

    // A payment is made whole; a part of one is refused.
    let sacrifice = mtg::ManaPaymentDecision {
        choice: mtg::PaymentChoiceKind::Sacrifice as i32,
        ..payment.clone()
    };
    assert_eq!(
        validate_payment_answer(&sacrifice)
            .expect_err("a part of a payment")
            .kind,
        FrameErrorKind::InvalidShape
    );
    let pay = mtg::ManaPaymentDecision {
        choice: mtg::PaymentChoiceKind::Pay as i32,
        ..payment
    };
    validate_payment_answer(&pay).expect("a whole payment");
    let draft = mtg::ProspectiveManaSourcePick {
        source_index: 1,
        activation: Some(mtg::ManaAbilityCommand {
            source: Some(core::ViewHandle { value: 7 }),
            ability_ordinal: 0,
            mana_kind: None,
            mana_combination: None,
            triggered_mana: None,
        }),
    };
    let prospective = mtg::ManaPaymentDecision {
        prospective_sources: vec![draft.clone()],
        ..pay.clone()
    };
    validate_payment_answer(&prospective).expect("a prospective source follows an issued source");
    let invalid = mtg::ManaPaymentDecision {
        prospective_sources: vec![draft.clone(), draft],
        ..prospective
    };
    assert_eq!(
        validate_payment_answer(&invalid)
            .expect_err("two sources cannot claim the same position")
            .kind,
        FrameErrorKind::InvalidShape,
    );
    let repeated = mtg::ManaPaymentDecision {
        payment_offer_ids: vec![
            mtg::ManaSourceOfferId { value: 3 },
            mtg::ManaSourceOfferId { value: 3 },
        ],
        ..pay
    };
    validate_payment_answer(&repeated).expect("a repeatable effect can pay twice");
    let repeated_auto = mtg::ManaPaymentDecision {
        choice: mtg::PaymentChoiceKind::AutoPay as i32,
        ..repeated
    };
    assert_eq!(
        validate_payment_answer(&repeated_auto)
            .expect_err("a sacrifice cannot be chosen twice")
            .kind,
        FrameErrorKind::InvalidShape,
    );

    let targets = mtg::TargetSelectionDecision {
        decision: Some(core::DecisionId { value: 1 }),
        decision_revision: 2,
        groups: vec![mtg::TargetGroupSelection {
            group_id: Some(mtg::TargetGroupId { value: 1 }),
            targets: vec![mtg::ViewerTarget {
                kind: Some(mtg::viewer_target::Kind::Player(core::PlayerId {
                    value: 1,
                })),
            }],
            divisions: vec![1, 2],
        }],
    };
    assert_eq!(
        validate_target_answer(&targets)
            .expect_err("division mismatch")
            .kind,
        FrameErrorKind::InvalidShape
    );

    let variables = mtg::VariableSelectionDecision {
        decision: Some(core::DecisionId { value: 1 }),
        decision_revision: 2,
        variables: vec![
            mtg::VariableSelection {
                variable: Some(mtg::VariableId { value: 0 }),
                value: 1,
            },
            mtg::VariableSelection {
                variable: Some(mtg::VariableId { value: 0 }),
                value: 2,
            },
        ],
    };
    assert_eq!(
        validate_variable_answer(&variables)
            .expect_err("duplicate variable")
            .kind,
        FrameErrorKind::DuplicateKey
    );

    let cancellation = mtg::DecisionCancellation {
        decision: Some(core::DecisionId { value: 1 }),
        decision_revision: 0,
    };
    assert_eq!(
        validate_cancellation(&cancellation)
            .expect_err("zero revision")
            .kind,
        FrameErrorKind::InvalidId
    );

    let damage_interception = mtg::DamageInterceptionSelectionDecision {
        decision: Some(core::DecisionId { value: 1 }),
        decision_revision: 2,
        option_id: 0,
    };
    assert_eq!(
        validate_damage_interception_answer(&damage_interception)
            .expect_err("zero option")
            .kind,
        FrameErrorKind::InvalidId
    );

    let object_choice = mtg::ObjectSelectionDecision {
        decision: Some(core::DecisionId { value: 1 }),
        decision_revision: 2,
        object: None,
    };
    assert_eq!(
        validate_object_answer(&object_choice)
            .expect_err("missing object handle")
            .kind,
        FrameErrorKind::MissingField
    );
}

#[test]
fn payment_request_validates_sacrifice_offers_in_the_shared_offer_namespace() {
    let source_id = mtg::ManaSourceOfferId { value: 7 };
    let request = mtg::ManaPaymentRequest {
        assist_players: Vec::new(),
        assist_maximum: None,
        alternative_life_cost: None,
        allow_standalone_mana_activation: false,
        phyrexian_life_available: 0,
        teamwork_available: 0,
        kicker_available: false,
        second_kicker_available: false,
        replicate_available: Vec::new(),
        bargain_available: 0,
        buyback_available: false,
        remaining: Vec::new(),
        sources: vec![mtg::ManaSourceOffer {
            offer_id: Some(source_id),
            source: Some(core::ViewHandle { value: 11 }),
            ability: "Activate mana ability".to_owned(),
            output: "Add black".to_owned(),
            ..mtg::ManaSourceOffer::default()
        }],
        auto_pay_available: false,
        sacrifices: vec![mtg::SacrificeOffer {
            offer_id: Some(source_id),
            object: Some(core::ViewHandle { value: 12 }),
            label: "Sacrifice creature".to_owned(),
            counter: None,
        }],
        suggested_sources: Vec::new(),
        floating: Vec::new(),
    };

    assert_eq!(
        validate_payment_request(&request)
            .expect_err("duplicate offer ID")
            .kind,
        FrameErrorKind::DuplicateKey
    );
}

#[test]
fn payment_request_accepts_a_costed_source_without_an_object_handle() {
    let request = mtg::ManaPaymentRequest {
        phyrexian_life_available: 0,
        teamwork_available: 0,
        kicker_available: false,
        second_kicker_available: false,
        replicate_available: Vec::new(),
        bargain_available: 0,
        buyback_available: false,
        sources: vec![mtg::ManaSourceOffer {
            offer_id: Some(mtg::ManaSourceOfferId { value: 7 }),
            source: None,
            ability: "Channel".to_owned(),
            output: "{C}".to_owned(),
            cost: "Pay 1 life".to_owned(),
            mana_kind: Some(mtg::ManaKind::Colorless as i32),
            ..mtg::ManaSourceOffer::default()
        }],
        ..mtg::ManaPaymentRequest::default()
    };

    validate_payment_request(&request).expect("effect-backed mana source");
}

#[test]
fn object_choice_request_requires_unique_known_candidates() {
    let mut valid = snapshot();
    let client = valid.client.as_mut().expect("client");
    client.battlefield.push(mtg::VisiblePermanent {
        lineage: 11,
        handle: Some(core::ViewHandle { value: 11 }),
        definition: Some(mtg::CardDefinitionId { value: 1 }),
        owner: Some(core::PlayerId { value: 1 }),
        controller: Some(core::PlayerId { value: 1 }),
        tapped: false,
        damage: 0,
        power: Some(1),
        toughness: Some(1),
        token_definition: None,
        face_down: false,
        colors: Vec::new(),
        printing_id: None,
        finish_id: None,
    });
    client.permanent_details.push(mtg::VisiblePermanentDetail {
        handle: Some(core::ViewHandle { value: 11 }),
        counters: Vec::new(),
        phased_out: false,
        attachments: Vec::new(),
        ..mtg::VisiblePermanentDetail::default()
    });
    client.decision = Some(mtg::TypedDecision {
        decision: Some(core::DecisionId { value: 1 }),
        decision_revision: 2,
        subject: Some(core::PlayerId { value: 1 }),
        authority: Some(core::PlayerId { value: 1 }),
        cancelable: false,
        prompt: "Choose a creature to sacrifice".to_owned(),
        request: Some(mtg::typed_decision::Request::ObjectChoice(
            mtg::ObjectSelectionRequest {
                chosen: Vec::new(),
                candidates: vec![core::ViewHandle { value: 11 }],
            },
        )),
    });
    validate_snapshot(&valid).expect("valid object choice");
    for chosen in [0, 11, 999] {
        let mut forged = valid.clone();
        let mtg::typed_decision::Request::ObjectChoice(request) = forged
            .client
            .as_mut()
            .unwrap()
            .decision
            .as_mut()
            .unwrap()
            .request
            .as_mut()
            .unwrap()
        else {
            panic!("object choice")
        };
        request.chosen = vec![core::ViewHandle { value: chosen }];
        assert!(
            validate_snapshot(&forged).is_err(),
            "zero, candidate overlap, and unbound earlier answers are refused"
        );
    }

    let mtg::typed_decision::Request::ObjectChoice(request) = valid
        .client
        .as_mut()
        .and_then(|client| client.decision.as_mut())
        .and_then(|decision| decision.request.as_mut())
        .expect("object choice")
    else {
        panic!("object choice request");
    };
    request.candidates.push(core::ViewHandle { value: 11 });
    assert_error(
        &valid,
        FrameErrorKind::DuplicateKey,
        "object_choice.candidates",
    );
}

#[test]
fn projection_objects_require_current_owner() {
    let card = mtg::VisibleCard {
        handle: Some(core::ViewHandle { value: 1 }),
        definition: Some(mtg::CardDefinitionId { value: 1 }),
        owner: Some(core::PlayerId { value: 2 }),
        ..mtg::VisibleCard::default()
    };
    validate_card(&card).expect("owned card");
    let mut missing_card_owner = card;
    missing_card_owner.owner = None;
    let card_error = validate_card(&missing_card_owner).expect_err("missing card owner");
    assert_eq!(
        (card_error.kind, card_error.detail.as_str()),
        (FrameErrorKind::MissingField, "card.owner")
    );

    let permanent = mtg::VisiblePermanent {
        handle: Some(core::ViewHandle { value: 2 }),
        definition: Some(mtg::CardDefinitionId { value: 1 }),
        owner: Some(core::PlayerId { value: 2 }),
        controller: Some(core::PlayerId { value: 1 }),
        ..mtg::VisiblePermanent::default()
    };
    validate_permanent(&permanent).expect("owned permanent");
    let mut missing_permanent_owner = permanent;
    missing_permanent_owner.owner = None;
    let permanent_error =
        validate_permanent(&missing_permanent_owner).expect_err("missing permanent owner");
    assert_eq!(
        (permanent_error.kind, permanent_error.detail.as_str()),
        (FrameErrorKind::MissingField, "permanent.owner")
    );

    let stack = mtg::VisibleStackObject {
        handle: Some(core::ViewHandle { value: 3 }),
        owner: Some(core::PlayerId { value: 2 }),
        controller: Some(core::PlayerId { value: 1 }),
        ..mtg::VisibleStackObject::default()
    };
    validate_stack(&stack).expect("owned stack object");
    let mut missing_stack_owner = stack;
    missing_stack_owner.owner = None;
    let stack_error = validate_stack(&missing_stack_owner).expect_err("missing stack owner");
    assert_eq!(
        (stack_error.kind, stack_error.detail.as_str()),
        (FrameErrorKind::MissingField, "stack.owner")
    );
}

#[test]
fn damage_interception_request_requires_unique_mandatory_options() {
    let mut valid = snapshot();
    valid.client.as_mut().expect("client").decision = Some(mtg::TypedDecision {
        decision: Some(core::DecisionId { value: 1 }),
        decision_revision: 2,
        subject: Some(core::PlayerId { value: 1 }),
        authority: Some(core::PlayerId { value: 1 }),
        cancelable: false,
        prompt: "Choose which damage effect applies next".to_owned(),
        request: Some(mtg::typed_decision::Request::DamageInterception(
            mtg::DamageInterceptionSelectionRequest {
                options: vec![
                    mtg::DamageInterceptionOption {
                        basis: Some(mtg::DamageInterceptionBasis::CreatedEffect as i32),
                        option_id: 3,
                        kind: mtg::DamageInterceptionKind::Prevention as i32,
                        source: None,
                        source_definition: None,
                        prevention_capacity: None,
                        share: None,
                    },
                    mtg::DamageInterceptionOption {
                        basis: None,
                        option_id: 8,
                        kind: mtg::DamageInterceptionKind::Redirection as i32,
                        source: None,
                        source_definition: None,
                        prevention_capacity: None,
                        share: None,
                    },
                    mtg::DamageInterceptionOption {
                        basis: None,
                        option_id: 13,
                        kind: mtg::DamageInterceptionKind::Decline as i32,
                        source: None,
                        source_definition: None,
                        prevention_capacity: None,
                        share: None,
                    },
                ],
                given: Vec::new(),
            },
        )),
    });
    validate_snapshot(&valid).expect("valid damage interception");
    let decline = mtg::DamageInterceptionKind::Decline as i32;
    for (kind, basis) in [
        (0, None),
        (999, None),
        (decline, Some(0)),
        (decline, Some(999)),
    ] {
        let mut malformed = valid.clone();
        let request = malformed
            .client
            .as_mut()
            .unwrap()
            .decision
            .as_mut()
            .unwrap()
            .request
            .as_mut()
            .unwrap();
        let mtg::typed_decision::Request::DamageInterception(request) = request else {
            unreachable!()
        };
        request.options[2].kind = kind;
        request.options[2].basis = basis;
        assert!(validate_snapshot(&malformed).is_err());
    }

    valid
        .client
        .as_mut()
        .and_then(|client| client.decision.as_mut())
        .expect("decision")
        .cancelable = true;
    assert_error(
        &valid,
        FrameErrorKind::InvalidShape,
        "damage_interception.cancelable",
    );
    {
        let decision = valid
            .client
            .as_mut()
            .and_then(|client| client.decision.as_mut())
            .expect("decision");
        decision.cancelable = false;
        let mtg::typed_decision::Request::DamageInterception(request) =
            decision.request.as_mut().expect("request")
        else {
            panic!("damage interception request")
        };
        request.options[1].option_id = 3;
    }
    assert_error(
        &valid,
        FrameErrorKind::DuplicateKey,
        "damage_interception.option_id",
    );
}

#[test]
fn component_decisions_validate_complete_private_candidates_and_answers() {
    let mut valid = snapshot();
    valid.client.as_mut().expect("client").decision = Some(mtg::TypedDecision {
        decision: Some(core::DecisionId { value: 1 }),
        decision_revision: 2,
        subject: Some(core::PlayerId { value: 1 }),
        authority: Some(core::PlayerId { value: 1 }),
        cancelable: false,
        prompt: "Choose a card from outside the game".to_owned(),
        request: Some(mtg::typed_decision::Request::Component(
            mtg::ComponentSelectionRequest {
                candidates: vec![mtg::OutsideGameCardCandidate {
                    component: Some(mtg::CardComponentId { value: 1 }),
                    definition: Some(mtg::CardDefinitionId { value: 2 }),
                    choice_id: 0,
                }],
            },
        )),
    });
    validate_snapshot(&valid).expect("complete private component choice");

    let decision = valid
        .client
        .as_mut()
        .and_then(|client| client.decision.as_mut())
        .expect("decision");
    let mtg::typed_decision::Request::Component(request) =
        decision.request.as_mut().expect("request")
    else {
        panic!("component request")
    };
    request.candidates.push(mtg::OutsideGameCardCandidate {
        component: Some(mtg::CardComponentId { value: 1 }),
        definition: Some(mtg::CardDefinitionId { value: 3 }),
        choice_id: 0,
    });
    assert_error(
        &valid,
        FrameErrorKind::DuplicateKey,
        "component_choice.candidates",
    );
    let mtg::typed_decision::Request::Component(request) = valid
        .client
        .as_mut()
        .and_then(|client| client.decision.as_mut())
        .and_then(|decision| decision.request.as_mut())
        .expect("component request")
    else {
        panic!("component request")
    };
    request.candidates[1].component = Some(mtg::CardComponentId { value: 2 });
    request.candidates[1].choice_id = 1;
    assert_error(
        &valid,
        FrameErrorKind::InvalidShape,
        "component_choice.candidate.choice_id",
    );

    let answer = mtg::ComponentSelectionDecision {
        decision: Some(core::DecisionId { value: 1 }),
        decision_revision: 2,
        component: Some(mtg::CardComponentId { value: 1 }),
    };
    validate_component_answer(&answer).expect("complete component answer");
    assert_eq!(
        validate_component_answer(&mtg::ComponentSelectionDecision {
            component: None,
            ..answer
        })
        .expect_err("missing component")
        .kind,
        FrameErrorKind::MissingField
    );
}

#[test]
fn blockers_remain_valid_after_their_attackers_leave_combat() {
    let handle = |value| core::ViewHandle { value };
    let mut combat = mtg::VisibleCombat {
        combat_id: Some(mtg::CombatId { value: 1 }),
        stage: mtg::VisibleCombatStage::Damage as i32,
        defenders: vec![core::PlayerId { value: 2 }],
        attackers: vec![mtg::VisibleAttacker {
            attacker: Some(handle(10)),
            defender: Some(core::PlayerId { value: 2 }),
            band: None,
            attack_defender: None,
        }],
        blockers: vec![mtg::VisibleBlocker {
            blocker: Some(handle(20)),
            attackers: Vec::new(),
        }],
    };
    validate_combat(&combat).expect("a blocker whose attacker died is still blocking");
    combat.blockers[0].attackers.push(handle(11));
    assert_eq!(
        validate_combat(&combat).expect_err("unknown attacker").kind,
        FrameErrorKind::InvalidReference
    );
}

fn assert_error(value: &mtg::MagicViewSnapshot, kind: FrameErrorKind, field: &str) {
    let error = validate_snapshot(value).expect_err("invalid snapshot");
    assert_eq!((error.kind, error.detail.as_str()), (kind, field));
}

fn snapshot() -> mtg::MagicViewSnapshot {
    mtg::MagicViewSnapshot {
        schema_version: MTG_SCHEMA_VERSION,
        viewer: Some(core::PlayerId { value: 1 }),
        revision: Some(core::StateRevision { value: 7 }),
        projection_epoch: 1,
        client: Some(mtg::MagicClientState {
            turn: Some(mtg::VisibleTurn {
                turn_id: Some(mtg::TurnId { value: 1 }),
                ordinal: 1,
                active_player: Some(core::PlayerId { value: 1 }),
                phase: mtg::MagicPhase::PrecombatMain as i32,
                step: None,
                step_ordinal: 1,
                cleanup_iteration: 0,
                upcoming_players: Vec::new(),
            }),
            priority: Some(mtg::VisiblePriorityContext {
                grant_id: Some(mtg::PriorityGrantId { value: 0 }),
                holder: None,
                cause: mtg::PriorityGrantCause::TurnBoundary as i32,
                stack_size: 0,
                has_useful_actions: false,
            }),
            history: Vec::new(),
            zones: Vec::new(),
            permanent_details: Vec::new(),
            combat: None,
            actions: Vec::new(),
            decision: None,
            decision_source: None,
            terminal: None,
            projected_event: Some(core::EventSeq { value: 1 }),
            players: vec![mtg::VisiblePlayer {
                dungeon: None,
                speed: 0,
                speed_increase_triggered: false,
                monarch: false,
                player: Some(core::PlayerId { value: 1 }),
                life: 20,
                hand_size: 0,
                hand: Vec::new(),
                library_size: 0,
                graveyard_definitions: Vec::new(),
                mana: Some(mtg::VisibleMana::default()),
            }],
            battlefield: Vec::new(),
            stack: Vec::new(),
        }),
    }
}
