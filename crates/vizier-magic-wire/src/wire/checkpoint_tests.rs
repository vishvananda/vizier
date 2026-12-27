use vizier_core::{MatchId, PlayerId};

use super::*;
#[path = "checkpoint_turn_test_driver.rs"]
mod turn_driver;
use crate::MagicCommandMeta;
use crate::state::{EffectKind, MagicEventKind, PhaseKind, StepKind, ZoneKind};
use turn_driver::{auto_paid, commit_test_command, finish_current_turn};
use vizier_content_magic::CardDefId;

#[path = "checkpoint_meta_test_driver.rs"]
mod meta_driver;
use meta_driver::{meta, player_meta};

#[path = "checkpoint_creature_type_bonus_tests.rs"]
mod creature_type_bonus_tests;
#[path = "checkpoint_mana_damage_tests.rs"]
mod mana_damage_tests;
#[path = "checkpoint_target_choice_tests.rs"]
mod target_choice_tests;
#[path = "checkpoint_value_choice_tests.rs"]
mod value_choice_tests;

#[path = "checkpoint_optional_untap_tests.rs"]
mod optional_untap_tests;
#[path = "checkpoint_turn_continuation_tests.rs"]
mod turn_continuation_tests;

#[path = "checkpoint_ordered_zone_move_tests.rs"]
mod ordered_zone_move_tests;

#[path = "checkpoint_entry_values_tests.rs"]
mod entry_values_tests;
#[path = "checkpoint_stored_integer_tests.rs"]
mod stored_integer_tests;

#[path = "checkpoint_staged_spell_tests.rs"]
mod staged_spell_tests;

#[path = "checkpoint_evaluation_tests.rs"]
mod evaluation_tests;

#[path = "checkpoint_ability_copy_tests.rs"]
mod ability_copy_tests;
#[path = "checkpoint_assist_tests.rs"]
mod assist_tests;
#[path = "checkpoint_boundary_recheck_tests.rs"]
mod boundary_recheck_tests;
#[path = "checkpoint_combat_command_tests.rs"]
mod combat_command_tests;
#[path = "checkpoint_component_choice_tests.rs"]
mod component_choice_tests;
#[path = "checkpoint_concession_tests.rs"]
mod concession_tests;
#[path = "checkpoint_evaluation_continuation_tests.rs"]
mod evaluation_continuation_tests;
#[path = "checkpoint_family_continuation_tests.rs"]
mod family_continuation_tests;
#[path = "checkpoint_knowledge_continuation_tests.rs"]
mod knowledge_continuation_tests;
#[path = "checkpoint_madness_tests.rs"]
mod madness_tests;
#[path = "checkpoint_mulligan_tests.rs"]
mod mulligan_tests;
#[path = "checkpoint_object_payment_tests.rs"]
mod object_payment_tests;
#[path = "checkpoint_pending_work_matrix_tests.rs"]
mod pending_work_matrix_tests;
#[path = "checkpoint_random_discard_tests.rs"]
mod random_discard_tests;
#[path = "checkpoint_split_tests.rs"]
mod split_tests;
#[path = "checkpoint_stage_continuation_tests.rs"]
mod stage_continuation_tests;
#[path = "checkpoint_trigger_order_tests.rs"]
mod trigger_order_tests;
#[path = "checkpoint_triggered_mana_tests.rs"]
mod triggered_mana_tests;

#[path = "checkpoint_test_cards.rs"]
mod cards;
use cards::*;

fn fixture_pack() -> CardPack {
    CardPack::from_json_lines(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/cards/vertical-slice.jsonl"
    )))
    .expect("pack")
}

fn object(engine: &MagicEngine, definition: CardDefId, zone: ZoneKind) -> ObjectId {
    engine
        .state()
        .objects()
        .iter()
        .find_map(|(id, value)| {
            let object_definition = value
                .representation
                .card_like()
                .and_then(crate::state::CardLikeRepresentation::card_definition)?;
            let region = engine
                .state()
                .root_instance()
                .regions
                .get(value.location.region)?;
            (object_definition == definition && region.kind == zone).then_some(id)
        })
        .expect("object in zone")
}

fn cast_bolt_at_second_player(engine: &mut MagicEngine, mountain: CardDefId, bolt: CardDefId) {
    let land = object(engine, mountain, ZoneKind::Hand);
    let mut command_id = 1;
    commit_test_command(
        engine,
        &mut command_id,
        PlayerId(1),
        MagicCommand::PlayLand { object: land },
    );
    let spell = object(engine, bolt, ZoneKind::Hand);
    let MagicOutcome::Suspended(targets) =
        engine.submit(meta(engine, 2), MagicCommand::CastSpell { object: spell })
    else {
        panic!("bolt should request a target");
    };
    let target = targets
        .choose_single(Target::Player(PlayerId(2)))
        .expect("second player target");
    let MagicOutcome::SuspendedPayment(payment) = engine.submit(meta(engine, 2), target) else {
        panic!("bolt should request payment");
    };
    let commit = MagicCommand::ChoosePayment {
        decision_id: payment.id,
        decision_revision: payment.expected_revision,
        choice: crate::ManaPaymentChoice::Pay(crate::PaymentSelection {
            sources: vec![payment.sources[0]],
            ..crate::PaymentSelection::default()
        }),
    };
    assert!(matches!(
        engine.submit(meta(engine, 2), commit),
        MagicOutcome::Committed(_)
    ));
}
#[test]
fn stored_mana_activation_round_trips_selected_kind() {
    crate::wire::replicate::tests::elections_roundtrip_and_refuse_ambiguous_counts();
    assist_tests::assist_checkpoint_preserves_both_payers_and_resumes_exact_payment();
    assist_tests::assist_wire_choice_roundtrip_and_old_checkpoint_refusal();
    let expected = crate::ManaAbilityActivation {
        source: ObjectId::from_parts(3, 7),
        ability_ordinal: 2,
        mana_kind: Some(crate::state::ManaKind::Blue.into()),
        sacrifice: None,
        counters_removed: None,
    };

    let decoded =
        decode_mana_activation(&encode_mana_activation(expected)).expect("stored mana activation");

    assert_eq!(decoded, expected);

    let play_back = MagicCommand::PlayBackFace {
        object: ObjectId::from_parts(5, 2),
    };
    assert_eq!(
        decode_stored_command(encode_stored_command(&play_back)).expect("stored back-face play"),
        play_back
    );
}
#[test]
fn stored_paid_activation_round_trips_source_and_ordinal() {
    let expected = crate::AbilityActivation {
        source: ObjectId::from_parts(11, 4),
        ability_ordinal: 5,
    };

    let decoded = decode_ability_activation(encode_ability_activation(expected))
        .expect("stored paid activation");

    assert_eq!(decoded, expected);
}
#[test]
fn pending_and_stored_sacrifice_payment_round_trip_object_identity() {
    super::splice_tests::stored_splice_payment_round_trip();
    let object = ObjectId::from_parts(13, 2);
    let pending = PendingManaPaymentDecision {
        teamwork_available: false.into(),
        kicker_available: false,
        second_kicker_available: false,
        replicate_available: Vec::new(),
        bargain_available: false.into(),
        buyback_available: false,
        id: DecisionId(41),
        player: PlayerId(1),
        authority: PlayerId(1),
        subject: PaymentSubject::Spell(ObjectId::from_parts(17, 3)),
        sources: Vec::new(),
        special_sources: Vec::new(),
        counters: Vec::new(),
        sacrifices: vec![object],
        expected_revision: StateRevision(23),
        cancelable: true,
    };
    assert_eq!(
        decode_pending_payment(encode_pending_payment(&pending)).expect("pending sacrifice"),
        pending
    );

    let command = MagicCommand::ChoosePayment {
        decision_id: pending.id,
        decision_revision: pending.expected_revision,
        choice: crate::ManaPaymentChoice::Pay(crate::PaymentSelection {
            sacrifices: vec![object],
            ..crate::PaymentSelection::default()
        }),
    };
    assert_eq!(
        decode_stored_command(encode_stored_command(&command)).expect("stored sacrifice command"),
        command
    );
}

