use crate::state::{CHOSEN_COLOR_DESIGNATION, ZoneKind};
use crate::{CardPack, CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};

fn meta(engine: &MagicEngine, player: PlayerId, command: u64) -> MagicCommandMeta {
    MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(command),
        actor: ActorId(u64::from(player.0)),
        player,
        base_revision: engine.state.revision,
        origin: CommandOrigin::Player,
    }
}

#[test]
fn generic_modes_resume_each_real_entry_color_with_original_fence() {
    crate::game::escalate::tests::selected_modes_lock_cost_and_checkpoint_resolution();
    crate::game::escalate::tests::insufficient_payment_keeps_spell_and_fence();
    crate::game::escalate::tests::three_modes_pay_twice_and_any_subset_is_legal();
    crate::game::prowl_history::tests::damage_time_types_and_controller_survive_departure_but_expire();
    crate::game::prowl_history::tests::prowl_election_rejects_combined_alternative_costs();
    crate::game::spectacle::tests::actual_life_loss_is_opponent_scoped_and_retained_after_gain();
    crate::game::spectacle::tests::spectacle_election_refuses_a_second_alternative_cost();
    crate::game::awaken::tests::awaken_locks_targets_payment_provenance_and_permanent_layers_across_checkpoint();
    crate::game::awaken::tests::awaken_normal_form_never_animates_or_adds_a_target();
    crate::game::modal_repeat_tests::repeated_search_occurrences_resume_after_checkpoints_and_independent_roots();
    crate::game::modal_repeat_tests::counter_mode_accepts_a_trigger_and_phasing_returns_at_the_controllers_next_turn();
    crate::game::modal_repeat_tests::repeated_proliferate_exports_each_occurrence_and_refuses_forged_positions();
    crate::game::spree::tests::selected_modes_pay_each_cost_and_survive_checkpoint();
    crate::game::spree::tests::insufficient_payment_keeps_spell_and_decision();
    crate::game::spree::tests::rejects_empty_duplicate_and_unknown_modes_and_offers_only_payable_modes();
    crate::game::spree::free_cast_tests::free_cast_waives_only_base_cost_and_refuses_unpayable_modes();
    crate::game::entwine::tests::entwine_modes_lock_additive_cost_and_checkpoint_resolution();
    crate::game::entwine::tests::entwine_insufficient_payment_keeps_the_spell_and_fence();
    crate::game::entwine::tests::entwine_rejects_intermediate_subset_and_accepts_all_three();
    crate::game::cleave_tests::cleave_locks_cost_form_and_provenance_across_checkpoints();
    crate::game::cleave_tests::cleave_offer_and_payment_use_the_same_alternative_cost();
    crate::game::overload::tests::cheaper_overload_is_offered_before_the_printed_cost_is_payable();
    crate::game::overload::tests::overload_insufficient_alternative_payment_keeps_card_in_hand();
    crate::game::overload::tests::overload_locks_cost_targetlessness_and_provenance_across_checkpoint();
    crate::game::overload::tests::overload_offers_bind_affordability_and_targets_to_one_form();
    crate::game::overload::tests::variable_overload_uses_its_cost_for_range_validation_and_payment(
    );
    crate::game::resolution_evaluation::modal::tests::search_checkpoint_resumes_later_mode_once_with_its_own_token();
    let pack = CardPack::from_json_lines(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/analysis/generic-decisions.jsonl"
    )))
    .unwrap();
    let definition = pack
        .id_for_oracle("00000000-0000-4000-8000-000000000963")
        .unwrap();
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([84; 16]),
        [15; 32],
        pack,
        [
            (PlayerId(1), vec![definition; 2]),
            (PlayerId(2), vec![definition; 2]),
        ],
        1,
    )
    .unwrap();
    let source = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    assert!(matches!(
        engine.submit(
            meta(&engine, PlayerId(1), 1),
            MagicCommand::CastSpell { object: source }
        ),
        MagicOutcome::Committed(_)
    ));
    assert!(matches!(
        engine.submit(meta(&engine, PlayerId(1), 2), MagicCommand::PassPriority),
        MagicOutcome::Committed(_)
    ));
    let outcome = engine.submit(meta(&engine, PlayerId(2), 3), MagicCommand::PassPriority);
    let MagicOutcome::SuspendedModes(pending) = outcome else {
        panic!("entry color: {outcome:?}")
    };
    let view = engine.project(PlayerId(1));
    let visible = view.mode.as_ref().unwrap();
    let assignments = pending.bounded_selections(5).unwrap();
    assert!(assignments.complete);
    assert_eq!(assignments.choices.len(), 5);
    assert_eq!(visible.bounded_selections(5).unwrap(), assignments);
    let truncated = view.bounded_choice_commands(4).unwrap();
    assert!(!truncated.complete && truncated.choices.len() == 4);
    let commands = view.bounded_choice_commands(5).unwrap();
    assert!(commands.complete);
    let mut broader = view.clone();
    broader.mode.as_mut().unwrap().maximum = 2;
    assert!(!broader.bounded_choice_commands(5).unwrap().complete);
    let before = engine.serialization_record();
    let mut chosen = std::collections::BTreeSet::new();
    let origin = engine.in_flight.as_ref().unwrap().meta.command_id.0;
    for command in commands.choices {
        let mut child = engine.clone();
        let outcome = child.submit(meta(&child, PlayerId(1), origin), command);
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
        let object = child.objects_in(child.location(ZoneKind::Battlefield, None))[0];
        let record = child.state.objects().get(object).unwrap();
        let marker = record
            .designations
            .iter()
            .find(|marker| marker.kind == CHOSEN_COLOR_DESIGNATION)
            .unwrap();
        let crate::state::TypedValue::Color(color) = marker.value else {
            panic!("color marker");
        };
        chosen.insert(color);
    }
    assert_eq!(chosen.len(), 5);
    assert_eq!(engine.serialization_record(), before);
}
