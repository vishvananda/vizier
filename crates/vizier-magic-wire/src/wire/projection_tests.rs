use vizier_core::{CheckedI64, DecisionId, MatchId, ObjectId, PlayerId, StateRevision};
use vizier_protocol::vizier::mtg::v2 as proto;

use crate::{CardPack, MagicEngine, ViewerProjection};

use super::*;

#[test]
fn tap_state_prompts_round_trip_both_cancellation_policies() {
    let pack = CardPack::from_json_lines(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/cards/vertical-slice.jsonl"
    )))
    .expect("pack");
    let land = pack
        .id_for_oracle("a3fb7228-e76b-4e96-a40e-20b5fed75685")
        .expect("land");
    let engine = MagicEngine::new_with_opening_hands(
        MatchId([18; 16]),
        [1; 32],
        pack,
        [(PlayerId(1), vec![land]), (PlayerId(2), vec![land])],
        1,
    )
    .expect("engine");
    for cancelable in [false, true] {
        let mut expected = engine.project(PlayerId(1));
        expected.actions.clear();
        expected.tap_state = Some(crate::VisibleTapStateDecision {
            id: DecisionId(9),
            revision: StateRevision(7),
            subject: PlayerId(1),
            authority: PlayerId(1),
            cancelable,
            prompt: "You may untap this permanent".to_owned(),
            target: expected.players[0].hand[0].handle,
        });
        let wire = encode_view(&expected, PROJECTION_EPOCH_INITIAL);
        assert_eq!(decode_view(wire.clone()).expect("tap prompt"), expected);
        let mut malformed = wire;
        let request = malformed
            .client
            .as_mut()
            .unwrap()
            .decision
            .as_mut()
            .unwrap();
        let Some(proto::typed_decision::Request::TapState(choice)) = request.request.as_mut()
        else {
            panic!("tap prompt");
        };
        choice.options.pop();
        assert_eq!(
            decode_view(malformed).unwrap_err(),
            WireError::new(WireErrorKind::OutOfRange, "tap_state")
        );
    }
}

#[test]
fn opponent_hand_is_redacted_from_wire_projection() {
    let pack = CardPack::from_json_lines(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/cards/vertical-slice.jsonl"
    )))
    .expect("pack");
    let land = pack
        .id_for_oracle("a3fb7228-e76b-4e96-a40e-20b5fed75685")
        .expect("land");
    let engine = MagicEngine::new_with_opening_hands(
        MatchId([8; 16]),
        [1; 32],
        pack,
        [(PlayerId(1), vec![land]), (PlayerId(2), vec![land])],
        1,
    )
    .expect("engine");

    let view = encode_view(&engine.project(PlayerId(1)), PROJECTION_EPOCH_INITIAL);
    let client = view.client.expect("client projection");
    assert_eq!(client.players[0].hand.len(), 1);
    assert!(client.players[1].hand.is_empty());
    assert_eq!(client.players[1].hand_size, 1);
}