#[test]
fn stored_partial_payments_are_refused() {
    for choice in [
        wire::PaymentChoiceKind::ActivateSource,
        wire::PaymentChoiceKind::Sacrifice,
        wire::PaymentChoiceKind::SpendFloating,
        wire::PaymentChoiceKind::Commit,
    ] {
        let stored = private::StoredManaPaymentDecision {
            choice: choice as i32,
            ..Default::default()
        };
        assert_eq!(
            decode_stored_payment(stored).unwrap_err().kind,
            WireErrorKind::InvalidEnum
        );
    }
    let stored = private::StoredManaPaymentDecision {
        choice: wire::PaymentChoiceKind::Pay as i32,
        sacrifice: Some(encode_object_id(ObjectId::from_parts(13, 2))),
        ..Default::default()
    };
    let error = decode_stored_payment(stored).unwrap_err();
    assert_eq!(error.field, "stored.payment.partial");
}

#[test]
fn pending_resolution_payment_round_trips_stack_identity() {
    let pending = PendingManaPaymentDecision {
        teamwork_available: false.into(),
        kicker_available: false,
        second_kicker_available: false,
        replicate_available: Vec::new(),
        bargain_available: false.into(),
        buyback_available: false,
        id: DecisionId(43),
        player: PlayerId(2),
        authority: PlayerId(2),
        subject: PaymentSubject::ResolutionAbility(ObjectId::from_parts(19, 5)),
        sources: Vec::new(),
        special_sources: Vec::new(),
        counters: Vec::new(),
        sacrifices: Vec::new(),
        expected_revision: StateRevision(29),
        cancelable: true,
    };

    assert_eq!(
        decode_pending_payment(encode_pending_payment(&pending)).expect("resolution payment"),
        pending
    );
}

#[test]
fn pending_combat_declaration_payment_round_trips() {
    let pending = PendingManaPaymentDecision {
        id: DecisionId(47),
        player: PlayerId(1),
        authority: PlayerId(1),
        subject: PaymentSubject::CombatDeclaration,
        sources: Vec::new(),
        special_sources: Vec::new(),
        counters: Vec::new(),
        sacrifices: Vec::new(),
        expected_revision: StateRevision(31),
        cancelable: true,
        teamwork_available: false.into(),
        kicker_available: false,
        second_kicker_available: false,
        replicate_available: Vec::new(),
        bargain_available: false.into(),
        buyback_available: false,
    };

    assert_eq!(
        decode_pending_payment(encode_pending_payment(&pending)).expect("declaration payment"),
        pending
    );
}

#[test]
fn checkpoint_restores_suspended_prevention_special_action_payment() {
    let pack = CardPack::from_json_lines(PREVENTION_ACTION_CARDS).expect("prevention pack");
    let guardian = pack
        .id_for_oracle("00000000-0000-4000-8000-000000000065")
        .expect("guardian");
    let mountain = pack.id_for_oracle(MOUNTAIN).expect("mountain");
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([6; 16]),
        [17; 32],
        pack.clone(),
        [(p1, vec![guardian, mountain]), (p2, vec![mountain; 2])],
        2,
    )
    .expect("engine");
    let mut next_command = 1;

    let land = object(&engine, mountain, ZoneKind::Hand);
    commit_test_command(
        &mut engine,
        &mut next_command,
        p1,
        MagicCommand::PlayLand { object: land },
    );
    let spell = object(&engine, guardian, ZoneKind::Hand);
    let MagicOutcome::SuspendedVariables(variables) = engine.submit(
        player_meta(&engine, p1, next_command),
        MagicCommand::CastSpell { object: spell },
    ) else {
        panic!("Guardian should request X");
    };
    let MagicOutcome::Suspended(targets) = engine.submit(
        player_meta(&engine, p1, next_command),
        variables
            .choose_x(vizier_core::CheckedI64::ZERO)
            .expect("zero X"),
    ) else {
        panic!("Guardian should request a target");
    };
    let outcome = engine.submit(
        player_meta(&engine, p1, next_command),
        targets
            .choose_single(crate::Target::Player(p2))
            .expect("player target"),
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    next_command += 1;
    commit_test_command(
        &mut engine,
        &mut next_command,
        p1,
        MagicCommand::PassPriority,
    );
    commit_test_command(
        &mut engine,
        &mut next_command,
        p2,
        MagicCommand::PassPriority,
    );

    let effect = engine
        .project(p1)
        .actions
        .iter()
        .find(|offer| offer.kind == crate::VisibleActionKind::TakeSpecialAction)
        .and_then(|offer| offer.effect)
        .expect("offered special action");
    let special_meta = player_meta(&engine, p1, next_command);
    let MagicOutcome::SuspendedPayment(payment) =
        engine.submit(special_meta, MagicCommand::TakeSpecialAction { effect })
    else {
        panic!("special action should request a source payment");
    };
    assert_eq!(payment.subject, PaymentSubject::SpecialAction(effect));

    let bytes = encode_checkpoint_bytes(&engine);
    let mut restored = decode_checkpoint_bytes(&bytes, pack).expect("special-action checkpoint");
    assert_eq!(restored.state(), engine.state());
    assert_eq!(
        restored.serialization_record().in_flight,
        engine.serialization_record().in_flight
    );
    let answer = MagicCommand::ChoosePayment {
        decision_id: payment.id,
        decision_revision: payment.expected_revision,
        choice: crate::ManaPaymentChoice::auto_pay(),
    };
    let answer_meta = player_meta(&restored, p1, next_command);
    let expected = engine.submit(answer_meta, answer.clone());
    let actual = restored.submit(answer_meta, answer);
    assert!(matches!(actual, MagicOutcome::Committed(_)));
    assert_eq!(actual, expected);
    assert_eq!(restored.state(), engine.state());
    assert_eq!(restored.batches(), engine.batches());
    assert!(
        restored
            .batches()
            .last()
            .expect("special-action batch")
            .events
            .iter()
            .any(|event| matches!(
                &event.kind,
                MagicEventKind::EffectCreated(effect)
                    if matches!(effect.kind, EffectKind::Prevention(_))
            ))
    );
}

