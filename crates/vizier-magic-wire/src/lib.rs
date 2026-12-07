//! Protobuf adapters for the MTG domain and private persistence records.

pub use vizier_magic::*;
pub use wire::{
    DecodedPlayerViewHistory, MAXIMUM_PLAYER_VIEW_BYTES, PLAYER_VIEW_SCHEMA_VERSION,
    PRESENTED_PLAYER_VIEW_SCHEMA_VERSION, PlayerViewCodecError, PlayerViewPresentation,
    ViewCardPrinting, ViewParticipantPresentation, decode_player_view,
    decode_player_view_with_history, decode_presented_player_view,
    decode_presented_player_view_history_input, decode_presented_player_view_with_history,
    encode_player_view, encode_presented_player_view,
};
pub use wire::{
    MAXIMUM_RECIPIENT_HISTORY_BYTES, RECIPIENT_HISTORY_CODEC_VERSION, RecipientHistoryCodecError,
    apply_recipient_history_batch, decode_recipient_history_checkpoint,
    encode_recipient_history_batch, encode_recipient_history_checkpoint,
};
pub use wire::{
    bind_payment_counter_payments, bind_payment_floating_assignments, bind_payment_triggered_mana,
    bind_prospective_mana_payment, decode_value_selection, encode_prospective_mana_pick,
    encode_value_selection,
};

pub use wire::{
    MAXIMUM_RECIPIENT_CHECKPOINT_BYTES, RECIPIENT_CHECKPOINT_ENVELOPE_VERSION,
    RECIPIENT_RIGHTS_CODEC_VERSION, RecipientCapabilities, RecipientCheckpointCodecError,
    RecipientFamily, decode_recipient_checkpoint, encode_recipient_checkpoint,
};
pub use wire::{
    MAXIMUM_RECIPIENT_GRAPH_BYTES, RECIPIENT_GRAPH_CODEC_VERSION, decode_reference_graph,
    encode_reference_graph,
};
pub use wire::{
    MAXIMUM_RECIPIENT_KNOWLEDGE_BYTES, RECIPIENT_KNOWLEDGE_CODEC_VERSION,
    RecipientKnowledgeCodecError, decode_recipient_knowledge, encode_recipient_knowledge,
};
pub use wire::{
    MAXIMUM_RECIPIENT_SEARCH_PREFIX, MAXIMUM_RECIPIENT_SEARCH_REQUEST_BYTES,
    RECIPIENT_SEARCH_REQUEST_VERSION, RecipientSearchRequest, decode_recipient_search_request,
    encode_recipient_search_request,
};
pub use wire::{
    SimulationDeclaredPrior, decode_simulation_decklists, decode_simulation_prior,
    encode_simulation_decklists, encode_simulation_prior,
};
#[doc(hidden)]
pub use wire::{decode_evaluation_continuation, encode_evaluation_continuation};
pub use wire::{
    decode_recipient_action, decode_recipient_payment_report, encode_recipient_action,
    encode_recipient_payment_report,
};

#[cfg(test)]
mod legend_wire_support;
#[cfg(any(test, feature = "conformance"))]
mod scenario;
#[cfg(any(test, feature = "conformance"))]
mod scenario_error;
mod wire;

pub use wire::{
    MAXIMUM_ANALYSIS_OBSERVATION_BYTES, MAXIMUM_ANALYSIS_QUERY_BYTES, SimulationSearchRequest,
    decode_combat_observation, decode_combat_query, decode_decision_search_response,
    decode_simulation_hypothesis, decode_simulation_observation, decode_simulation_search_request,
    decode_simulation_search_response, encode_combat_observation, encode_combat_query,
    encode_combat_query_result, encode_decision_search_response, encode_simulation_hypothesis,
    encode_simulation_observation, encode_simulation_search_request,
    encode_simulation_search_response,
};

#[cfg(any(test, feature = "conformance"))]
pub use scenario::{MagicScenarioFailure, MagicScenarioReport, run_text_scenario};
#[cfg(any(test, feature = "conformance"))]
pub use scenario_error::ScenarioError;
pub use wire::{
    EncodedPendingDecision, MTG_HASH_PROFILE, MTG_WIRE_SCHEMA_VERSION, PROJECTION_EPOCH_INITIAL,
    WireError, WireErrorKind, decode_basic_land_type_selection, decode_checkpoint_bytes,
    decode_command, decode_committed_batch, decode_component_selection,
    decode_damage_interception_selection, decode_discard_placement_selection,
    decode_mode_selection, decode_object_group_selection, decode_object_selection,
    decode_proliferate_selection, decode_replacement_selection, decode_replay_bytes,
    decode_snapshot_bytes, decode_stored_command, decode_tap_state_selection,
    decode_target_selection, decode_text_word_substitution_selection,
    decode_trigger_order_selection, decode_variable_selection, decode_venture_selection,
    decode_view, encode_analysis_observation, encode_basic_land_type_selection,
    encode_boundary_stage, encode_checkpoint_bytes, encode_command, encode_committed_batch,
    encode_compacted_checkpoint_bytes, encode_component_selection,
    encode_damage_interception_selection, encode_discard_placement_selection,
    encode_mode_selection, encode_object_group_selection, encode_object_selection,
    encode_pending_decision, encode_proliferate_selection, encode_replacement_selection,
    encode_replay_bytes, encode_snapshot_bytes, encode_stored_command, encode_tap_state_selection,
    encode_target_selection, encode_text_word_substitution_selection,
    encode_trigger_order_selection, encode_variable_selection, encode_venture_selection,
    encode_view,
};