#[test]
fn complete_client_projection_round_trips() {
    let pack = CardPack::from_json_lines(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/cards/vertical-slice.jsonl"
    )))
    .expect("pack");
    let land = pack
        .id_for_oracle("a3fb7228-e76b-4e96-a40e-20b5fed75685")
        .expect("land");
    let engine = MagicEngine::new_with_opening_hands(
        MatchId([9; 16]),
        [1; 32],
        pack,
        [(PlayerId(1), vec![land]), (PlayerId(2), vec![land])],
        1,
    )
    .expect("engine");
    let mut expected = engine.project(PlayerId(1));
    expected.turn.upcoming_players = vec![PlayerId(2), PlayerId(1)];
    expected.actions.push(crate::ActionOffer {
        id: 91,
        kind: crate::VisibleActionKind::TakeSpecialAction,
        source: None,
        ability_ordinal: None,
        ability_definition: None,
        mana_kind: None,
        triggered_mana_options: Vec::new(),
        effect: None,
        effect_handle: Some(vizier_magic::SemanticEffectHandle(7)),
        label: "Pay to prevent damage".to_owned(),
        object_candidates: Vec::new(),
        player_candidates: Vec::new(),
        banding_candidates: Vec::new(),
        auto_payment_sources: Vec::new(),
        damage_defaults: Vec::new(),
        preview: None,
        priority_grant_id: 7,
        expiry_revision: StateRevision(5),
    });
    expected.variable = Some(crate::VisibleVariableDecision {
        id: DecisionId(31),
        revision: StateRevision(7),
        subject: PlayerId(1),
        authority: PlayerId(1),
        cancelable: true,
        prompt: "Choose X".to_owned(),
        variables: vec![crate::PendingVariable {
            allowed_values: vec![CheckedI64::ZERO, CheckedI64::new(3), CheckedI64::new(5)],
            id: crate::state::VariableId(0),
            minimum: CheckedI64::ZERO,
            maximum: CheckedI64::new(5),
        }],
    });
    let decoded = decode_view(encode_view(&expected, PROJECTION_EPOCH_INITIAL))
        .expect("projection round trip");

    assert_eq!(decoded, expected);
    assert!(decoded.zones.len() >= 8);

    expected.variable = None;
    expected.payment = Some(crate::VisibleManaPaymentDecision {
        assist_players: Vec::new(),
        assist_maximum: None,
        phyrexian_life_available: false.into(),
        alternative_life_cost: Some(1),
        allow_standalone_mana_activation: true,
        teamwork_available: false.into(),
        kicker_available: false,
        second_kicker_available: false,
        replicate_available: Vec::new(),
        bargain_available: false.into(),
        buyback_available: false.into(),
        id: DecisionId(37),
        revision: StateRevision(9),
        subject: PlayerId(1),
        authority: PlayerId(1),
        cancelable: true,
        prompt: "Pay costs".to_owned(),
        remaining: Vec::new(),
        sources: Vec::new(),
        sacrifices: vec![crate::VisibleSacrificeOffer {
            id: 9_500_001,
            object: 1,
            label: "Sacrifice creature".to_owned(),
            counter: None,
        }],
        auto_pay_available: false,
        suggested_sources: Vec::new(),
        floating: vec![crate::VisibleFloatingManaOffer {
            id: 9_750_001,
            unit: 0,
            kind: crate::state::ManaKind::Colorless,
            snow: false,
            restriction: String::new(),
            source: Some(1),
        }],
    });
    assert_eq!(
        decode_view(encode_view(&expected, PROJECTION_EPOCH_INITIAL))
            .expect("sacrifice projection round trip"),
        expected
    );

    expected.payment = None;
    expected.object_choice = Some(crate::VisibleObjectChoiceDecision {
        chosen: Vec::new(),
        id: DecisionId(41),
        revision: StateRevision(11),
        subject: PlayerId(2),
        authority: PlayerId(1),
        cancelable: false,
        prompt: "Choose a creature to sacrifice".to_owned(),
        candidates: vec![1],
    });
    for cancelable in [false, true] {
        expected.object_choice.as_mut().unwrap().cancelable = cancelable;
        assert_eq!(
            decode_view(encode_view(&expected, PROJECTION_EPOCH_INITIAL))
                .expect("split-authority object-choice projection round trip"),
            expected
        );
        let mut empty = expected.clone();
        empty.object_choice.as_mut().unwrap().candidates.clear();
        let decoded = decode_view(encode_view(&empty, PROJECTION_EPOCH_INITIAL));
        if cancelable {
            assert_eq!(decoded.expect("optional empty choice"), empty);
        } else {
            assert_eq!(
                decoded.unwrap_err(),
                WireError::new(WireErrorKind::OutOfRange, "object_choice")
            );
        }
    }

    expected.object_choice = None;
    expected.text_word = Some(crate::VisibleTextWordDecision {
        id: DecisionId(43),
        revision: StateRevision(12),
        subject: PlayerId(1),
        authority: PlayerId(1),
        cancelable: false,
        prompt: "Choose two different words".to_owned(),
        target: 1,
        domain: vizier_content_magic::TextWordDomain::Color,
    });
    assert_eq!(
        decode_view(encode_view(&expected, PROJECTION_EPOCH_INITIAL))
            .expect("text-word projection round trip"),
        expected
    );
}

#[test]
fn offered_special_action_recovers_its_private_effect_identity() {
    let effect = crate::state::EffectId::from_parts(7, 3);
    let offer = crate::ActionOffer {
        id: 97,
        kind: crate::VisibleActionKind::TakeSpecialAction,
        source: None,
        ability_ordinal: None,
        ability_definition: None,
        mana_kind: None,
        triggered_mana_options: Vec::new(),
        effect: Some(effect),
        effect_handle: None,
        label: "Pay to prevent damage".to_owned(),
        object_candidates: Vec::new(),
        player_candidates: Vec::new(),
        banding_candidates: Vec::new(),
        auto_payment_sources: Vec::new(),
        damage_defaults: Vec::new(),
        preview: None,
        priority_grant_id: 11,
        expiry_revision: StateRevision(13),
    };

    assert_eq!(
        command_for_offer(&offer, None, &[], None, &[], &[], &[]).expect("special action command"),
        crate::MagicCommand::TakeSpecialAction { effect }
    );
}