#[test]
fn pending_object_choice_and_answer_round_trip_object_identities() {
    super::proliferate::tests::proliferate_private_choice_round_trips_mixed_selection();
    let pending = PendingObjectChoiceDecision {
        id: DecisionId(47),
        player: PlayerId(2),
        authority: PlayerId(2),
        source: ObjectId::from_parts(23, 4),
        expected_revision: StateRevision(31),
        candidates: vec![ObjectId::from_parts(13, 2), ObjectId::from_parts(17, 3)],
    };
    assert_eq!(
        decode_pending_object_choice(encode_pending_object_choice(&pending))
            .expect("pending object choice"),
        pending
    );
    assert_eq!(
        decode_outcome(
            encode_outcome(&MagicOutcome::SuspendedObjectChoice(pending.clone())),
            MatchId([6; 16]),
        )
        .expect("stored object-choice outcome"),
        MagicOutcome::SuspendedObjectChoice(pending.clone())
    );

    let command = pending.choose(pending.candidates[1]).expect("candidate");
    assert_eq!(
        decode_stored_command(encode_stored_command(&command))
            .expect("stored object choice command"),
        command
    );
}

#[test]
fn pending_tap_state_and_answer_round_trip_locked_target() {
    let pending = PendingTapStateDecision {
        id: DecisionId(53),
        player: PlayerId(1),
        authority: PlayerId(1),
        source: ObjectId::from_parts(19, 2),
        target: ObjectId::from_parts(23, 4),
        expected_revision: StateRevision(37),
    };
    assert_eq!(
        decode_pending_tap_state(encode_pending_tap_state(&pending)).expect("pending tap state"),
        pending
    );
    assert_eq!(
        decode_outcome(
            encode_outcome(&MagicOutcome::SuspendedTapState(pending.clone())),
            MatchId([6; 16]),
        )
        .expect("stored tap-state outcome"),
        MagicOutcome::SuspendedTapState(pending.clone())
    );
    let command = pending.choose(false);
    assert_eq!(
        decode_stored_command(encode_stored_command(&command)).expect("stored tap-state command"),
        command
    );
}

#[test]
fn pending_basic_land_type_and_answer_round_trip() {
    let pending = PendingBasicLandTypeDecision {
        id: DecisionId(59),
        player: PlayerId(1),
        authority: PlayerId(1),
        source: ObjectId::from_parts(29, 3),
        expected_revision: StateRevision(41),
        excluded: Some(vizier_content_magic::BasicLandType::Island),
    };
    assert_eq!(
        decode_pending_basic_land_type(encode_pending_basic_land_type(&pending))
            .expect("pending basic land type"),
        pending
    );
    assert_eq!(
        decode_outcome(
            encode_outcome(&MagicOutcome::SuspendedBasicLandType(pending.clone())),
            MatchId([6; 16]),
        )
        .expect("stored basic-land-type outcome"),
        MagicOutcome::SuspendedBasicLandType(pending.clone())
    );
    let command = pending.choose(vizier_content_magic::BasicLandType::Forest);
    assert_eq!(
        decode_stored_command(encode_stored_command(&command))
            .expect("stored basic-land-type command"),
        command
    );
}

#[test]
fn pending_text_word_and_answer_round_trip() {
    let pending = PendingTextWordDecision {
        id: DecisionId(60),
        player: PlayerId(1),
        authority: PlayerId(1),
        source: ObjectId::from_parts(30, 3),
        target: ObjectId::from_parts(31, 4),
        domain: vizier_content_magic::TextWordDomain::BasicLandType,
        expected_revision: StateRevision(42),
    };
    assert_eq!(
        decode_pending_text_word(encode_pending_text_word(&pending)).expect("pending text word"),
        pending
    );
    assert_eq!(
        decode_outcome(
            encode_outcome(&MagicOutcome::SuspendedTextWord(pending.clone())),
            MatchId([6; 16]),
        )
        .expect("stored text-word outcome"),
        MagicOutcome::SuspendedTextWord(pending.clone())
    );
    let command = pending
        .choose(crate::state::TextWordSubstitution::BasicLandType {
            from: vizier_content_magic::BasicLandType::Island,
            to: vizier_content_magic::BasicLandType::Forest,
        })
        .expect("distinct words");
    assert_eq!(
        decode_stored_command(encode_stored_command(&command)).expect("stored text-word command"),
        command
    );
}