/// Rule 704.5j checkpoints restore the pending survivor choice exactly.
#[cfg(test)]
#[test]
fn legend_checkpoint_restores_every_choice() {
    use legend_wire_support as support;
    use vizier_core::PlayerId;

    for scenario in [
        support::duplicate_legend_choice(31),
        support::copy_legend_choice(32),
    ] {
        let support::LegendScenario {
            mut engine,
            pack,
            pending,
            ..
        } = scenario;
        let bytes = encode_checkpoint_bytes(&engine);
        let mut restored =
            decode_checkpoint_bytes(&bytes, pack.clone()).expect("legend checkpoint");
        let compact =
            encode_compacted_checkpoint_bytes(&engine).expect("compact legend checkpoint");
        let mut compact_restored =
            decode_checkpoint_bytes(&compact, pack.clone()).expect("compact legend restore");
        assert_eq!(compact_restored.state(), engine.state());
        assert_eq!(
            compact_restored.project(PlayerId(1)),
            engine.project(PlayerId(1))
        );
        assert_eq!(
            restored.serialization_record(),
            engine.serialization_record()
        );
        assert_eq!(
            restored.pending_object_choice_decision(),
            Some(pending.clone())
        );
        assert!(
            matches!(
                encode_pending_decision(&MagicOutcome::SuspendedObjectChoice(pending.clone())),
                Some(EncodedPendingDecision::ObjectChoice(_))
            ),
            "the survivor choice uses the published object-choice decision"
        );

        let survivor = pending.candidates[1];
        let answer = pending.choose(survivor).expect("legal survivor");
        let expected = engine.submit(support::decision_meta(&engine, PlayerId(1)), answer.clone());
        let compact_actual = compact_restored.submit(
            support::decision_meta(&compact_restored, PlayerId(1)),
            answer.clone(),
        );
        let actual = restored.submit(support::decision_meta(&restored, PlayerId(1)), answer);
        assert!(matches!(actual, MagicOutcome::Committed(_)), "{actual:?}");
        assert_eq!(actual, expected);
        assert_eq!(compact_actual, expected);
        assert_eq!(compact_restored.state(), engine.state());
        assert_eq!(restored.state(), engine.state());
        assert_eq!(restored.batches(), engine.batches());
        assert!(
            engine.pending_object_choice_decision().is_none(),
            "the answered group leaves no further legend-rule choice"
        );
        for oracle in [support::BARKTOOTH, support::KASIMIR, support::CLONE] {
            assert!(
                support::objects_in(&engine, &pack, crate::state::ZoneKind::Battlefield, oracle,)
                    .len()
                    <= 1,
                "one survivor per legendary name remains"
            );
        }
        assert!(
            support::objects_in(
                &engine,
                &pack,
                crate::state::ZoneKind::Battlefield,
                support::BARKTOOTH,
            )
            .contains(&survivor)
                || support::objects_in(
                    &engine,
                    &pack,
                    crate::state::ZoneKind::Battlefield,
                    support::KASIMIR,
                )
                .contains(&survivor)
                || support::objects_in(
                    &engine,
                    &pack,
                    crate::state::ZoneKind::Battlefield,
                    support::CLONE,
                )
                .contains(&survivor),
            "the chosen permanent survives"
        );
    }
}