#[test]
fn object_choice_answer_round_trips_an_issued_handle() {
    let object = ObjectId::from_parts(17, 3);
    let expected = crate::MagicCommand::ChooseObject {
        decision_id: DecisionId(43),
        decision_revision: StateRevision(13),
        object,
    };

    let encoded =
        encode_object_selection(&expected, |candidate| (candidate == object).then_some(101))
            .expect("encode object choice");
    let decoded = decode_object_selection(encoded, |handle| (handle == 101).then_some(object))
        .expect("decode object choice");

    assert_eq!(decoded, expected);
}

#[test]
fn tap_state_answer_round_trips_typed_value() {
    super::venture::assert_public_venture_answers();
    let expected = crate::MagicCommand::ChooseTappedState {
        decision_id: DecisionId(47),
        decision_revision: StateRevision(17),
        tapped: false,
    };
    let encoded = encode_tap_state_selection(&expected).expect("encode tap state");
    assert_eq!(
        decode_tap_state_selection(encoded).expect("decode tap state"),
        expected
    );
}

#[test]
fn basic_land_type_answer_round_trips_typed_value() {
    let expected = crate::MagicCommand::ChooseBasicLandType {
        decision_id: DecisionId(49),
        decision_revision: StateRevision(18),
        land_type: vizier_content_magic::BasicLandType::Mountain,
    };
    let encoded = encode_basic_land_type_selection(&expected).expect("encode basic land type");
    assert_eq!(
        decode_basic_land_type_selection(encoded).expect("decode basic land type"),
        expected
    );
}

#[test]
fn text_word_answer_round_trips_typed_values() {
    let expected = crate::MagicCommand::ChooseTextWordSubstitution {
        decision_id: DecisionId(51),
        decision_revision: StateRevision(19),
        substitution: crate::state::TextWordSubstitution::Color {
            from: crate::state::Color::Red,
            to: crate::state::Color::Green,
        },
    };
    let encoded = encode_text_word_substitution_selection(&expected).expect("encode text words");
    assert_eq!(
        decode_text_word_substitution_selection(encoded).expect("decode text words"),
        expected
    );
}

#[test]
fn text_word_request_round_trips_exact_public_domain() {
    let expected = crate::VisibleTextWordDecision {
        id: DecisionId(52),
        revision: StateRevision(20),
        subject: PlayerId(1),
        authority: PlayerId(1),
        cancelable: false,
        prompt: "Choose two different words".to_owned(),
        target: 101,
        domain: vizier_content_magic::TextWordDomain::BasicLandType,
    };
    let encoded = crate::wire::client_projection_text_word::encode_text_word_decision(&expected);
    let decoded = crate::wire::client_projection_text_word::decode_text_word_decision(encoded)
        .expect("decode public text-word choice");
    assert_eq!(decoded, expected);
}

#[test]
fn damage_interception_answer_round_trips_opaque_option() {
    let expected = crate::MagicCommand::ChooseDamageInterception {
        decision_id: DecisionId(53),
        decision_revision: StateRevision(19),
        option: 7,
    };
    let encoded =
        encode_damage_interception_selection(&expected).expect("encode damage interception");
    assert_eq!(
        decode_damage_interception_selection(encoded).expect("decode damage interception"),
        expected
    );
}

#[test]
fn damage_interception_request_round_trips_public_options() {
    let expected = crate::VisibleDamageOrderDecision {
        id: DecisionId(59),
        revision: StateRevision(20),
        subject: PlayerId(2),
        authority: PlayerId(2),
        cancelable: false,
        prompt: "Choose which damage effect applies next".to_owned(),
        given: vec![],
        options: vec![
            crate::VisibleDamageInterceptionOption {
                basis: Some(crate::DamageInterceptionBasis::CreatedEffect),
                id: 3,
                kind: crate::DamageInterceptionKind::Prevention,
                source: Some(41),
                source_definition: Some(vizier_content_magic::CardDefId::from_index(18)),
                prevention_capacity: Some(2),
                share: None,
            },
            crate::VisibleDamageInterceptionOption {
                basis: None,
                id: 8,
                kind: crate::DamageInterceptionKind::Redirection,
                source: None,
                source_definition: None,
                prevention_capacity: None,
                share: None,
            },
        ],
    };
    let encoded = crate::wire::client_projection::encode_damage_order_decision(&expected);
    let decoded = crate::wire::client_projection::decode_damage_order_decision(encoded)
        .expect("decode damage interception");
    assert_eq!(decoded, expected);
}