#[test]
fn pending_damage_order_and_answer_round_trip() {
    let pending = PendingDamageOrderDecision {
        id: DecisionId(61),
        player: PlayerId(1),
        authority: PlayerId(1),
        expected_revision: StateRevision(43),
        options: vec![
            PendingDamageInterceptionOption {
                id: 1,
                kind: crate::DamageInterceptionKind::Prevention,
                source: Some(ObjectId::from_parts(31, 2)),
                share: None,
            },
            PendingDamageInterceptionOption {
                id: 2,
                kind: crate::DamageInterceptionKind::Redirection,
                source: None,
                share: None,
            },
        ],
    };
    assert_eq!(
        decode_pending_damage_order(encode_pending_damage_order(&pending))
            .expect("pending damage order"),
        pending
    );
    assert_eq!(
        decode_outcome(
            encode_outcome(&MagicOutcome::SuspendedDamageOrder(pending.clone())),
            MatchId([6; 16]),
        )
        .expect("stored damage-order outcome"),
        MagicOutcome::SuspendedDamageOrder(pending.clone())
    );
    let command = pending.choose(2).expect("offered option");
    assert_eq!(
        decode_stored_command(encode_stored_command(&command))
            .expect("stored damage-order command"),
        command
    );
}

#[test]
fn replacement_group_and_discard_pending_values_and_answers_round_trip() {
    let first = ObjectId::from_parts(37, 1);
    let second = ObjectId::from_parts(41, 2);
    let replacement = PendingReplacementDecision {
        id: DecisionId(63),
        player: PlayerId(1),
        authority: PlayerId(1),
        expected_revision: StateRevision(45),
        options: vec![PendingReplacementOption {
            id: 1,
            kind: crate::ReplacementChoiceKind::SkipDraw,
            source: Some(first),
            effect: None,
        }],
    };
    assert_eq!(
        decode_pending_replacement(encode_pending_replacement(&replacement))
            .expect("pending replacement"),
        replacement
    );
    assert_eq!(
        decode_outcome(
            encode_outcome(&MagicOutcome::SuspendedReplacement(replacement.clone())),
            MatchId([6; 16]),
        )
        .expect("stored replacement outcome"),
        MagicOutcome::SuspendedReplacement(replacement.clone())
    );
    let replacement_answer = replacement.choose(0).expect("decline replacement");
    assert_eq!(
        decode_stored_command(encode_stored_command(&replacement_answer))
            .expect("stored replacement answer"),
        replacement_answer
    );

    let group = PendingObjectGroupDecision {
        id: DecisionId(65),
        player: PlayerId(1),
        authority: PlayerId(1),
        source: Some(first),
        expected_revision: StateRevision(46),
        kind: crate::ObjectGroupChoiceKind::LibrarySelection,
        minimum: 2,
        maximum: 2,
        ordered: false,
        candidates: vec![first, second],
    };
    assert_eq!(
        decode_pending_object_group(encode_pending_object_group(&group))
            .expect("pending object group"),
        group
    );
    assert_eq!(
        decode_outcome(
            encode_outcome(&MagicOutcome::SuspendedObjectGroup(group.clone())),
            MatchId([6; 16]),
        )
        .expect("stored object-group outcome"),
        MagicOutcome::SuspendedObjectGroup(group.clone())
    );
    let group_answer = group
        .choose(vec![second, first])
        .expect("valid object group");
    assert_eq!(
        decode_stored_command(encode_stored_command(&group_answer))
            .expect("stored object-group answer"),
        group_answer
    );

    let discard = PendingDiscardPlacementDecision {
        id: DecisionId(67),
        player: PlayerId(1),
        authority: PlayerId(1),
        source: Some(first),
        expected_revision: StateRevision(47),
        cards: vec![first, second],
    };
    assert_eq!(
        decode_pending_discard_placement(encode_pending_discard_placement(&discard))
            .expect("pending discard placement"),
        discard
    );
    assert_eq!(
        decode_outcome(
            encode_outcome(&MagicOutcome::SuspendedDiscardPlacement(discard.clone())),
            MatchId([6; 16]),
        )
        .expect("stored discard-placement outcome"),
        MagicOutcome::SuspendedDiscardPlacement(discard.clone())
    );
    let discard_answer = discard
        .choose(vec![second])
        .expect("valid discard placement");
    assert_eq!(
        decode_stored_command(encode_stored_command(&discard_answer))
            .expect("stored discard-placement answer"),
        discard_answer
    );
}

#[test]
fn checkpoint_restores_suspended_damage_order_and_resumes_identically() {
    let pack = CardPack::from_json_lines(DAMAGE_ORDER_CARDS).expect("damage-order pack");
    let hydra_definition = pack
        .id_for_oracle("00000000-0000-4000-8000-000000000071")
        .expect("Hydra");
    let spark_definition = pack
        .id_for_oracle("00000000-0000-4000-8000-000000000072")
        .expect("Spark");
    let mountain = pack.id_for_oracle(MOUNTAIN).expect("Mountain");
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut engine = MagicEngine::new_shuffled_playtest_match(
        MatchId([6; 16]),
        [29; 32],
        pack.clone(),
        [
            (p1, vec![hydra_definition, mountain]),
            (p2, vec![spark_definition, spark_definition]),
        ],
        2,
    )
    .expect("engine");
    let mut next_command = 1;
    commit_test_command(
        &mut engine,
        &mut next_command,
        p1,
        MagicCommand::KeepOpeningHand,
    );
    commit_test_command(
        &mut engine,
        &mut next_command,
        p2,
        MagicCommand::KeepOpeningHand,
    );
    while engine.project(p1).turn.phase != PhaseKind::PrecombatMain
        || engine.project(p1).turn.step.is_some()
    {
        let holder = engine
            .project(p1)
            .priority
            .holder
            .expect("priority before main phase");
        commit_test_command(
            &mut engine,
            &mut next_command,
            holder,
            MagicCommand::PassPriority,
        );
    }
    let hydra = object(&engine, hydra_definition, ZoneKind::Hand);
    let cast_meta = player_meta(&engine, p1, next_command);
    let cast_outcome = engine.submit(cast_meta, MagicCommand::CastSpell { object: hydra });
    let MagicOutcome::SuspendedVariables(variables) = cast_outcome else {
        panic!("Hydra X decision: {cast_outcome:?}");
    };
    assert!(matches!(
        engine.submit(
            cast_meta,
            variables
                .choose_x(vizier_core::CheckedI64::new(1))
                .expect("X equals one"),
        ),
        MagicOutcome::Committed(_)
    ));
    next_command += 1;
    commit_test_command(
        &mut engine,
        &mut next_command,
        p1,
        MagicCommand::PassPriority,
    );
    commit_test_command(
        &mut engine,
        &mut next_command,
        p2,
        MagicCommand::PassPriority,
    );
    let hydra = object(&engine, hydra_definition, ZoneKind::Battlefield);
    commit_test_command(
        &mut engine,
        &mut next_command,
        p1,
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source: hydra,
                ability_ordinal: 2,
            },
        },
    );
    commit_test_command(
        &mut engine,
        &mut next_command,
        p1,
        MagicCommand::PassPriority,
    );
    commit_test_command(
        &mut engine,
        &mut next_command,
        p2,
        MagicCommand::PassPriority,
    );
    commit_test_command(
        &mut engine,
        &mut next_command,
        p1,
        MagicCommand::PassPriority,
    );
    let spark = object(&engine, spark_definition, ZoneKind::Hand);
    let MagicOutcome::Suspended(targets) = engine.submit(
        player_meta(&engine, p2, next_command),
        MagicCommand::CastSpell { object: spark },
    ) else {
        panic!("Spark target decision");
    };
    assert!(matches!(
        engine.submit(
            player_meta(&engine, p2, next_command),
            targets
                .choose_single(crate::Target::Object(hydra))
                .expect("Hydra target"),
        ),
        MagicOutcome::Committed(_)
    ));
    next_command += 1;
    commit_test_command(
        &mut engine,
        &mut next_command,
        p2,
        MagicCommand::PassPriority,
    );
    let answer_meta = player_meta(&engine, p1, next_command);
    let MagicOutcome::SuspendedDamageOrder(pending) =
        engine.submit(answer_meta, MagicCommand::PassPriority)
    else {
        panic!("damage-order decision");
    };
    let bytes = encode_checkpoint_bytes(&engine);
    let mut restored = decode_checkpoint_bytes(&bytes, pack).expect("damage-order checkpoint");
    assert_eq!(restored.state(), engine.state());
    assert_eq!(
        restored.serialization_record().in_flight,
        engine.serialization_record().in_flight
    );
    let answer = pending.choose(pending.options[0].id).expect("first option");
    let expected = engine.submit(answer_meta, answer.clone());
    let actual = restored.submit(answer_meta, answer);
    assert!(matches!(actual, MagicOutcome::Committed(_)));
    assert_eq!(actual, expected);
    assert_eq!(restored.state(), engine.state());
    assert_eq!(restored.batches(), engine.batches());
}

