use std::collections::BTreeSet;

use vizier_core::{MatchId, PlayerId};

use super::*;
use crate::state::RuleTag;
use crate::{CardPack, MagicEngine};

const CARDS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cards/vertical-slice.jsonl"
));
const WARDEN: &str = "f3fad295-1af2-4ecc-8546-b121ad6be27b";

#[test]
fn large_trigger_batches_have_unique_ids_and_apnap_order() {
    crate::game::damage_triggers::attached_damage_triggers::tests::attached_creature_damage_observes_the_recipient_and_ignores_other_creatures();
    crate::game::resolution_reflexive_payment::tests::only_a_paid_reflexive_cost_queues_its_separate_companion();
    crate::game::entry_other_damage_tests::energy_gain_precedes_choice_and_paid_damage_is_a_separate_trigger();
    crate::game::entry_other_damage_tests::entry_other_damage_hits_both_controllers_once_and_ignores_noncreatures_and_later_entries();
    crate::game::entry_other_damage_tests::entry_other_damage_still_resolves_after_source_leaves();
    crate::game::monarch_tests::unique_monarch_is_persistent_and_transfers_without_disturbing_player_state();
    crate::game::target_sacrifice_tests::either_controller_targets_sacrifice_above_the_spell_and_checkpoint();
    crate::game::damage_triggers::current_tests::inherited_damage_triggers_keep_instances_and_current_source();
    super::created::copies_trigger_for_the_copier_once_and_do_not_count_as_casts();
    crate::game::resolve::program_inputs_tests::assert_spell_player_inputs_contract();
    crate::game::evolve_tests::comparison_binds_the_captured_creature_and_uses_strict_or();
    crate::game::increment_tests::condition_binds_actual_payment_and_uses_strict_or();
    super::observation::cast_zone_tests::cast_sources_require_stack_active_abilities();
    super::observation::heroic_tests::assert_heroic_runtime_contract();
    super::observation::spell_targets::tests::cast_target_qualification_observes_types_and_controller_once();
    crate::game::token_role::tests::roles_replace_only_same_controller_and_retain_death_trigger_lki(
    );
    crate::game::token_role::tests::royal_granted_ward_observes_only_opponent_targeting();
    crate::game::token_role::tests::cursed_base_shares_timestamp_order_and_preserves_modifiers_and_keywords();
    crate::game::zone_trigger_subject::tests::source_union_bypasses_only_its_filtered_branch();
    crate::game::zone_trigger_subject::tests::attached_reference_does_not_reselect_its_descriptive_type();
    crate::game::trigger_parameter_role::tests::announced_player_is_distinct_from_captured_controller();
    super::spell_ordinal::assert_second_spell_matches_only_after_one_prior_cast_by_that_player();
    crate::game::ward_triggers::tests::a_target_changed_to_a_new_object_is_observed_once();
    crate::game::targeting_history_tests::friendly_target_ordinal_survives_checkpoint_and_both_independent_roots();
    crate::game::targeting_history_tests::targeting_history_retains_occurrences_forgets_departed_incarnations_and_resets();
    let pack = CardPack::from_json_lines(CARDS).expect("cardpack");
    let definition = pack.id_for_oracle(WARDEN).expect("Warden");
    let ability = pack
        .zone_change_trigger_definitions(definition)
        .next()
        .expect("zone trigger")
        .clone();
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut engine = MagicEngine::new(
        MatchId([91; 16]),
        [4; 32],
        pack,
        [(p1, vec![definition]), (p2, vec![definition])],
    )
    .expect("engine");
    let p1_source = engine.objects_in(engine.location(ZoneKind::Library, Some(p1)))[0];
    let p2_source = engine.objects_in(engine.location(ZoneKind::Library, Some(p2)))[0];
    let triggers = (0..1_100)
        .map(|index| {
            let (controller, source) = if index % 2 == 0 {
                (p2, p2_source)
            } else {
                (p1, p1_source)
            };
            ObservedTrigger {
                address: engine.state.active_flow_address(),
                ability: ability.clone(),
                source: ObjectReference::Live(source),
                controller,
                caused_by: engine.state.next_event,
                captured: vec![TypedValue::Object(ObjectReference::Live(source))],
            }
        })
        .collect();
    let mutations = enqueue_triggers(&engine.state, triggers).expect("queue");
    let meta = crate::MagicCommandMeta {
        match_id: engine.match_id(),
        actor: vizier_core::ActorId(101),
        command_id: vizier_core::ClientCommandId(1),
        player: p1,
        base_revision: engine.state.revision,
        origin: crate::CommandOrigin::Player,
    };
    assert!(matches!(
        engine.commit(meta, RulesSource::Rule(RuleTag(603)), mutations),
        crate::MagicOutcome::Committed(_)
    ));
    let mut stack_abilities = Vec::new();
    for player in [p1, p2] {
        let pending = engine
            .pending_trigger_order_decision()
            .expect("controller order");
        assert_eq!(pending.player, player);
        assert_eq!(pending.candidates.len(), 550);
        let event = crate::game::trigger_placement::ordered_event(
            &engine.state,
            player,
            &pending.candidates,
        )
        .expect("ordered group");
        engine.in_flight = None;
        let meta = crate::MagicCommandMeta {
            base_revision: engine.state.revision,
            ..meta
        };
        let crate::MagicOutcome::Committed(batch) =
            engine.commit(meta, RulesSource::Rule(RuleTag(603)), vec![event])
        else {
            panic!("place controller group");
        };
        assert_eq!(
            batch
                .events
                .iter()
                .filter(|event| matches!(event.kind, MagicEventKind::PendingTriggersChanged { .. }))
                .count(),
            2,
            "one permutation and one batched dequeue, not one queue clone per object"
        );
        for event in batch.events {
            if let MagicEventKind::ObjectCreated { object, .. } = event.kind
                && let ObjectRole::StackAbility(stack) = object.role
                && let StackAbilityKind::Triggered { trigger } = stack.kind
            {
                stack_abilities.push((stack.controller, trigger));
            }
        }
    }
    assert!(engine.active_flow().pending_triggers.is_empty());
    assert_eq!(engine.priority_holder(), Some(p1));
    assert_eq!(stack_abilities.len(), 1_100);
    assert_eq!(
        stack_abilities
            .iter()
            .map(|(_, trigger)| *trigger)
            .collect::<BTreeSet<_>>()
            .len(),
        1_100
    );
    let first_nonactive = stack_abilities
        .iter()
        .position(|(controller, _)| *controller == p2)
        .expect("nonactive triggers");
    assert!(
        stack_abilities[..first_nonactive]
            .iter()
            .all(|(controller, _)| *controller == p1)
    );
    assert!(
        stack_abilities[first_nonactive..]
            .iter()
            .all(|(controller, _)| *controller == p2)
    );
}