#[test]
fn replacement_answer_and_request_round_trip_decline_and_sources() {
    let decline = crate::MagicCommand::ChooseReplacement {
        decision_id: DecisionId(61),
        decision_revision: StateRevision(21),
        option: 0,
    };
    assert_eq!(
        decode_replacement_selection(
            encode_replacement_selection(&decline).expect("encode replacement")
        )
        .expect("decode replacement"),
        decline
    );

    let expected = crate::VisibleReplacementDecision {
        id: DecisionId(63),
        revision: StateRevision(22),
        subject: PlayerId(1),
        authority: PlayerId(1),
        cancelable: false,
        prompt: "Choose a replacement effect or decline".to_owned(),
        options: vec![crate::VisibleReplacementOption {
            id: 1,
            kind: crate::ReplacementChoiceKind::SkipTurn,
            source: Some(17),
            source_definition: None,
        }],
    };
    let encoded =
        crate::wire::client_replacement_projection::encode_replacement_decision(&expected);
    let decoded = crate::wire::client_replacement_projection::decode_replacement_decision(encoded)
        .expect("decode replacement request");
    assert_eq!(decoded, expected);
}

#[test]
fn object_group_and_discard_placement_round_trip_ordered_handles() {
    crate::wire::amplify_tests::amplify_choice_tag_is_distinct_and_unknown_tags_are_refused();
    let first = ObjectId::from_parts(7, 1);
    let second = ObjectId::from_parts(9, 2);
    let resolve = |handle| match handle {
        41 => Some(first),
        43 => Some(second),
        _ => None,
    };
    let project = |object| match object {
        value if value == first => Some(41),
        value if value == second => Some(43),
        _ => None,
    };
    let group = crate::MagicCommand::ChooseObjectGroup {
        decision_id: DecisionId(65),
        decision_revision: StateRevision(23),
        objects: vec![second, first],
    };
    assert_eq!(
        decode_object_group_selection(
            encode_object_group_selection(&group, project).expect("encode object group"),
            resolve,
        )
        .expect("decode object group"),
        group
    );
    let placement = crate::MagicCommand::ChooseDiscardPlacement {
        decision_id: DecisionId(67),
        decision_revision: StateRevision(24),
        library_top: vec![first, second],
    };
    assert_eq!(
        decode_discard_placement_selection(
            encode_discard_placement_selection(&placement, project)
                .expect("encode discard placement"),
            resolve,
        )
        .expect("decode discard placement"),
        placement
    );

    let visible_group = crate::VisibleObjectGroupDecision {
        id: DecisionId(69),
        revision: StateRevision(25),
        subject: PlayerId(1),
        authority: PlayerId(1),
        cancelable: false,
        prompt: "Choose permanents to sacrifice".to_owned(),
        kind: crate::ObjectGroupChoiceKind::SacrificePermanents,
        minimum: 2,
        maximum: 2,
        ordered: false,
        mulligan_again_available: None,
        candidates: vec![41, 43],
        prior_selections: vec![crate::VisibleObjectGroupSelection {
            player: PlayerId(2),
            objects: vec![43],
        }],
    };
    let encoded =
        crate::wire::client_replacement_projection::encode_object_group_decision(&visible_group);
    assert_eq!(
        crate::wire::client_replacement_projection::decode_object_group_decision(encoded)
            .expect("decode object group request"),
        visible_group
    );

    let visible_discard = crate::VisibleDiscardPlacementDecision {
        id: DecisionId(71),
        revision: StateRevision(26),
        subject: PlayerId(1),
        authority: PlayerId(1),
        cancelable: false,
        prompt: "Choose and order cards".to_owned(),
        cards: vec![41, 43],
    };
    let encoded = crate::wire::client_replacement_projection::encode_discard_placement_decision(
        &visible_discard,
    );
    assert_eq!(
        crate::wire::client_replacement_projection::decode_discard_placement_decision(encoded)
            .expect("decode discard placement request"),
        visible_discard
    );
}