#[test]
fn in_flight_resolution_payment_round_trips_decision_player() {
    let pack = fixture_pack();
    let bolt = pack.id_for_oracle(BOLT).expect("bolt");
    let mountain = pack.id_for_oracle(MOUNTAIN).expect("mountain");
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([6; 16]),
        [1; 32],
        pack,
        [
            (PlayerId(1), vec![bolt, mountain]),
            (PlayerId(2), vec![bolt, mountain]),
        ],
        2,
    )
    .expect("engine");
    let land = object(&engine, mountain, ZoneKind::Hand);
    assert!(matches!(
        engine.submit(meta(&engine, 1), MagicCommand::PlayLand { object: land }),
        MagicOutcome::Committed(_)
    ));
    let spell = object(&engine, bolt, ZoneKind::Hand);
    assert!(matches!(
        engine.submit(meta(&engine, 2), MagicCommand::CastSpell { object: spell }),
        MagicOutcome::Suspended(_)
    ));
    let mut expected = engine
        .serialization_record()
        .in_flight
        .expect("in-flight cast");
    expected.subject = InFlightSubject::ResolutionAbility(ObjectId::from_parts(23, 7));
    expected.decision_player = PlayerId(2);

    let decoded = decode_in_flight(encode_in_flight(&expected), MatchId([6; 16]))
        .expect("in-flight resolution payment");

    assert_eq!(decoded, expected);
    split_tests::assert_chosen_split_face_round_trips_in_pending_cast();
}

#[test]
fn in_flight_resolution_variables_round_trip_amount_range() {
    let pack = fixture_pack();
    let bolt = pack.id_for_oracle(BOLT).expect("bolt");
    let mountain = pack.id_for_oracle(MOUNTAIN).expect("mountain");
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([6; 16]),
        [1; 32],
        pack,
        [
            (PlayerId(1), vec![bolt, mountain]),
            (PlayerId(2), vec![bolt, mountain]),
        ],
        2,
    )
    .expect("engine");
    let land = object(&engine, mountain, ZoneKind::Hand);
    assert!(matches!(
        engine.submit(meta(&engine, 1), MagicCommand::PlayLand { object: land }),
        MagicOutcome::Committed(_)
    ));
    let spell = object(&engine, bolt, ZoneKind::Hand);
    assert!(matches!(
        engine.submit(meta(&engine, 2), MagicCommand::CastSpell { object: spell }),
        MagicOutcome::Suspended(_)
    ));
    let mut expected = engine
        .serialization_record()
        .in_flight
        .expect("in-flight cast");
    expected.subject = InFlightSubject::ResolutionAbility(ObjectId::from_parts(29, 3));
    expected.decision_player = PlayerId(2);
    expected.stage = InFlightStage::Variables {
        variables: vec![PendingVariable {
            allowed_values: vec![0.into(), 4.into(), 7.into()],
            id: crate::state::VariableId(0),
            minimum: 0_i64.into(),
            maximum: 7_i64.into(),
        }],
        choices: crate::state::StackChoices::default(),
    };

    let decoded = decode_in_flight(encode_in_flight(&expected), MatchId([6; 16]))
        .expect("in-flight resolution variables");

    assert_eq!(decoded, expected);
}

#[test]
fn in_flight_resolution_object_choice_round_trips_candidates() {
    let pack = fixture_pack();
    let bolt = pack.id_for_oracle(BOLT).expect("bolt");
    let mountain = pack.id_for_oracle(MOUNTAIN).expect("mountain");
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([6; 16]),
        [1; 32],
        pack,
        [
            (PlayerId(1), vec![bolt, mountain]),
            (PlayerId(2), vec![bolt, mountain]),
        ],
        2,
    )
    .expect("engine");
    let land = object(&engine, mountain, ZoneKind::Hand);
    assert!(matches!(
        engine.submit(meta(&engine, 1), MagicCommand::PlayLand { object: land }),
        MagicOutcome::Committed(_)
    ));
    let spell = object(&engine, bolt, ZoneKind::Hand);
    assert!(matches!(
        engine.submit(meta(&engine, 2), MagicCommand::CastSpell { object: spell }),
        MagicOutcome::Suspended(_)
    ));
    let mut expected = engine
        .serialization_record()
        .in_flight
        .expect("in-flight cast");
    expected.subject = InFlightSubject::ResolutionAbility(ObjectId::from_parts(31, 2));
    expected.decision_player = PlayerId(2);
    expected.stage = InFlightStage::ObjectChoice {
        candidates: vec![ObjectId::from_parts(37, 1), ObjectId::from_parts(41, 5)],
        chosen: Vec::new(),
    };

    let decoded = decode_in_flight(encode_in_flight(&expected), MatchId([6; 16]))
        .expect("in-flight resolution object choice");

    assert_eq!(decoded, expected);
}