/// A legend-rule game agrees across live, restore and replay paths.
#[cfg(test)]
#[test]
fn legend_live_checked_restore_and_replay_agree() {
    use legend_wire_support as support;
    use vizier_core::PlayerId;

    let support::LegendScenario {
        mut engine,
        pack,
        pending,
        mut next_command,
    } = support::duplicate_legend_choice(33);
    let survivor = pending.candidates[0];
    let departing = pending.candidates[1];
    let outcome = engine.submit(
        support::decision_meta(&engine, PlayerId(1)),
        pending.choose(survivor).expect("legal survivor"),
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    let remaining = support::objects_in(
        &engine,
        &pack,
        crate::state::ZoneKind::Battlefield,
        support::BARKTOOTH,
    );
    assert_eq!(remaining, vec![survivor]);
    assert!(!remaining.contains(&departing));

    // Committed events replay through the production reducer.
    let record = engine.serialization_record();
    let replayed = MagicEngine::production_replay(record.initial_state.clone(), engine.batches())
        .expect("legend replay");
    assert_eq!(&replayed, engine.state());

    assert!(!engine.project(PlayerId(1)).history.is_empty());
    let compact = encode_compacted_checkpoint_bytes(&engine).expect("compact history checkpoint");
    let compact_restored =
        decode_checkpoint_bytes(&compact, pack.clone()).expect("compact history restore");
    assert_eq!(compact_restored.state(), engine.state());
    assert_eq!(
        compact_restored.project(PlayerId(1)),
        engine.project(PlayerId(1))
    );

    // A checkpoint taken after the answer restores the same engine, and both
    // continue identically.
    let bytes = encode_checkpoint_bytes(&engine);
    let mut restored =
        decode_checkpoint_bytes(&bytes, pack.clone()).expect("post-answer checkpoint");
    assert_eq!(
        restored.serialization_record(),
        engine.serialization_record()
    );
    let mut mirrored = next_command;
    support::commit(
        &mut engine,
        PlayerId(1),
        &mut next_command,
        MagicCommand::PassPriority,
    );
    support::commit(
        &mut restored,
        PlayerId(1),
        &mut mirrored,
        MagicCommand::PassPriority,
    );
    assert_eq!(restored.state(), engine.state());
    assert_eq!(restored.batches(), engine.batches());
    let restored_record = restored.serialization_record();
    assert_eq!(
        MagicEngine::production_replay(restored_record.initial_state.clone(), restored.batches())
            .expect("restored replay"),
        *engine.state()
    );
}

/// Old and malformed legend-rule checkpoints fail closed.
#[cfg(test)]
#[test]
fn legend_versions_reject_old_and_malformed_checkpoints() {
    use legend_wire_support as support;
    use prost::Message;
    use vizier_protocol::vizier::mtg::private::v2 as private;

    let support::LegendScenario {
        engine,
        pack,
        pending,
        ..
    } = support::duplicate_legend_choice(34);
    let bytes = encode_checkpoint_bytes(&engine);
    let original = private::PrivateCheckpoint::decode(bytes.as_slice()).expect("checkpoint");
    assert_eq!(
        original
            .state
            .as_ref()
            .unwrap()
            .header
            .as_ref()
            .unwrap()
            .state_codec_version,
        crate::state::MTG_STATE_CODEC_VERSION.0,
    );
    assert!(decode_checkpoint_bytes(&bytes, pack.clone()).is_ok());
    assert_eq!(pending.candidates.len(), 2);

    // An engine pinned to another state codec cannot reinterpret this
    // checkpoint, and this engine cannot reinterpret theirs.
    for version in [
        46,
        50,
        51,
        53,
        75,                                          // Shared/editor predecessor.
        128,                                         // Historical attack participation format.
        crate::state::MTG_STATE_CODEC_VERSION.0 - 1, // Backend predecessor.
        crate::state::MTG_STATE_CODEC_VERSION.0 + 1,
    ] {
        let mut other = original.clone();
        other
            .state
            .as_mut()
            .expect("state")
            .header
            .as_mut()
            .expect("header")
            .state_codec_version = version;
        assert!(
            decode_checkpoint_bytes(&other.encode_to_vec(), pack.clone()).is_err(),
            "state codec {version} must fail closed"
        );
    }

    // An event codec mismatch also fails closed.
    let mut wrong_event_codec = original.clone();
    wrong_event_codec
        .state
        .as_mut()
        .expect("state")
        .header
        .as_mut()
        .expect("header")
        .event_codec_version = crate::state::MTG_EVENT_CODEC_VERSION.0 - 1;
    assert!(decode_checkpoint_bytes(&wrong_event_codec.encode_to_vec(), pack.clone()).is_err());

    // A forged survivor list is not the decision the committed batch opened.
    let mut forged = original.clone();
    let Some(private::in_flight_action::Stage::ObjectChoice(choice)) =
        forged.in_flight.as_mut().expect("in flight").stage.as_mut()
    else {
        panic!("legend rule uses an object choice")
    };
    choice.candidates.truncate(1);
    assert!(decode_checkpoint_bytes(&forged.encode_to_vec(), pack.clone()).is_err());

    // A subject that never opens a state-based object choice fails closed.
    let mut wrong_subject = original;
    wrong_subject.in_flight.as_mut().expect("in flight").subject = Some(
        private::in_flight_action::Subject::OpeningHand(private::InFlightOpeningHandSubject {}),
    );
    assert!(decode_checkpoint_bytes(&wrong_subject.encode_to_vec(), pack.clone()).is_err());

    // Truncated bytes are not a checkpoint.
    assert!(decode_checkpoint_bytes(&bytes[..bytes.len() / 2], pack).is_err());
}

#[cfg(test)]
mod legend_batch_tests;