#[test]
fn public_projection_rejects_missing_ids_and_unknown_enums() {
    let pack = CardPack::from_json_lines(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/cards/vertical-slice.jsonl"
    )))
    .expect("pack");
    let land = pack
        .id_for_oracle("a3fb7228-e76b-4e96-a40e-20b5fed75685")
        .expect("land");
    let engine = MagicEngine::new_with_opening_hands(
        MatchId([11; 16]),
        [1; 32],
        pack,
        [(PlayerId(1), vec![land]), (PlayerId(2), vec![land])],
        1,
    )
    .expect("engine");
    let view = engine.project(PlayerId(1));

    let mut missing = encode_view(&view, PROJECTION_EPOCH_INITIAL);
    missing
        .client
        .as_mut()
        .expect("client")
        .turn
        .as_mut()
        .expect("turn")
        .turn_id = None;
    assert_eq!(
        decode_view(missing).expect_err("missing turn ID").kind,
        crate::WireErrorKind::MissingField
    );

    let mut unknown = encode_view(&view, PROJECTION_EPOCH_INITIAL);
    unknown
        .client
        .as_mut()
        .expect("client")
        .turn
        .as_mut()
        .expect("turn")
        .phase = i32::MAX;
    assert_eq!(
        decode_view(unknown).expect_err("unknown phase").kind,
        crate::WireErrorKind::UnknownEnum
    );
}

#[test]
fn hidden_cards_never_receive_viewer_handles() {
    let pack = CardPack::from_json_lines(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/cards/vertical-slice.jsonl"
    )))
    .expect("pack");
    let land = pack
        .id_for_oracle("a3fb7228-e76b-4e96-a40e-20b5fed75685")
        .expect("land");
    let engine = MagicEngine::new_with_opening_hands(
        MatchId([10; 16]),
        [1; 32],
        pack,
        [(PlayerId(1), vec![land]), (PlayerId(2), vec![land])],
        1,
    )
    .expect("engine");
    let mut projection = ViewerProjection::new(PlayerId(1), 7);

    let view = engine.project_with(&mut projection);

    assert_eq!(view.players[0].hand[0].handle, 1);
    assert_eq!(projection.resolve(2), None);
}

#[test]
fn grouped_target_command_round_trips_group_identity_and_order() {
    let expected = MagicCommand::ChooseTargets {
        decision_id: DecisionId(17),
        decision_revision: StateRevision(23),
        groups: vec![
            TargetSelection {
                group_id: 4,
                targets: vec![Target::Player(PlayerId(2)), Target::Player(PlayerId(1))],
                divisions: vec![2, 1],
            },
            TargetSelection {
                group_id: 9,
                targets: vec![Target::Player(PlayerId(1))],
                divisions: Vec::new(),
            },
        ],
    };

    let encoded = encode_target_selection(&expected, |_| None).expect("target answer");
    let decoded = decode_target_selection(encoded, |_| None).expect("target answer");

    assert_eq!(decoded, expected);
}

#[test]
fn variable_selection_round_trips_typed_identity_and_value() {
    let expected = MagicCommand::ChooseVariables {
        decision_id: DecisionId(19),
        decision_revision: StateRevision(29),
        variables: vec![crate::VariableSelection {
            variable: crate::state::VariableId(0),
            value: CheckedI64::new(4),
        }],
    };

    let encoded = encode_variable_selection(&expected).expect("variable answer");
    let decoded = decode_variable_selection(encoded).expect("variable answer");

    assert_eq!(decoded, expected);
}

#[test]
fn mana_ability_command_round_trips_source_ordinal_and_kind() {
    let source = ObjectId::from_parts(7, 1);
    let expected = MagicCommand::ActivateManaAbility {
        activation: crate::ManaAbilityActivation {
            source,
            ability_ordinal: 1,
            mana_kind: Some(crate::state::ManaKind::Red.into()),
            sacrifice: None,
            counters_removed: None,
        },
    };

    let encoded = encode_command(&expected, |object| (object == source).then_some(41))
        .expect("mana ability command");
    let decoded = decode_command(encoded, |handle| (handle == 41).then_some(source), &[])
        .expect("mana ability command");

    assert_eq!(decoded, expected);
}

#[test]
fn paid_ability_command_round_trips_source_and_ordinal() {
    let source = ObjectId::from_parts(9, 2);
    let expected = MagicCommand::ActivateAbility {
        activation: crate::AbilityActivation {
            source,
            ability_ordinal: 3,
        },
    };

    let encoded = encode_command(&expected, |object| (object == source).then_some(57))
        .expect("paid ability command");
    let decoded = decode_command(encoded, |handle| (handle == 57).then_some(source), &[])
        .expect("paid ability command");

    assert_eq!(decoded, expected);
}