#[test]
fn in_flight_turn_untap_round_trips_source_and_candidates() {
    let pack = fixture_pack();
    let bolt = pack.id_for_oracle(BOLT).expect("bolt");
    let mountain = pack.id_for_oracle(MOUNTAIN).expect("mountain");
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([6; 16]),
        [1; 32],
        pack,
        [
            (PlayerId(1), vec![bolt, mountain]),
            (PlayerId(2), vec![bolt, mountain]),
        ],
        2,
    )
    .expect("engine");
    let land = object(&engine, mountain, ZoneKind::Hand);
    assert!(matches!(
        engine.submit(meta(&engine, 1), MagicCommand::PlayLand { object: land }),
        MagicOutcome::Committed(_)
    ));
    let spell = object(&engine, bolt, ZoneKind::Hand);
    assert!(matches!(
        engine.submit(meta(&engine, 2), MagicCommand::CastSpell { object: spell }),
        MagicOutcome::Suspended(_)
    ));
    let mut expected = engine
        .serialization_record()
        .in_flight
        .expect("in-flight cast");
    expected.subject = InFlightSubject::TurnUntap(ObjectId::from_parts(43, 2));
    expected.decision_player = PlayerId(2);
    expected.stage = InFlightStage::ObjectChoice {
        candidates: vec![ObjectId::from_parts(47, 1), ObjectId::from_parts(53, 4)],
        chosen: vec![ObjectId::from_parts(41, 3)],
    };

    let decoded = decode_in_flight(encode_in_flight(&expected), MatchId([6; 16]))
        .expect("in-flight turn untap");

    assert_eq!(decoded, expected);
}

#[test]
fn in_flight_replacement_group_and_discard_stages_round_trip() {
    let pack = fixture_pack();
    let bolt = pack.id_for_oracle(BOLT).expect("bolt");
    let engine = MagicEngine::new_with_opening_hands(
        MatchId([6; 16]),
        [1; 32],
        pack,
        [(PlayerId(1), vec![bolt]), (PlayerId(2), vec![bolt])],
        1,
    )
    .expect("engine");
    let first = ObjectId::from_parts(47, 1);
    let second = ObjectId::from_parts(53, 2);

    let mut replacement = InFlightAction::for_replacement_choice(
        engine.state(),
        meta(&engine, 1),
        PlayerId(1),
        InFlightSubject::TurnBoundary,
        crate::RuleReplacementProposal::Turn {
            player: PlayerId(1),
            extra_turn: true,
            occurrence: 0,
            source: Some(crate::state::ObjectReference::Live(first)),
        },
        vec![PendingReplacementOption {
            id: 1,
            kind: crate::ReplacementChoiceKind::SkipTurn,
            source: Some(first),
            effect: None,
        }],
    )
    .expect("replacement in-flight");
    if let crate::InFlightStage::ReplacementChoice { proposal, .. } = &mut replacement.stage {
        replacement
            .rule_replacement_selections
            .push(crate::RuleReplacementSelection {
                proposal: proposal.clone(),
                applied_program: None,
                selected: Some(PendingReplacementOption {
                    id: 1,
                    kind: crate::ReplacementChoiceKind::SkipTurn,
                    source: Some(first),
                    effect: None,
                }),
            });
    }
    assert_eq!(
        decode_in_flight(encode_in_flight(&replacement), MatchId([6; 16]))
            .expect("replacement in-flight"),
        replacement
    );

    let mut group = InFlightAction::for_object_group_choice(
        engine.state(),
        meta(&engine, 1),
        PlayerId(1),
        InFlightSubject::TurnBoundary,
        crate::ObjectGroupChoiceSpec {
            source: Some(first),
            kind: crate::ObjectGroupChoiceKind::CleanupDiscard,
            minimum: 2,
            maximum: 2,
            ordered: false,
            candidates: vec![first, second],
        },
    )
    .expect("object group in-flight");
    group
        .select_object_group(vec![first, second])
        .expect("stored object group selection");
    assert_eq!(
        decode_in_flight(encode_in_flight(&group), MatchId([6; 16]))
            .expect("object group in-flight"),
        group
    );

    let mut discard = InFlightAction::for_discard_placement_choice(
        engine.state(),
        meta(&engine, 1),
        PlayerId(1),
        InFlightSubject::TurnBoundary,
        Some(first),
        vec![first, second],
    )
    .expect("discard placement in-flight");
    discard
        .select_discard_placement(vec![second, first])
        .expect("stored discard placement selection");
    assert_eq!(
        decode_in_flight(encode_in_flight(&discard), MatchId([6; 16]))
            .expect("discard placement in-flight"),
        discard
    );
}

#[test]
fn checkpoint_restores_suspended_activated_ability_targeting() {
    let pack = CardPack::from_json_lines(ACTIVATED_CARDS).expect("activated pack");
    let device = pack.id_for_oracle(PINGER).expect("device");
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([6; 16]),
        [11; 32],
        pack.clone(),
        [(p1, vec![device]), (p2, vec![device])],
        1,
    )
    .expect("engine");
    let spell = object(&engine, device, ZoneKind::Hand);
    assert!(matches!(
        engine.submit(meta(&engine, 1), MagicCommand::CastSpell { object: spell }),
        MagicOutcome::Committed(_)
    ));
    assert!(matches!(
        engine.submit(meta(&engine, 2), MagicCommand::PassPriority),
        MagicOutcome::Committed(_)
    ));
    let resolution = engine.submit(player_meta(&engine, p2, 3), MagicCommand::PassPriority);
    assert!(
        matches!(resolution, MagicOutcome::Committed(_)),
        "{resolution:?}"
    );
    let source = object(&engine, device, ZoneKind::Battlefield);
    let activation = crate::AbilityActivation {
        source,
        ability_ordinal: 0,
    };
    let activation_outcome = engine.submit(
        meta(&engine, 4),
        MagicCommand::ActivateAbility { activation },
    );
    let MagicOutcome::Suspended(decision) = activation_outcome else {
        panic!("activation should suspend for a target: {activation_outcome:?}");
    };

    let bytes = encode_checkpoint_bytes(&engine);
    let mut restored = decode_checkpoint_bytes(&bytes, pack).expect("checkpoint");
    assert_eq!(
        restored.serialization_record(),
        engine.serialization_record()
    );
    let choice = decision
        .choose_single(crate::Target::Player(p2))
        .expect("legal target");
    let expected = engine.submit(meta(&engine, 4), choice.clone());
    let actual = restored.submit(meta(&restored, 4), choice);
    assert!(matches!(actual, MagicOutcome::Committed(_)));
    assert_eq!(actual, expected);
    assert_eq!(restored.state(), engine.state());
}

#[test]
fn checkpoint_restores_spell_mode_selection_before_targeting() {
    let pack = CardPack::from_json_lines(MODAL_CARD).expect("modal pack");
    let salve = pack
        .id_for_oracle("00000000-0000-4000-8000-000000000064")
        .expect("salve");
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([6; 16]),
        [14; 32],
        pack.clone(),
        [(p1, vec![salve]), (p2, vec![salve])],
        1,
    )
    .expect("engine");
    let spell = object(&engine, salve, ZoneKind::Hand);
    let outcome = engine.submit(meta(&engine, 1), MagicCommand::CastSpell { object: spell });
    let MagicOutcome::SuspendedModes(decision) = outcome else {
        panic!("cast should suspend for a mode: {outcome:?}");
    };

    let bytes = encode_checkpoint_bytes(&engine);
    let mut restored = decode_checkpoint_bytes(&bytes, pack).expect("checkpoint");
    assert_eq!(
        restored.serialization_record(),
        engine.serialization_record()
    );
    let choice = decision
        .choose_one(crate::state::ModeId(2))
        .expect("prevention mode");
    let expected = engine.submit(meta(&engine, 1), choice.clone());
    let actual = restored.submit(meta(&restored, 1), choice);
    assert_eq!(actual, expected);
    let MagicOutcome::Suspended(targets) = actual else {
        panic!("chosen mode should suspend for its target: {actual:?}");
    };
    let target = targets
        .choose_single(crate::Target::Player(p2))
        .expect("player target");
    assert_eq!(
        restored.submit(meta(&restored, 1), target.clone()),
        engine.submit(meta(&engine, 1), target)
    );
    assert_eq!(restored.state(), engine.state());
}

#[test]
fn checkpoint_restores_a_pending_resolution_object_choice() {
    let pack = CardPack::from_json_lines(OBJECT_CHOICE_CARDS).expect("object-choice pack");
    let source_definition = pack.id_for_oracle(HUNGRY_CREATURE).expect("source");
    let fodder_definition = pack.id_for_oracle(FODDER).expect("fodder");
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let first_deck = std::iter::repeat_n(fodder_definition, 8)
        .chain([source_definition, fodder_definition])
        .collect::<Vec<_>>();
    let second_deck = std::iter::repeat_n(fodder_definition, 10).collect::<Vec<_>>();
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([6; 16]),
        [13; 32],
        pack.clone(),
        [(p1, first_deck), (p2, second_deck)],
        2,
    )
    .expect("engine");
    let mut next_command = 1;

    let source = object(&engine, source_definition, ZoneKind::Hand);
    commit_test_command(
        &mut engine,
        &mut next_command,
        p1,
        MagicCommand::CastSpell { object: source },
    );
    commit_test_command(
        &mut engine,
        &mut next_command,
        p1,
        MagicCommand::PassPriority,
    );
    commit_test_command(
        &mut engine,
        &mut next_command,
        p2,
        MagicCommand::PassPriority,
    );
    let fodder = object(&engine, fodder_definition, ZoneKind::Hand);
    commit_test_command(
        &mut engine,
        &mut next_command,
        p1,
        MagicCommand::CastSpell { object: fodder },
    );
    commit_test_command(
        &mut engine,
        &mut next_command,
        p1,
        MagicCommand::PassPriority,
    );
    commit_test_command(
        &mut engine,
        &mut next_command,
        p2,
        MagicCommand::PassPriority,
    );

    finish_current_turn(&mut engine, &mut next_command);
    finish_current_turn(&mut engine, &mut next_command);
    assert_eq!(engine.project(p1).turn.active_player, Some(p1));
    commit_test_command(
        &mut engine,
        &mut next_command,
        p1,
        MagicCommand::PassPriority,
    );
    let outcome = engine.submit(
        player_meta(&engine, p2, next_command),
        MagicCommand::PassPriority,
    );
    let MagicOutcome::SuspendedObjectChoice(decision) = outcome else {
        panic!("object choice: {outcome:?}")
    };
    assert_eq!(decision.player, p1);
    assert_eq!(decision.candidates.len(), 1);

    let bytes = encode_checkpoint_bytes(&engine);
    let mut restored = decode_checkpoint_bytes(&bytes, pack).expect("object-choice checkpoint");
    assert_eq!(
        restored.serialization_record(),
        engine.serialization_record()
    );
    let answer = decision
        .choose(decision.candidates[0])
        .expect("eligible creature");
    let command_id = engine.pending_command_id().expect("pending command").0;
    let expected_meta = player_meta(&engine, p1, command_id);
    let actual_meta = player_meta(&restored, p1, command_id);
    let expected = engine.submit(expected_meta, answer.clone());
    let actual = restored.submit(actual_meta, answer.clone());
    assert!(matches!(actual, MagicOutcome::Committed(_)), "{actual:?}");
    assert_eq!(actual, expected);
    assert_eq!(restored.state(), engine.state());
    assert_eq!(restored.batches(), engine.batches());
    assert_eq!(restored.submit(actual_meta, answer), actual);
}