#[test]
fn attack_band_command_round_trips_viewer_handles() {
    let bander = ObjectId::from_parts(11, 1);
    let companion = ObjectId::from_parts(12, 1);
    let expected = MagicCommand::DeclareAttackers {
        attacker_defenders: Vec::new(),
        attackers: vec![bander, companion],
        defender: PlayerId(2),
        bands: vec![crate::AttackBand {
            attackers: vec![bander, companion],
        }],
    };
    let encoded = encode_command(&expected, |object| match object {
        value if value == bander => Some(71),
        value if value == companion => Some(72),
        _ => None,
    })
    .expect("attack band command");
    let decoded = decode_command(
        encoded,
        |handle| match handle {
            71 => Some(bander),
            72 => Some(companion),
            _ => None,
        },
        &[],
    )
    .expect("attack band command");
    assert_eq!(decoded, expected);
}

#[test]
fn combat_damage_command_round_trips_viewer_handles() {
    let attacker = ObjectId::from_parts(3, 1);
    let first_blocker = ObjectId::from_parts(4, 1);
    let second_blocker = ObjectId::from_parts(5, 1);
    let handles = [(attacker, 13), (first_blocker, 14), (second_blocker, 15)];
    let project = |object| {
        handles
            .iter()
            .find_map(|(candidate, handle)| (*candidate == object).then_some(*handle))
    };
    let resolve = |handle| {
        handles
            .iter()
            .find_map(|(object, candidate)| (*candidate == handle).then_some(*object))
    };
    let expected = MagicCommand::AssignCombatDamage {
        assignments: vec![
            CombatDamageChoice {
                source: attacker,
                recipient: CombatDamageTarget::Object(first_blocker),
                amount: 2,
            },
            CombatDamageChoice {
                source: attacker,
                recipient: CombatDamageTarget::Object(second_blocker),
                amount: 3,
            },
        ],
    };

    let encoded = encode_command(&expected, project).expect("combat command");
    let decoded = decode_command(encoded, resolve, &[]).expect("combat command");
    assert_eq!(decoded, expected);
}

#[test]
fn visible_token_permanent_round_trips_explicit_definition_kind() {
    let expected = crate::VisiblePermanent {
        handle: 41,
        definition: crate::VisiblePermanentDefinition::Token(
            vizier_content_magic::TokenDefId::from_index(3),
        ),
        owner: PlayerId(2),
        controller: PlayerId(1),
        tapped: false,
        damage: 0,
        power: Some(1),
        toughness: Some(1),
        lineage: 17,
        face_down: false,
        colors: vec![vizier_content_magic::ManaColor::Green],
    };

    let encoded = encode_visible_permanent(&expected);
    assert!(encoded.definition.is_none());
    assert_eq!(
        encoded.token_definition.as_ref().map(|id| id.value),
        Some(3)
    );
    assert_eq!(
        decode_visible_permanent(encoded).expect("token permanent"),
        expected
    );
}

#[test]
fn opaque_face_down_permanent_round_trips_without_a_definition() {
    let expected = crate::VisiblePermanent {
        handle: 41,
        definition: crate::VisiblePermanentDefinition::FaceDown,
        owner: PlayerId(2),
        controller: PlayerId(1),
        tapped: false,
        damage: 0,
        power: Some(2),
        toughness: Some(2),
        lineage: 17,
        face_down: true,
        colors: Vec::new(),
    };

    let encoded = encode_visible_permanent(&expected);
    assert!(encoded.definition.is_none());
    assert!(encoded.token_definition.is_none());
    assert!(encoded.face_down);
    assert_eq!(
        decode_visible_permanent(encoded).expect("face-down permanent"),
        expected
    );
}

#[test]
fn opaque_face_down_spell_is_distinct_from_an_ability() {
    let expected = crate::VisibleStackObject {
        split_face_index: None,
        entered_at: Some(123),
        object_kind: None,
        source: None,
        source_definition: None,
        handle: 42,
        owner: PlayerId(2),
        controller: PlayerId(1),
        definition: None,
        targets: Vec::new(),
        variables: Vec::new(),
        lineage: 18,
        face_down: true,
        rules_text: Vec::new(),
        rules_text_complete: true,
        colors: Vec::new(),
    };

    let encoded = encode_visible_stack(&expected);
    assert!(encoded.definition.is_none());
    assert!(encoded.face_down);
    assert_eq!(
        decode_visible_stack(encoded).expect("face-down spell"),
        expected
    );
}

#[test]
fn visible_objects_round_trip_current_owner() {
    let player = crate::VisibleMagicPlayer {
        monarch: false,
        dungeon: vizier_magic::VisibleDungeonProgress::default(),
        id: PlayerId(1),
        life: 20,
        speed: 3,
        speed_increase_triggered: true,
        hand_size: 1,
        hand: vec![crate::VisibleCard {
            handle: 40,
            definition: vizier_content_magic::CardDefId::from_index(0),
            owner: PlayerId(2),
            lineage: 16,
        }],
        library_size: 0,
        graveyard: Vec::new(),
        mana: crate::VisibleMana::default(),
    };
    let decoded_player =
        decode_visible_player(encode_visible_player(&player)).expect("visible player round trip");
    assert_eq!(decoded_player.hand[0].owner, PlayerId(2));
    assert_eq!(decoded_player.speed, 3);
    assert!(decoded_player.speed_increase_triggered);

    let permanent = crate::VisiblePermanent {
        handle: 41,
        definition: crate::VisiblePermanentDefinition::Card(
            vizier_content_magic::CardDefId::from_index(0),
        ),
        owner: PlayerId(2),
        controller: PlayerId(1),
        tapped: false,
        damage: 0,
        power: Some(1),
        toughness: Some(1),
        lineage: 17,
        face_down: false,
        colors: Vec::new(),
    };
    assert_eq!(
        decode_visible_permanent(encode_visible_permanent(&permanent))
            .expect("visible permanent round trip")
            .owner,
        PlayerId(2)
    );

    let stack = crate::VisibleStackObject {
        split_face_index: None,
        entered_at: Some(123),
        object_kind: None,
        source: None,
        source_definition: None,
        handle: 42,
        owner: PlayerId(2),
        controller: PlayerId(1),
        definition: Some(vizier_content_magic::CardDefId::from_index(0)),
        targets: Vec::new(),
        variables: Vec::new(),
        lineage: 18,
        face_down: false,
        rules_text: Vec::new(),
        rules_text_complete: true,
        colors: Vec::new(),
    };
    assert_eq!(
        decode_visible_stack(encode_visible_stack(&stack))
            .expect("visible stack round trip")
            .owner,
        PlayerId(2)
    );
}

#[test]
fn stack_ability_presentation_round_trips_and_accepts_historical_omission() {
    let mut stack = wire::VisibleStackObject {
        split_face_index: None,
        handle: Some(core::ViewHandle { value: 42 }),
        owner: Some(core::PlayerId { value: 1 }),
        controller: Some(core::PlayerId { value: 1 }),
        object_kind: Some(wire::StackObjectKind::StackObjectActivatedAbility as i32),
        source: Some(core::ViewHandle { value: 41 }),
        source_definition: Some(wire::CardDefinitionId { value: 7 }),
        ..wire::VisibleStackObject::default()
    };
    let decoded = decode_visible_stack(stack.clone()).expect("source presentation");
    assert_eq!(
        decoded.object_kind,
        Some(crate::VisibleStackObjectKind::ActivatedAbility)
    );
    assert_eq!(decoded.source, Some(41));
    assert_eq!(
        decoded.source_definition,
        Some(vizier_content_magic::CardDefId::from_index(7))
    );
    assert_eq!(encode_visible_stack(&decoded), stack);
    stack.source = None;
    assert_eq!(
        encode_visible_stack(&decode_visible_stack(stack.clone()).expect("last known")),
        stack
    );
    stack.object_kind = None;
    stack.source_definition = None;
    assert_eq!(
        encode_visible_stack(&decode_visible_stack(stack.clone()).expect("historical")),
        stack
    );
    stack.object_kind = Some(99);
    assert!(decode_visible_stack(stack).is_err());
}