#[test]
fn checkpoint_restores_the_setup_shuffle_event_prefix() {
    let pack = fixture_pack();
    let mountain = pack.id_for_oracle(MOUNTAIN).expect("mountain");
    let bolt = pack.id_for_oracle(BOLT).expect("bolt");
    let deck = (0..10)
        .map(|index| if index % 2 == 0 { mountain } else { bolt })
        .collect::<Vec<_>>();
    let engine = MagicEngine::new_shuffled_complete_match(
        MatchId(*b"checkpoint-shuf1"),
        [4; 32],
        pack.clone(),
        [(PlayerId(1), deck.clone()), (PlayerId(2), deck)],
        3,
    )
    .expect("shuffled match");

    let restored = decode_checkpoint_bytes(&encode_checkpoint_bytes(&engine), pack)
        .expect("shuffle checkpoint");
    assert_eq!(restored.state(), engine.state());
    assert_eq!(restored.batches(), engine.batches());
    assert_eq!(
        restored.serialization_record(),
        engine.serialization_record()
    );
}

#[test]
fn checkpoint_restores_suspended_decision_and_idempotency() {
    madness_tests::priority_pass_cannot_forge_hand_cast_using_an_object_election();
    let pack = fixture_pack();
    let mountain = pack.id_for_oracle(MOUNTAIN).expect("mountain");
    let bolt = pack.id_for_oracle(BOLT).expect("bolt");
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([6; 16]),
        [1; 32],
        pack.clone(),
        [
            (PlayerId(1), vec![bolt, mountain]),
            (PlayerId(2), vec![mountain, mountain]),
        ],
        2,
    )
    .expect("engine");

    let land = object(&engine, mountain, ZoneKind::Hand);
    assert!(matches!(
        engine.submit(meta(&engine, 1), MagicCommand::PlayLand { object: land }),
        MagicOutcome::Committed(_)
    ));
    let spell = object(&engine, bolt, ZoneKind::Hand);
    let MagicOutcome::Suspended(pending) =
        engine.submit(meta(&engine, 2), MagicCommand::CastSpell { object: spell })
    else {
        panic!("cast should suspend");
    };

    let target_meta = meta(&engine, 2);
    let target = pending
        .choose_single(Target::Player(PlayerId(2)))
        .expect("legal target");
    let MagicOutcome::SuspendedPayment(payment) = engine.submit(target_meta, target) else {
        panic!("targeted cast should request mana payment");
    };

    let bytes = encode_checkpoint_bytes(&engine);
    let checkpoint = private::PrivateCheckpoint::decode(bytes.as_slice()).expect("wire checkpoint");
    assert_pending_flow_scope(&checkpoint, &pack);
    let mut corrupt_history = checkpoint.clone();
    corrupt_history.batches[0]
        .state_hash
        .as_mut()
        .expect("batch state hash")
        .value[0] ^= 1;
    let Err(error) = decode_checkpoint_bytes(&corrupt_history.encode_to_vec(), pack.clone()) else {
        panic!("corrupt retained history was accepted");
    };
    assert_eq!(
        (error.kind, error.field),
        (crate::WireErrorKind::ReplayMismatch, "checkpoint.batches")
    );
    let mut missing_initial = checkpoint.clone();
    missing_initial.initial_state = None;
    let Err(error) = decode_checkpoint_bytes(&missing_initial.encode_to_vec(), pack.clone()) else {
        panic!("missing initial state was accepted");
    };
    assert_eq!(error.kind, crate::WireErrorKind::MissingField);
    for field in 0..12 {
        let mut corrupt = checkpoint.clone();
        if field == 11 {
            corrupt.in_flight = None;
            assert!(
                decode_checkpoint_bytes(&corrupt.encode_to_vec(), pack.clone()).is_err(),
                "missing in-flight record"
            );
            continue;
        }
        let in_flight = corrupt.in_flight.as_mut().expect("in-flight cast");
        match field {
            0 => {
                in_flight
                    .meta
                    .as_mut()
                    .and_then(|meta| meta.actor.as_mut())
                    .expect("actor")
                    .value += 1;
            }
            1 => {
                let Some(private::in_flight_action::Subject::Cast(object)) =
                    in_flight.subject.as_mut()
                else {
                    panic!("expected suspended cast");
                };
                object.generation += 1;
            }
            2 => {
                in_flight
                    .decision_revision
                    .as_mut()
                    .expect("decision revision")
                    .value += 1;
            }
            3 => in_flight.base_event.as_mut().expect("base event").value += 1,
            4 => {
                in_flight
                    .base_transaction
                    .as_mut()
                    .expect("base transaction")
                    .value += 1;
            }
            5 => {
                in_flight
                    .base_event_chain_hash
                    .as_mut()
                    .expect("chain hash")
                    .value[0] ^= 1;
            }
            6 => {
                in_flight
                    .base_state_hash
                    .as_mut()
                    .expect("state hash")
                    .value[0] ^= 1;
            }
            7 => in_flight.rng_checkpoint.as_mut().expect("RNG").stream += 1,
            8 => in_flight.resume_hash.as_mut().expect("resume hash").value[0] ^= 1,
            9 => in_flight.stage = None,
            10 => {
                in_flight
                    .decision_player
                    .as_mut()
                    .expect("decision player")
                    .value += 1;
            }
            _ => unreachable!(),
        }
        assert!(
            decode_checkpoint_bytes(&corrupt.encode_to_vec(), pack.clone()).is_err(),
            "in-flight field {field}"
        );
    }
    let mut restored = decode_checkpoint_bytes(&bytes, pack).expect("checkpoint");
    assert_eq!(restored.state(), engine.state());
    assert_eq!(
        restored.serialization_record().in_flight,
        engine.serialization_record().in_flight
    );
    let answer_meta = meta(&restored, 2);
    let answer = MagicCommand::ChoosePayment {
        decision_id: payment.id,
        decision_revision: payment.expected_revision,
        choice: crate::ManaPaymentChoice::Pay(crate::PaymentSelection {
            sources: vec![payment.sources[0]],
            ..crate::PaymentSelection::default()
        }),
    };
    let mut uninterrupted = engine;
    let expected = uninterrupted.submit(answer_meta, answer.clone());
    let actual = restored.submit(answer_meta, answer.clone());
    assert!(matches!(actual, MagicOutcome::Committed(_)));
    assert_eq!(actual, expected);
    assert_eq!(restored.state(), uninterrupted.state());
    assert_eq!(restored.batches(), uninterrupted.batches());
    assert_eq!(restored.submit(answer_meta, answer), actual);
}

include!("checkpoint_restore_tests.rs");

#[path = "checkpoint_snow_mana_tests.rs"]
mod snow_mana;

#[path = "checkpoint_conditional_duration_tests.rs"]
mod conditional_duration_tests;