#[test]
fn component_choice_wire_separates_legacy_components_from_recipient_ids() {
    use super::super::client_replacement_projection::{
        decode_component_decision, encode_component_decision,
    };
    use crate::{VisibleComponentCandidate, VisibleComponentDecision, VisibleComponentId};

    let mut decision = VisibleComponentDecision {
        id: DecisionId(9),
        revision: StateRevision(11),
        subject: PlayerId(1),
        authority: PlayerId(1),
        cancelable: false,
        prompt: "Choose outside card".to_owned(),
        candidates: vec![VisibleComponentCandidate {
            component: VisibleComponentId::Host(crate::state::CardComponentId::from_index(41)),
            definition: vizier_content_magic::CardDefId::from_index(7),
        }],
    };
    let legacy = encode_component_decision(&decision);
    let Some(wire::typed_decision::Request::Component(legacy_request)) = &legacy.request else {
        panic!("legacy component request")
    };
    assert!(legacy_request.candidates[0].component.is_some());
    assert_eq!(legacy_request.candidates[0].choice_id, 0);
    assert_eq!(decode_component_decision(legacy), Ok(decision.clone()));

    decision.candidates[0].component = VisibleComponentId::Recipient(1);
    let scoped = encode_component_decision(&decision);
    let Some(wire::typed_decision::Request::Component(request)) = &scoped.request else {
        panic!("recipient component request")
    };
    assert!(request.candidates[0].component.is_none());
    assert_eq!(request.candidates[0].choice_id, 1);
    assert_eq!(decode_component_decision(scoped.clone()), Ok(decision));
    let mut mixed = scoped.clone();
    let Some(wire::typed_decision::Request::Component(request)) = &mut mixed.request else {
        panic!("recipient component request")
    };
    request.candidates.push(wire::OutsideGameCardCandidate {
        component: Some(wire::CardComponentId { value: 42 }),
        definition: Some(wire::CardDefinitionId { value: 8 }),
        choice_id: 0,
    });
    assert!(decode_component_decision(mixed).is_err());
    let mut invalid = scoped;
    let Some(wire::typed_decision::Request::Component(request)) = &mut invalid.request else {
        panic!("recipient component request")
    };
    request.candidates[0].component = Some(wire::CardComponentId { value: 41 });
    assert!(decode_component_decision(invalid).is_err());
}

#[test]
fn selected_split_half_survives_projection_codec() {
    for index in [0, 1] {
        let wire = wire::VisibleStackObject {
            handle: Some(core::ViewHandle { value: 42 }),
            owner: Some(core::PlayerId { value: 1 }),
            controller: Some(core::PlayerId { value: 1 }),
            split_face_index: Some(index),
            ..wire::VisibleStackObject::default()
        };
        let native = decode_visible_stack(wire).unwrap();
        assert_eq!(encode_visible_stack(&native).split_face_index, Some(index));
    }
}

#[test]
fn emitted_projection_is_accepted_by_public_client_and_prior_versions_are_rejected() {
    use prost::Message;
    use vizier_client_protocol::vizier::{
        core::v1 as client_core, mtg::v2 as client_mtg, protocol::v1 as client_wire,
    };
    use vizier_client_protocol::{FrameErrorKind, validate_server_envelope};

    let pack = CardPack::from_json_lines(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/cards/vertical-slice.jsonl"
    )))
    .expect("pack");
    let land = pack
        .id_for_oracle("a3fb7228-e76b-4e96-a40e-20b5fed75685")
        .expect("land");
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([8; 16]),
        [1; 32],
        pack,
        [(PlayerId(1), vec![land]), (PlayerId(2), vec![land])],
        1,
    )
    .expect("engine");
    crate::legend_wire_support::commit(
        &mut engine,
        PlayerId(1),
        &mut 1,
        crate::MagicCommand::PassPriority,
    );
    let view = engine.project(PlayerId(1));
    assert!(view.priority.grant_id > 0);
    assert_eq!(view.priority.holder, Some(PlayerId(2)));
    let native = encode_view(&view, PROJECTION_EPOCH_INITIAL);
    assert_eq!(native.schema_version, 165);
    assert_eq!(vizier_client_protocol::MTG_SCHEMA_VERSION, 165);
    let snapshot = client_mtg::MagicViewSnapshot::decode(native.encode_to_vec().as_slice())
        .expect("decode emitted projection with public schema");
    let mut envelope = client_wire::ServerEnvelope {
        protocol: Some(client_wire::ProtocolVersion { major: 1, minor: 1 }),
        match_id: Some(client_core::MatchId { value: vec![8; 16] }),
        connection_id: Some(client_wire::ConnectionId { value: vec![9; 16] }),
        server_message_seq: 1,
        revision: snapshot.revision,
        payload: Some(client_wire::server_envelope::Payload::MtgSnapshot(
            client_wire::MagicSnapshotPayload {
                snapshot: Some(snapshot),
            },
        )),
        ..Default::default()
    };
    validate_server_envelope(&envelope).expect("client accepts current wire projection");
    for prior in [125, 126, 127, 128, 157, 158, 159, 160, 161, 162, 163, 164] {
        let Some(client_wire::server_envelope::Payload::MtgSnapshot(payload)) =
            &mut envelope.payload
        else {
            panic!("snapshot payload");
        };
        payload.snapshot.as_mut().expect("snapshot").schema_version = prior;
        assert_eq!(
            validate_server_envelope(&envelope).unwrap_err().kind,
            FrameErrorKind::UnsupportedVersion
        );
    }
}
