use vizier_core::{
    ActorId, ClientCommandId, EventSeq, MatchId, ObjectId, PlayerId, ValidateDomain,
};

use super::{
    CommandRejection, ExecutionMode, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
    ManaAbilityActivation, ManaPaymentChoice, PriorityGrantCause, Target, TargetSelection,
    ViewerProjection,
};

#[path = "targeting_contract_tests.rs"]
mod targeting_contract;

#[path = "incremental_commit_hash_tests.rs"]
mod incremental_commit_hash;

#[path = "adventure_followup_tests.rs"]
pub(in crate::game) mod adventure_followups;

#[path = "characteristic_effect_creation_tests.rs"]
mod characteristic_effect_creation;
#[path = "controller_change_trigger_tests.rs"]
mod controller_change_trigger;
#[path = "depletion_land_tests.rs"]
mod depletion_lands;
#[path = "dual_land_payment_tests.rs"]
mod dual_land_payment;
#[path = "land_entry_counter_tests.rs"]
mod land_entry_counters;
#[path = "land_play_enters_tapped_tests.rs"]
mod land_play_enters_tapped;
#[path = "projection_mana_output_tests.rs"]
mod mana_output_labels;
#[path = "mana_restricted_sage_tests.rs"]
mod mana_restricted_sage;
#[path = "metalcraft_tests.rs"]
mod metalcraft;
#[path = "modal_dfc_tests.rs"]
mod modal_dfc;
#[path = "sacrificed_source_set_keyword_tests.rs"]
mod sacrificed_source_set_keyword;
pub(in crate::game) use super::test_support::object_in;
use crate::CardPack;
use crate::state::{
    ControlledPlayerKnowledgeGrant, DecisionAuthority, Duration, EndReason, ExecutionState,
    KnowledgeGrantId, KnowledgeMask, MagicEventKind, ManaExpiry, ManaKind, MatchStatus,
    ObjectKnowledgeGrant, ObjectReference, ObjectRole, PlayerParticipation, PlayerTopology,
    PriorityState, RuleTag, RulesSource, SeatId, StepKind, TargetOccurrenceId, TargetRef,
    Timestamp, TopologyDescriptor, WinLossDraw, ZoneKind,
};

const CARDS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cards/vertical-slice.jsonl"
));
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const BOLT: &str = "4457ed35-7c10-48c8-9776-456485fdf070";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const BEARS: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const GROWTH: &str = "5748ebf1-24e3-499d-ab7c-c2cebd462a24";
const COUNTERSPELL: &str = "cc187110-1148-4090-bbb8-e205694a39f5";
const WARDEN: &str = "f3fad295-1af2-4ecc-8546-b121ad6be27b";
const TWIN_SPARK: &str = "00000000-0000-4000-8000-000000000021";
const GROUPED_CARDS: &str = concat!(
    r#"{"oracle_id":"a3fb7228-e76b-4e96-a40e-20b5fed75685","name":"Mountain","layout":"normal","mana_cost":"","type_line":"Basic Land — Mountain","oracle_text":"({T}: Add {R}.)","keywords":[],"produced_mana":["R"]}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000021","name":"Twin Spark","layout":"normal","mana_cost":"{R}","type_line":"Instant","oracle_text":"Twin Spark deals 1 damage to each of two targets.","keywords":[],"produced_mana":null}"#,
);
const ALIAS_BOLT_A: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000031","name":"Ember Formula","layout":"normal","mana_cost":"{R}","type_line":"Instant","oracle_text":"Ember Formula deals 3 damage to any target.","keywords":[],"produced_mana":null}"#,
    "\n",
    r#"{"oracle_id":"a3fb7228-e76b-4e96-a40e-20b5fed75685","name":"Mountain","layout":"normal","mana_cost":"","type_line":"Basic Land — Mountain","oracle_text":"({T}: Add {R}.)","keywords":[],"produced_mana":["R"]}"#,
);
const ALIAS_BOLT_B: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000032","name":"Cinder Equation","layout":"normal","mana_cost":"{R}","type_line":"Instant","oracle_text":"Cinder Equation deals 3 damage to any target.","keywords":[],"produced_mana":null}"#,
    "\n",
    r#"{"oracle_id":"a3fb7228-e76b-4e96-a40e-20b5fed75685","name":"Mountain","layout":"normal","mana_cost":"","type_line":"Basic Land — Mountain","oracle_text":"({T}: Add {R}.)","keywords":[],"produced_mana":["R"]}"#,
);
const EXTRA_TURN: &str = "00000000-0000-4000-8000-000000000041";
const EXTRA_TURN_CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000041","name":"Temporal Step","layout":"normal","mana_cost":"{0}","type_line":"Sorcery","oracle_text":"Take an extra turn after this one.","keywords":[],"produced_mana":null}"#,
    "\n",
    r#"{"oracle_id":"a3fb7228-e76b-4e96-a40e-20b5fed75685","name":"Mountain","layout":"normal","mana_cost":"","type_line":"Basic Land — Mountain","oracle_text":"({T}: Add {R}.)","keywords":[],"produced_mana":["R"]}"#,
);
const ANY_COLOR_LAND: &str = "00000000-0000-4000-8000-000000000051";
const ANY_COLOR_CARDS: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000000051","name":"Prismatic Test Land","layout":"normal","type_line":"Land","oracle_text":"{T}: Add one mana of any color.","keywords":[],"produced_mana":["B","G","R","U","W"]}"#;

fn meta(engine: &MagicEngine, player: PlayerId, command: u64) -> MagicCommandMeta {
    MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(command),
        actor: ActorId(100 + u64::from(player.0)),
        player,
        base_revision: engine.state.revision,
        origin: crate::CommandOrigin::Player,
    }
}

#[track_caller]
fn committed(outcome: &MagicOutcome) {
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

#[test]
fn execution_modes_commit_identical_events_and_hashes() {
    super::gift::tests::promise_is_optional_nontarget_and_persists_through_resolution();
    super::gift::continuation_tests::retains_election_through_modes_variables_and_back_face();
    super::buyback::tests::buyback_election_updates_fence_and_survives_payment_checkpoint();
    super::buyback::tests::buyback_election_does_not_leak_into_a_later_cast();
    crate::state::leveler::tests::level_bands_are_inclusive_and_unbounded();
    crate::game::leveler_tests::counters_gate_bands_and_checkpoints_preserve_resolution();
    crate::game::leveler_tests::a_new_incarnation_loses_bands_and_stale_activation_cannot_level_it(
    );
    let pack = CardPack::from_json_lines(CARDS).expect("card pack");
    let mountain = pack.id_for_oracle(MOUNTAIN).expect("Mountain");
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut checked = MagicEngine::new_with_opening_hands(
        MatchId(*b"mode-equivalent1"),
        [17; 32],
        pack,
        [(p1, vec![mountain]), (p2, vec![mountain])],
        1,
    )
    .expect("engine");
    let mut production = checked.clone();
    production.set_execution_mode(ExecutionMode::Production);
    let command = MagicCommand::PlayLand {
        object: object_in(&checked, Some(p1), ZoneKind::Hand, MOUNTAIN),
    };
    let command_meta = meta(&checked, p1, 1);

    let checked_outcome = checked.submit(command_meta, command.clone());
    let production_outcome = production.submit(command_meta, command);

    assert_eq!(production_outcome, checked_outcome);
    assert_eq!(production.batches(), checked.batches());
    assert_eq!(production.state, checked.state);
    assert_eq!(
        production.state.canonical_hash(),
        checked.state.canonical_hash()
    );
    ice_destruction::run_ice_destruction_runtime_proofs();
}

#[test]
fn equivalent_compiled_text_produces_identical_runtime_events() {
    let left = alias_bolt_resolution(ALIAS_BOLT_A, "00000000-0000-4000-8000-000000000031");
    let right = alias_bolt_resolution(ALIAS_BOLT_B, "00000000-0000-4000-8000-000000000032");
    assert_eq!(left, right);
}

#[test]
fn any_color_mana_ability_offers_only_colored_choices() {
    mana_restricted_sage::somberwald_sage_mana_cannot_cast_a_noncreature_spell();
    super::effective_ability_identity::assert_granted_abilities_get_distinct_ordinals();
    devoid::devoid_colors_a_colored_cost_card_in_hand_and_ignores_a_metadata_near_miss();
    let pack = CardPack::from_json_lines(ANY_COLOR_CARDS).expect("any-color card pack");
    let land = pack.id_for_oracle(ANY_COLOR_LAND).expect("test land");
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"mana-color-test1"),
        [5; 32],
        pack,
        [(p1, vec![land]), (p2, vec![land])],
        1,
    )
    .expect("engine");
    committed(&engine.submit(
        meta(&engine, p1, 1),
        MagicCommand::PlayLand {
            object: object_in(&engine, Some(p1), ZoneKind::Hand, ANY_COLOR_LAND),
        },
    ));
    let source = object_in(&engine, None, ZoneKind::Battlefield, ANY_COLOR_LAND);
    let choices = engine
        .available_mana_abilities(p1)
        .into_iter()
        .filter_map(|activation| activation.mana_kind?.kind())
        .collect::<Vec<_>>();
    assert_eq!(
        choices,
        [
            ManaKind::White,
            ManaKind::Blue,
            ManaKind::Black,
            ManaKind::Red,
            ManaKind::Green,
        ]
    );

    assert!(matches!(
        engine.submit(
            meta(&engine, p1, 2),
            MagicCommand::ActivateManaAbility {
                activation: ManaAbilityActivation {
                    source,
                    ability_ordinal: 0,
                    mana_kind: Some(ManaKind::Colorless.into()),
                    sacrifice: None,
                    counters_removed: None,
                },
            },
        ),
        MagicOutcome::Rejected(CommandRejection::ManaSourceUnavailable)
    ));
    committed(&engine.submit(
        meta(&engine, p1, 3),
        MagicCommand::ActivateManaAbility {
            activation: ManaAbilityActivation {
                source,
                ability_ordinal: 0,
                mana_kind: Some(ManaKind::Red.into()),
                sacrifice: None,
                counters_removed: None,
            },
        },
    ));
    assert_eq!(
        engine
            .project(p1)
            .players
            .into_iter()
            .find(|player| player.id == p1)
            .expect("player")
            .mana
            .red,
        1
    );
    land_play_enters_tapped::assert_played_land_is_tapped();
    super::resolution_evaluation::assert_guarded_scry_uses_the_cursor();
    super::mana_spent::tests::actual_mana_thresholds_sum_fragments_and_exclude_colorless();
    super::mana_spent::opus_tests::total_payment_includes_colorless_preserves_colored_thresholds();
    super::trigger_capture_schema::opus_tests::spell_payment_payload_requires_nonnegative_total();
    super::trigger_parameter_role::opus_tests::conditional_player_targets_are_announced();
    super::converge::tests::actual_payment_counts_distinct_colors_and_ignores_colorless_and_zero();
    super::sunburst::tests::incoming_copy_types_choose_counter_kind_without_mutating_the_game();
    super::sunburst::tests::entry_preview_respects_existing_ability_removal();
    super::activation_condition_total_power::tests::current_total_qualifies_controller_type_zone_and_phasing();
    super::creature_power::tests::current_power_controller_zone_and_phasing_decide_the_shared_query(
    );
    super::creature_power::tests::attacks_while_is_an_observation_condition_without_a_resolution_recheck();
    super::bloodthirst::tests::entry_counts_damage_not_life_and_survives_snapshot_without_journal();
    super::bloodthirst::tests::damage_query_sums_opponents_excludes_teammates_and_refuses_overflow(
    );
    super::entry_counters::tests::morbid_entry_counts_creature_deaths_and_restores_the_history();
    super::trigger_controller_binding::tests::only_typed_controller_captures_bind_a_player_parameter();
    land_entry_counters::assert_playing_a_land_applies_its_typed_entry_counter_replacement();
    modal_dfc::back_face_play_retains_choice_on_battlefield_and_resets_after_departure();
    modal_dfc::single_faced_land_cannot_be_played_as_a_back_face();
    modal_dfc::selected_land_face_controls_its_entry_replacement();
    modal_dfc::back_creature_cast_uses_selected_face_on_stack_and_entry();
    super::prototype_tests::characteristic_sets_follow_stack_battlefield_and_departure();
    super::entry_restriction::root_maze_tests::assert_global_entry_tap_matches_both_controllers_and_only_named_types();
    super::entry_restriction::opponent_tests::assert_opponent_only_creatures_enter_tapped_while_own_and_other_types_do_not();
}

fn alias_bolt_resolution(cards: &str, spell_oracle: &str) -> Vec<MagicEventKind> {
    let pack = CardPack::from_json_lines(cards).expect("alias cardpack");
    let mountain = pack.id_for_oracle(MOUNTAIN).expect("Mountain");
    let spell = pack.id_for_oracle(spell_oracle).expect("spell");
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([42; 16]),
        [7; 32],
        pack,
        [(p1, vec![mountain, spell]), (p2, vec![mountain, mountain])],
        2,
    )
    .expect("alias engine");
    committed(&engine.submit(
        meta(&engine, p1, 1),
        MagicCommand::PlayLand {
            object: object_in(&engine, Some(p1), ZoneKind::Hand, MOUNTAIN),
        },
    ));
    committed(&engine.submit(
        meta(&engine, p1, 2),
        MagicCommand::ActivateManaAbility {
            activation: ManaAbilityActivation {
                source: object_in(&engine, None, ZoneKind::Battlefield, MOUNTAIN),
                ability_ordinal: 0,
                mana_kind: None,
                sacrifice: None,
                counters_removed: None,
            },
        },
    ));
    let object = engine
        .objects_in(engine.location(ZoneKind::Hand, Some(p1)))
        .iter()
        .copied()
        .find(|object| engine.card_definition(*object) == Some(spell))
        .expect("spell object");
    let MagicOutcome::Suspended(decision) =
        engine.submit(meta(&engine, p1, 3), MagicCommand::CastSpell { object })
    else {
        panic!("target decision");
    };
    let outcome = engine.submit(
        meta(&engine, p1, 3),
        decision
            .choose_single(Target::Player(p2))
            .expect("legal target"),
    );
    committed(&crate::game::test_support::paid(&mut engine, outcome));
    committed(&engine.submit(meta(&engine, p1, 4), MagicCommand::PassPriority));
    let MagicOutcome::Committed(batch) =
        engine.submit(meta(&engine, p2, 5), MagicCommand::PassPriority)
    else {
        panic!("resolution");
    };
    batch.events.into_iter().map(|event| event.kind).collect()
}

fn submit(engine: &mut MagicEngine, player: PlayerId, command_id: &mut u64, command: MagicCommand) {
    let command_debug = format!("{command:?}");
    let outcome = engine.submit(meta(engine, player, *command_id), command);
    let outcome = crate::game::test_support::paid(engine, outcome);
    assert!(
        matches!(outcome, MagicOutcome::Committed(_)),
        "command {command_id} {command_debug} at {:?}/{:?}: {outcome:?}",
        engine.active_flow().turn.phase,
        engine.active_flow().turn.step,
    );
    *command_id += 1;
}

fn cast_target(
    engine: &mut MagicEngine,
    player: PlayerId,
    command_id: &mut u64,
    object: ObjectId,
    target: Target,
) {
    let id = *command_id;
    let outcome = engine.submit(meta(engine, player, id), MagicCommand::CastSpell { object });
    let MagicOutcome::Suspended(decision) = outcome else {
        panic!("target decision: {outcome:?}");
    };
    let outcome = engine.submit(
        meta(engine, player, id),
        decision.choose_single(target).expect("legal target"),
    );
    committed(&crate::game::test_support::paid(engine, outcome));
    *command_id += 1;
}

fn play_and_tap(engine: &mut MagicEngine, player: PlayerId, command_id: &mut u64, oracle: &str) {
    let land = object_in(engine, Some(player), ZoneKind::Hand, oracle);
    submit(
        engine,
        player,
        command_id,
        MagicCommand::PlayLand { object: land },
    );
    let land = object_in(engine, None, ZoneKind::Battlefield, oracle);
    submit(
        engine,
        player,
        command_id,
        MagicCommand::ActivateManaAbility {
            activation: ManaAbilityActivation {
                source: land,
                ability_ordinal: 0,
                mana_kind: None,
                sacrifice: None,
                counters_removed: None,
            },
        },
    );
}

#[path = "activation_condition_flying_tests.rs"]
mod activation_condition_flying;
#[path = "activation_cost_offer_tests.rs"]
mod activation_cost_offers;
#[path = "activation_exhaust_tests.rs"]
mod activation_exhaust;
#[path = "activation_limits_tests.rs"]
mod activation_limits;
#[path = "ante_payment_tests.rs"]
mod ante_payment;
#[path = "autotap_damage_tests.rs"]
mod autotap_damage;
#[path = "autotap_opportunities_tests.rs"]
mod autotap_opportunities;
#[path = "tests_casting.rs"]
mod casting;
#[path = "tests_casting_combination_mana.rs"]
mod casting_combination_mana;
#[path = "copy_entry_tests.rs"]
mod copy_entry;
#[path = "copy_spell_tests.rs"]
mod copy_spell;
#[path = "devoid_tests.rs"]
mod devoid;
#[path = "drought_cost_tests.rs"]
mod drought_cost;
#[path = "effect_construction_tests.rs"]
mod effect_construction;
#[path = "effect_graph_tests.rs"]
mod effect_graph;
#[path = "entry_characteristics_tests.rs"]
mod entry_characteristics;
#[path = "entry_values_tests.rs"]
mod entry_values;
#[path = "expansion_provenance_tests.rs"]
mod expansion_provenance;
#[path = "expend_triggers_tests.rs"]
mod expend_triggers;
#[path = "floating_mana_tests.rs"]
mod floating_mana;
#[path = "grants3_scale_tests.rs"]
mod grants3_scale;
#[path = "instance_isolation_tests.rs"]
pub(super) mod instance_isolation;
#[path = "knowledge_epoch_tests.rs"]
mod knowledge_epoch;
#[path = "mulligan_tests.rs"]
mod mulligan;
#[path = "paid_mana_tests.rs"]
mod paid_mana;
#[path = "permanent_condition_tests.rs"]
mod permanent_conditions;
#[path = "player_departure_tests.rs"]
mod player_departure;
#[path = "player_events2_observer_tests.rs"]
mod player_events2_observers;
#[path = "tests_projection.rs"]
mod projection;
#[path = "regeneration_prohibition_tests.rs"]
mod regeneration_prohibition;
#[path = "resolution_counter_payment_tests.rs"]
mod resolution_counter_payment;
#[path = "resolution_number_tests.rs"]
mod resolution_number;
#[path = "resolution_object_payment_tests.rs"]
pub(in crate::game) mod resolution_object_payment;
#[path = "resumed_decision_identity_tests.rs"]
mod resumed_decision_identity;

#[path = "rock_hydra_tests.rs"]
mod rock_hydra;
#[path = "rules_text_projection_tests.rs"]
mod rules_text_projection;
#[path = "semantic_public_tests.rs"]
mod semantic_public;
#[path = "source_damage_tests.rs"]
mod source_damage;
#[path = "static_damage_tests.rs"]
mod static_damage;
#[path = "subgame_return_tests.rs"]
mod subgame_return;
#[path = "text_word_tests.rs"]
pub(in crate::game) mod text_words;
#[path = "token_ability_tests.rs"]
mod token_abilities;
#[path = "treasure_mana_tests.rs"]
mod treasure_mana;
#[path = "trigger_order_tests.rs"]
pub(super) mod trigger_order;
#[path = "variable_source_counter_tests.rs"]
mod variable_source_counter;
#[path = "volcanic_eruption_tests.rs"]
mod volcanic_eruption;
#[path = "zombie_master_tests.rs"]
mod zombie_master;

fn play_land(engine: &mut MagicEngine, player: PlayerId, command_id: &mut u64, oracle: &str) {
    let land = object_in(engine, Some(player), ZoneKind::Hand, oracle);
    submit(
        engine,
        player,
        command_id,
        MagicCommand::PlayLand { object: land },
    );
}

fn twin_spark_engine(starting_life: i64) -> MagicEngine {
    let pack = CardPack::from_json_lines(GROUPED_CARDS).expect("grouped card pack");
    let mountain = pack.id_for_oracle(MOUNTAIN).expect("Mountain");
    let spark = pack.id_for_oracle(TWIN_SPARK).expect("Twin Spark");
    MagicEngine::new_configured(
        MatchId(*b"grouped-targets!"),
        [1; 32],
        pack,
        [
            (PlayerId(1), vec![spark, mountain]),
            (PlayerId(2), vec![mountain, mountain]),
        ],
        2,
        starting_life,
    )
    .expect("game")
}

fn pass(engine: &mut MagicEngine, player: PlayerId, command_id: &mut u64) {
    submit(engine, player, command_id, MagicCommand::PassPriority);
}

/// Passes to the next player's precombat main phase.
///
/// Callers act at sorcery speed afterwards, so stopping at the turn boundary
/// would leave them in the upkeep step, where a land drop and a creature are
/// both illegal.
fn advance_to_next_turn(engine: &mut MagicEngine, command_id: &mut u64) {
    let target = engine.active_flow().turn.ordinal + 1;
    let at_main = |engine: &MagicEngine| {
        let turn = &engine.active_flow().turn;
        turn.phase == crate::state::PhaseKind::PrecombatMain && turn.step.is_none()
    };
    while engine.active_flow().turn.ordinal < target || !at_main(engine) {
        let active = engine.active_player().expect("active player");
        match engine.active_flow().priority {
            PriorityState::Window { holder, .. } => pass(engine, holder, command_id),
            PriorityState::TriggerPlacement { .. } => panic!("unexpected trigger placement"),
            PriorityState::Unavailable => match engine.active_flow().turn.step {
                Some(StepKind::DeclareAttackers) => submit(
                    engine,
                    active,
                    command_id,
                    MagicCommand::DeclareAttackers {
                        attacker_defenders: Vec::new(),
                        attackers: Vec::new(),
                        defender: engine.next_player(active),
                        bands: Vec::new(),
                    },
                ),
                Some(StepKind::DeclareBlockers) => submit(
                    engine,
                    engine.next_player(active),
                    command_id,
                    MagicCommand::DeclareBlockers { blocks: Vec::new() },
                ),
                step => panic!("unexpected unavailable priority at {step:?}"),
            },
        }
    }
}

#[test]
fn extra_turn_grant_is_consumed_before_normal_turn_order() {
    let pack = CardPack::from_json_lines(EXTRA_TURN_CARDS).expect("extra-turn card pack");
    let mountain = pack.id_for_oracle(MOUNTAIN).expect("Mountain");
    let spell = pack.id_for_oracle(EXTRA_TURN).expect("extra-turn spell");
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"extra-turn-queue"),
        [4; 32],
        pack,
        [
            (p1, vec![mountain, mountain, mountain, spell]),
            (p2, vec![mountain, mountain, mountain, mountain]),
        ],
        1,
    )
    .expect("game");
    let mut command = 1;
    let object = object_in(&engine, Some(p1), ZoneKind::Hand, EXTRA_TURN);

    submit(
        &mut engine,
        p1,
        &mut command,
        MagicCommand::CastSpell { object },
    );
    pass(&mut engine, p1, &mut command);
    pass(&mut engine, p2, &mut command);

    let grants = &engine
        .active_flow()
        .turn
        .schedule()
        .expect("schedule")
        .upcoming_turns;
    assert_eq!(grants.len(), 1);
    assert_eq!(grants[0].player, p1);
    assert!(matches!(
        grants[0].source,
        Some(ObjectReference::LastKnown(_))
    ));

    advance_to_next_turn(&mut engine, &mut command);
    assert_eq!(engine.active_player(), Some(p1));
    assert_eq!(engine.active_flow().turn.upcoming_turns_len(), 0);

    advance_to_next_turn(&mut engine, &mut command);
    assert_eq!(engine.active_player(), Some(p2));
}

#[test]
fn tracked_submission_marks_an_idempotent_replay() {
    let pack = CardPack::from_json_lines(CARDS).expect("card pack");
    let mountain = pack.id_for_oracle(MOUNTAIN).expect("Mountain");
    let p1 = PlayerId(1);
    let mut engine = MagicEngine::new(
        MatchId(*b"tracked-replay-1"),
        [1; 32],
        pack,
        [(p1, vec![mountain]), (PlayerId(2), vec![mountain])],
    )
    .expect("game");
    let command = MagicCommand::PassPriority;
    let command_meta = meta(&engine, p1, 1);

    let first = engine.submit_tracked(command_meta, command.clone());
    assert!(!first.replayed);
    committed(&first.outcome);
    let revision = engine.state.revision;
    let batches = engine.batches.len();

    let retry = engine.submit_tracked(command_meta, command);
    assert!(retry.replayed);
    assert_eq!(retry.outcome, first.outcome);
    assert_eq!(engine.state.revision, revision);
    assert_eq!(engine.batches.len(), batches);
}

#[test]
fn idempotency_rejects_a_conflicting_command_origin() {
    let pack = CardPack::from_json_lines(CARDS).expect("card pack");
    let mountain = pack.id_for_oracle(MOUNTAIN).expect("Mountain");
    let p1 = PlayerId(1);
    let mut engine = MagicEngine::new(
        MatchId(*b"origin-replay-01"),
        [1; 32],
        pack,
        [(p1, vec![mountain]), (PlayerId(2), vec![mountain])],
    )
    .expect("game");
    let command = MagicCommand::PassPriority;
    let command_meta = meta(&engine, p1, 1);
    committed(&engine.submit(command_meta, command.clone()));

    let conflicting = MagicCommandMeta {
        origin: crate::CommandOrigin::PriorityPolicy {
            profile_revision: 1,
            yield_id: None,
        },
        ..command_meta
    };
    assert_eq!(
        engine.submit(conflicting, command),
        MagicOutcome::Rejected(CommandRejection::CommandIdPayloadMismatch)
    );
}

#[test]
fn multiplayer_topology_drives_priority_defenders_and_terminal_results() {
    let pack = CardPack::from_json_lines(CARDS).expect("card pack");
    let mountain = pack.id_for_oracle(MOUNTAIN).expect("Mountain");
    let players = [PlayerId(1), PlayerId(2), PlayerId(3)];
    let topology = TopologyDescriptor {
        players: players
            .into_iter()
            .enumerate()
            .map(|(seat, player)| PlayerTopology {
                seat: SeatId(u32::try_from(seat).expect("seat")),
                player,
                starting_life: 20_i64.into(),
            })
            .collect(),
        teams: Vec::new(),
        active_player: players[0],
        enabled_shared_zones: std::collections::BTreeSet::from([
            ZoneKind::Battlefield,
            ZoneKind::Exile,
            ZoneKind::Command,
        ]),
    };
    let mut engine = MagicEngine::new_with_topology(
        MatchId(*b"three-player-ffa"),
        [3; 32],
        pack,
        &topology,
        players
            .into_iter()
            .map(|player| (player, vec![mountain]))
            .collect(),
        1,
    )
    .expect("three-player game");

    for (command, holder) in players.into_iter().enumerate() {
        assert_eq!(engine.priority_holder(), Some(holder));
        committed(&engine.submit(
            meta(
                &engine,
                holder,
                u64::try_from(command + 1).expect("command"),
            ),
            MagicCommand::PassPriority,
        ));
    }
    assert_eq!(
        engine.active_flow().turn.phase,
        crate::state::PhaseKind::Combat
    );
    assert_eq!(
        engine.legal_defenders(players[0]),
        vec![players[1], players[2]]
    );

    let p2_before = engine.player(players[1]).expect("player two").life;
    let first_loss = MagicEventKind::LifeChanged {
        game: engine.state.root_game,
        player: players[1],
        before: p2_before,
        after: 0_i64.into(),
    };
    committed(&engine.commit_with_state_based(
        meta(&engine, players[0], 4),
        RulesSource::Rule(RuleTag(900)),
        vec![first_loss],
        players[0],
    ));
    assert!(matches!(engine.state.status, MatchStatus::InProgress));
    assert!(matches!(
        engine.player(players[1]).expect("player two").participation,
        PlayerParticipation::Lost { .. }
    ));
    assert_eq!(engine.next_player(players[0]), players[2]);

    let p1_before = engine.player(players[0]).expect("player one").life;
    let second_loss = MagicEventKind::LifeChanged {
        game: engine.state.root_game,
        player: players[0],
        before: p1_before,
        after: 0_i64.into(),
    };
    committed(&engine.commit_with_state_based(
        meta(&engine, players[0], 5),
        RulesSource::Rule(RuleTag(901)),
        vec![second_loss],
        players[0],
    ));
    let MatchStatus::Ended { outcomes, .. } = &engine.state.status else {
        panic!("one survivor should end the match");
    };
    assert_eq!(
        outcomes
            .iter()
            .find(|outcome| outcome.player == players[2])
            .map(|outcome| outcome.result),
        Some(WinLossDraw::Win)
    );
}

/// A defending player who can block nothing is not offered the declaration
/// before their turn (rule 802.4).
#[test]
fn a_later_defending_player_is_offered_no_blocks_before_their_turn() {
    use crate::state::{
        AttackOrigin, AttackerAssignment, BlockStatus, CombatId, CombatStage, CombatState,
        DefenderRef, PriorityState, StepKind,
    };
    let players = [PlayerId(1), PlayerId(2), PlayerId(3)];
    let pack = CardPack::from_json_lines(CARDS).unwrap();
    let bear = pack.id_for_oracle(BEARS).unwrap();
    let forest = pack.id_for_oracle(FOREST).unwrap();
    let mut topology = TopologyDescriptor::standard_two_player([players[0], players[1]], 20.into());
    topology.players.push(PlayerTopology {
        seat: SeatId(2),
        player: players[2],
        starting_life: 20.into(),
    });
    let mut engine = MagicEngine::new_with_topology(
        MatchId(*b"block-offer-turn"),
        [9; 32],
        pack,
        &topology,
        players
            .into_iter()
            .map(|player| (player, vec![bear, forest]))
            .collect(),
        2,
    )
    .unwrap();
    let mut creatures = Vec::new();
    for player in [players[0], players[1]] {
        let card = object_in(&engine, Some(player), ZoneKind::Hand, BEARS);
        creatures.push(instance_isolation::move_card(
            &mut engine,
            card,
            ZoneKind::Battlefield,
        ));
    }
    let assignment = |defender| AttackerAssignment {
        attacker: creatures[0],
        controller: players[0],
        origin: AttackOrigin::Declared,
        declared_defender: DefenderRef::Player(defender),
        current_defender: Some(DefenderRef::Player(defender)),
        defending_player: defender,
        declared_at: EventSeq(0),
        block_status: BlockStatus::Unblocked,
        band: None,
        blockers_seen: std::collections::BTreeSet::default(),
    };
    let combat = CombatState {
        id: CombatId(1),
        phase_owner: players[0],
        attacking_players: vec![players[0]],
        defending_players: vec![players[1], players[2]],
        player_attacks: std::collections::BTreeSet::default(),
        declared_defenders: std::collections::BTreeSet::new(),
        had_attackers: true,
        stage: CombatStage::AttackersDeclared,
        attackers: vec![assignment(players[1]), assignment(players[2])],
        blockers: Vec::new(),
        damage_step: None,
    };
    let address = engine.state.active_flow_address();
    let flow = engine
        .state
        .instances
        .get_mut(address.game)
        .unwrap()
        .flows
        .get_mut(address.flow)
        .unwrap();
    flow.combat = Some(combat.into());
    flow.turn.step = Some(StepKind::DeclareBlockers);
    flow.priority = PriorityState::Unavailable;
    let offered = |player| {
        engine
            .project(player)
            .actions
            .iter()
            .any(|action| action.kind == crate::VisibleActionKind::DeclareBlockers)
    };
    assert!(offered(players[1]));
    assert!(!offered(players[2]));
}

#[test]
fn defending_permanent_target_keeps_the_attackers_defender_after_combat_loss() {
    use crate::state::{
        AttackOrigin, AttackerAssignment, BlockStatus, CombatId, CombatStage, CombatState,
        DefenderRef,
    };
    let players = [PlayerId(1), PlayerId(2), PlayerId(3)];
    let pack = CardPack::from_json_lines(CARDS).unwrap();
    let bear = pack.id_for_oracle(BEARS).unwrap();
    let forest = pack.id_for_oracle(FOREST).unwrap();
    let mut topology = TopologyDescriptor::standard_two_player([players[0], players[1]], 20.into());
    topology.players.push(PlayerTopology {
        seat: SeatId(2),
        player: players[2],
        starting_life: 20.into(),
    });
    let mut engine = MagicEngine::new_with_topology(
        MatchId(*b"defender-target!"),
        [8; 32],
        pack,
        &topology,
        players
            .into_iter()
            .map(|player| (player, vec![bear, forest]))
            .collect(),
        2,
    )
    .unwrap();
    let source_card = object_in(&engine, Some(players[0]), ZoneKind::Hand, BEARS);
    let source = instance_isolation::move_card(&mut engine, source_card, ZoneKind::Battlefield);
    let mut lands = Vec::new();
    for player in [players[1], players[2]] {
        let card = object_in(&engine, Some(player), ZoneKind::Hand, FOREST);
        lands.push(instance_isolation::move_card(
            &mut engine,
            card,
            ZoneKind::Battlefield,
        ));
    }
    let other_card = object_in(&engine, Some(players[0]), ZoneKind::Hand, FOREST);
    let other = instance_isolation::move_card(&mut engine, other_card, ZoneKind::Battlefield);
    let assignment = |attacker, defender| AttackerAssignment {
        attacker,
        controller: players[0],
        origin: AttackOrigin::Declared,
        declared_defender: DefenderRef::Player(defender),
        current_defender: Some(DefenderRef::Player(defender)),
        defending_player: defender,
        declared_at: EventSeq(0),
        block_status: BlockStatus::Unblocked,
        band: None,
        blockers_seen: std::collections::BTreeSet::default(),
    };
    let mut combat = CombatState {
        id: CombatId(1),
        phase_owner: players[0],
        attacking_players: vec![players[0]],
        defending_players: vec![players[1], players[2]],
        player_attacks: std::collections::BTreeSet::default(),
        declared_defenders: std::collections::BTreeSet::new(),
        had_attackers: true,
        stage: CombatStage::BlockersDeclared,
        attackers: vec![
            assignment(source, players[1]),
            assignment(other, players[2]),
        ],
        blockers: Vec::new(),
        damage_step: None,
    };
    let captured = super::delayed_destruction::combat_role_capture::capture(
        &combat,
        source,
        &[vizier_content_magic::TriggerCapture::DefendingPlayer],
    )
    .unwrap();
    assert_eq!(captured, [crate::state::TypedValue::Player(players[1])]);
    combat.attackers.remove(0);
    let address = engine.state.active_flow_address();
    engine
        .state
        .instances
        .get_mut(address.game)
        .unwrap()
        .flows
        .get_mut(address.flow)
        .unwrap()
        .combat = Some(combat.into());
    let predicate = vizier_content_magic::TargetPredicate::DefendingPlayerPermanentTypes(vec![
        engine.pack.land_type().unwrap(),
    ]);
    let context = super::query::TargetingContext {
        observation: super::query::TargetObservation::DefendingPlayer(Some(players[1])),
        ..Default::default()
    };
    let reference = ObjectReference::Live(source);
    let legal = |land, context| {
        super::query::target_matches_with_context(
            &engine,
            &predicate,
            players[0],
            &reference,
            None,
            &TargetRef::Object(land),
            context,
        )
    };
    assert!(legal(lands[0], context));
    assert!(!legal(lands[1], context));
    assert!(!legal(lands[0], super::query::TargetingContext::default()));
    assert!(!legal(
        lands[0],
        super::query::TargetingContext {
            observation: super::query::TargetObservation::DefendingPlayer(None),
            ..Default::default()
        }
    ));
}

#[test]
fn topology_authority_answers_a_subjects_target_decision() {
    let pack = CardPack::from_json_lines(CARDS).expect("card pack");
    let mountain = pack.id_for_oracle(MOUNTAIN).expect("Mountain");
    let bolt_definition = pack.id_for_oracle(BOLT).expect("Bolt");
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"decision-control"),
        [4; 32],
        pack,
        [
            (p1, vec![mountain, bolt_definition]),
            (p2, vec![mountain; 2]),
        ],
        2,
    )
    .expect("game");
    let land = object_in(&engine, Some(p1), ZoneKind::Hand, MOUNTAIN);
    committed(&engine.submit(
        meta(&engine, p1, 1),
        MagicCommand::PlayLand { object: land },
    ));
    let land = object_in(&engine, None, ZoneKind::Battlefield, MOUNTAIN);
    engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .expect("root game")
        .decision_authority
        .insert(
            p1,
            DecisionAuthority::ControlledBy {
                player: p2,
                source: ObjectReference::Live(land),
            },
        );
    engine.state.validate().expect("controlled topology");
    let spell = object_in(&engine, Some(p1), ZoneKind::Hand, BOLT);
    let controlled_meta = MagicCommandMeta {
        actor: ActorId(102),
        ..meta(&engine, p1, 2)
    };
    let MagicOutcome::Suspended(decision) =
        engine.submit(controlled_meta, MagicCommand::CastSpell { object: spell })
    else {
        panic!("controlled cast should request targets");
    };
    assert_eq!((decision.player, decision.authority), (p1, p2));
    assert!(engine.project(p1).decision.is_none());
    let visible = engine.project(p2).decision.expect("authority decision");
    assert_eq!((visible.subject, visible.authority), (p1, p2));
    let MagicOutcome::SuspendedPayment(payment) = engine.submit(
        controlled_meta,
        decision
            .choose_single(Target::Player(p2))
            .expect("legal target"),
    ) else {
        panic!("controlled cast should request payment");
    };
    assert_eq!((payment.player, payment.authority), (p1, p2));
    let visible = engine.project(p2).payment.expect("authority payment");
    assert_eq!((visible.subject, visible.authority), (p1, p2));
    committed(&engine.submit(
        controlled_meta,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::auto_pay(),
        },
    ));
}

#[test]
fn semantic_engine_casts_replays_and_ends_game() {
    crate::game::draw_ordinal::assert_foundation();
    crate::game::case::tests::solving_checks_the_threshold_and_gates_library_access();
    crate::game::case::tests::solving_is_idempotent_and_preserves_other_designations();
    crate::game::additional_cost::behold::tests::assert_foundation();
    crate::game::counter_removal_trigger_tests::last_removal_is_separate_and_survives_readded_counter_and_checkpoint();
    crate::game::counter_removal_trigger_tests::last_removal_requires_matching_counter_ability_and_positive_transition();
    crate::game::saga::tests::final_chapter_returns_a_new_transformed_object_and_resets_counters();
    crate::game::saga::tests::return_uses_the_chapter_controller_after_control_changes();
    crate::game::saga::tests::single_faced_saga_is_exiled_but_cannot_return_transformed();
    crate::game::saga::tests::entry_variants::entry_chapter_waits_for_resolution_and_final_chapter_sacrifices();
    crate::game::saga::tests::entry_variants::crossed_chapters_are_queued_and_decreases_do_not_trigger();
    crate::game::venture_tests::assert_venture_choices();
    crate::game::command::dungeon_tests::assert_room_lifecycle();
    crate::game::class_level::tests::levels_gate_static_abilities_and_survive_checkpoints();
    crate::game::class_level::tests::a_new_incarnation_loses_levels_and_an_old_activation_cannot_level_it();
    let pack = CardPack::from_json_lines(CARDS).expect("card pack");
    let mountain = pack.id_for_oracle(MOUNTAIN).expect("Mountain");
    let bolt = pack.id_for_oracle(BOLT).expect("Bolt");
    let island = pack.id_for_oracle(ISLAND).expect("Island");
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut engine = MagicEngine::new_configured(
        MatchId(*b"semantic-game-01"),
        [1; 32],
        pack.clone(),
        [(p1, vec![bolt, mountain]), (p2, vec![island, island])],
        2,
        3,
    )
    .expect("game");
    let initial = engine.state.clone();
    let hand_land = object_in(&engine, Some(p1), ZoneKind::Hand, MOUNTAIN);
    committed(&engine.submit(
        meta(&engine, p1, 1),
        MagicCommand::PlayLand { object: hand_land },
    ));
    assert_eq!(
        engine.project(p1).priority.cause,
        PriorityGrantCause::ActionCommitted
    );
    let battlefield_land = object_in(&engine, None, ZoneKind::Battlefield, MOUNTAIN);
    assert_eq!(battlefield_land.slot, hand_land.slot);
    assert_eq!(battlefield_land.generation, hand_land.generation + 1);
    committed(&engine.submit(
        meta(&engine, p1, 2),
        MagicCommand::ActivateManaAbility {
            activation: ManaAbilityActivation {
                source: battlefield_land,
                ability_ordinal: 0,
                mana_kind: None,
                sacrifice: None,
                counters_removed: None,
            },
        },
    ));
    let bolt = object_in(&engine, Some(p1), ZoneKind::Hand, BOLT);
    let cast_meta = meta(&engine, p1, 3);
    let cast = engine.submit(cast_meta, MagicCommand::CastSpell { object: bolt });
    let MagicOutcome::Suspended(decision) = cast else {
        panic!("target decision: {cast:?}");
    };
    let outcome = engine.submit(
        meta(&engine, p1, 3),
        decision
            .choose_single(Target::Player(p2))
            .expect("legal target"),
    );
    committed(&crate::game::test_support::paid(&mut engine, outcome));
    assert_eq!(
        engine.project(p1).priority.cause,
        PriorityGrantCause::StackChanged
    );
    committed(&engine.submit(meta(&engine, p1, 4), MagicCommand::PassPriority));
    committed(&engine.submit(meta(&engine, p2, 5), MagicCommand::PassPriority));

    assert!(matches!(engine.state.status, MatchStatus::Ended { .. }));
    assert_eq!(
        engine.project(p1).priority.cause,
        PriorityGrantCause::ObjectResolved
    );
    assert_eq!(engine.player(p2).expect("player").life.get(), 0);
    assert!(matches!(
        engine.submit(meta(&engine, p1, 6), MagicCommand::PassPriority),
        MagicOutcome::Rejected(CommandRejection::GameEnded)
    ));
    let replay = MagicEngine::production_replay(initial, engine.batches()).expect("replay");
    assert_eq!(replay, engine.state);
    assert!(engine.project(p2).players[0].hand.is_empty());
}

/// The two scripted decks for the stack-trigger run.
///
/// Split out because the run passes through real draw steps and the lists
/// had to grow to outlast them, which pushed the test over the line limit.
fn stack_trigger_decks(
    pack: &CardPack,
    p1: PlayerId,
    p2: PlayerId,
) -> [(PlayerId, Vec<crate::DefinitionId>); 2] {
    let id = |oracle| pack.id_for_oracle(oracle).expect("definition");
    [
        (
            p1,
            vec![
                // Padding: the run passes through real draw steps now, and
                // an empty library ends the game before the script does.
                // The opening hand is dealt from the far end, so this sits
                // in front to leave the scripted cards where they were.
                id(PLAINS),
                id(PLAINS),
                id(PLAINS),
                id(PLAINS),
                id(PLAINS),
                id(PLAINS),
                id(PLAINS),
                id(FOREST),
                id(PLAINS),
                id(FOREST),
                id(MOUNTAIN),
                id(WARDEN),
                id(BEARS),
                id(BOLT),
                id(GROWTH),
            ],
        ),
        (
            p2,
            vec![
                id(ISLAND),
                id(ISLAND),
                id(ISLAND),
                id(ISLAND),
                id(ISLAND),
                id(ISLAND),
                id(ISLAND),
                id(ISLAND),
                id(ISLAND),
                id(ISLAND),
                id(COUNTERSPELL),
                id(BEARS),
                id(BEARS),
                id(BEARS),
                id(BEARS),
            ],
        ),
    ]
}

#[test]
fn semantic_engine_runs_stack_triggers_counter_and_pump() {
    super::max_speed_tests::max_speed_static_bonus_uses_controller_and_tracks_speed_changes();
    super::max_speed_tests::max_speed_grants_and_removes_an_activated_ability();
    super::max_speed_tests::max_speed_mana_ability_keeps_its_printed_ordinal();
    super::speed_tests::sourceless_speed_survives_departure_and_triggers_once_each_own_turn();
    super::speed_tests::countered_inherent_trigger_does_not_retrigger_and_speed_caps_at_four();
    let pack = CardPack::from_json_lines(CARDS).expect("card pack");
    let id = |oracle| pack.id_for_oracle(oracle).expect("definition");
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"semantic-stack-1"),
        [1; 32],
        pack.clone(),
        stack_trigger_decks(&pack, p1, p2),
        7,
    )
    .expect("game");
    let initial = engine.state.clone();
    let mut command = 1;

    play_and_tap(&mut engine, p1, &mut command, PLAINS);
    let warden = object_in(&engine, Some(p1), ZoneKind::Hand, WARDEN);
    submit(
        &mut engine,
        p1,
        &mut command,
        MagicCommand::CastSpell { object: warden },
    );
    pass(&mut engine, p1, &mut command);
    pass(&mut engine, p2, &mut command);
    assert_eq!(engine.creatures().len(), 1);
    advance_to_next_turn(&mut engine, &mut command);

    play_land(&mut engine, p2, &mut command, ISLAND);
    advance_to_next_turn(&mut engine, &mut command);

    play_and_tap(&mut engine, p1, &mut command, FOREST);
    let plains = object_in(&engine, None, ZoneKind::Battlefield, PLAINS);
    submit(
        &mut engine,
        p1,
        &mut command,
        MagicCommand::ActivateManaAbility {
            activation: ManaAbilityActivation {
                source: plains,
                ability_ordinal: 0,
                mana_kind: None,
                sacrifice: None,
                counters_removed: None,
            },
        },
    );
    let bears = object_in(&engine, Some(p1), ZoneKind::Hand, BEARS);
    submit(
        &mut engine,
        p1,
        &mut command,
        MagicCommand::CastSpell { object: bears },
    );
    pass(&mut engine, p1, &mut command);
    pass(&mut engine, p2, &mut command);
    assert_eq!(engine.stack_objects().len(), 1, "Warden trigger");
    pass(&mut engine, p1, &mut command);
    pass(&mut engine, p2, &mut command);
    assert_eq!(engine.player(p1).expect("player").life.get(), 21);
    advance_to_next_turn(&mut engine, &mut command);

    play_land(&mut engine, p2, &mut command, ISLAND);
    advance_to_next_turn(&mut engine, &mut command);

    play_and_tap(&mut engine, p1, &mut command, MOUNTAIN);
    let bolt = object_in(&engine, Some(p1), ZoneKind::Hand, BOLT);
    cast_target(&mut engine, p1, &mut command, bolt, Target::Player(p2));
    pass(&mut engine, p1, &mut command);
    let second_island = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .find(|object| {
            engine.card_definition(*object) == Some(id(ISLAND))
                && engine
                    .state
                    .objects()
                    .get(*object)
                    .is_some_and(|value| matches!(&value.role, crate::state::ObjectRole::Permanent(permanent) if !permanent.tapped))
        })
        .expect("untapped Island");
    submit(
        &mut engine,
        p2,
        &mut command,
        MagicCommand::ActivateManaAbility {
            activation: ManaAbilityActivation {
                source: second_island,
                ability_ordinal: 0,
                mana_kind: None,
                sacrifice: None,
                counters_removed: None,
            },
        },
    );
    let first_island = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .find(|object| {
            engine.card_definition(*object) == Some(id(ISLAND))
                && engine
                    .state
                    .objects()
                    .get(*object)
                    .is_some_and(|value| matches!(&value.role, crate::state::ObjectRole::Permanent(permanent) if !permanent.tapped))
        })
        .expect("second untapped Island");
    submit(
        &mut engine,
        p2,
        &mut command,
        MagicCommand::ActivateManaAbility {
            activation: ManaAbilityActivation {
                source: first_island,
                ability_ordinal: 0,
                mana_kind: None,
                sacrifice: None,
                counters_removed: None,
            },
        },
    );
    let counter = object_in(&engine, Some(p2), ZoneKind::Hand, COUNTERSPELL);
    let bolt_stack = *engine.stack_objects().last().expect("Bolt stack object");
    cast_target(
        &mut engine,
        p2,
        &mut command,
        counter,
        Target::Object(bolt_stack),
    );
    pass(&mut engine, p2, &mut command);
    pass(&mut engine, p1, &mut command);
    assert!(engine.stack_objects().is_empty());
    assert_eq!(engine.player(p2).expect("player").life.get(), 20);

    let forest = object_in(&engine, None, ZoneKind::Battlefield, FOREST);
    submit(
        &mut engine,
        p1,
        &mut command,
        MagicCommand::ActivateManaAbility {
            activation: ManaAbilityActivation {
                source: forest,
                ability_ordinal: 0,
                mana_kind: None,
                sacrifice: None,
                counters_removed: None,
            },
        },
    );
    let growth = object_in(&engine, Some(p1), ZoneKind::Hand, GROWTH);
    let bears = engine
        .creatures()
        .into_iter()
        .find(|object| engine.card_definition(*object) == Some(id(BEARS)))
        .expect("Bears");
    cast_target(&mut engine, p1, &mut command, growth, Target::Object(bears));
    pass(&mut engine, p1, &mut command);
    pass(&mut engine, p2, &mut command);
    let bears = engine
        .project(p1)
        .battlefield
        .into_iter()
        .find(|permanent| {
            permanent.definition == crate::VisiblePermanentDefinition::Card(id(BEARS))
        })
        .expect("visible Bears");
    assert_eq!((bears.power, bears.toughness), (Some(5), Some(5)));
    advance_to_next_turn(&mut engine, &mut command);
    let bears = engine
        .project(p1)
        .battlefield
        .into_iter()
        .find(|permanent| {
            permanent.definition == crate::VisiblePermanentDefinition::Card(id(BEARS))
        })
        .expect("visible Bears after cleanup");
    assert_eq!((bears.power, bears.toughness), (Some(2), Some(2)));
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
        engine.state
    );
}

#[path = "mixed_snow_payment_tests.rs"]
mod mixed_snow_payment;

#[path = "snow_mana_tests.rs"]
mod snow_mana;

#[path = "ice_packet_tests.rs"]
mod ice_packet;

#[path = "ice_destruction_tests.rs"]
mod ice_destruction;
#[path = "ice_integration_tests.rs"]
mod ice_integration;
#[path = "turn_history_tests.rs"]
mod turn_history;
#[path = "turn_history_reconstruction_tests.rs"]
mod turn_history_reconstruction;

#[test]
fn suspend_preserves_exact_source_and_expires_haste_on_control_loss() {
    super::attached_restriction_ignore_tests::locking_a_declared_attacker_preserves_its_combat_damage();
    super::attached_restriction_ignore_tests::exile_payment_is_atomic_replayable_and_expires_for_the_paying_player();
    super::attached_restriction_ignore_tests::sacrifice_payment_accepts_any_controlled_permanent_and_retains_other_players_restrictions();
    super::plot_tests::plot_is_a_special_action_and_permission_is_turn_owner_and_incarnation_bound(
    );
    super::rebound_tests::replacement_requires_hand_origin_and_an_actual_cast();
    super::rebound_tests::successful_resolution_arms_one_trigger_for_exact_exile_successor();
    super::rebound_tests::leaving_and_returning_to_exile_cannot_restore_the_delayed_cast();
    super::suspend::tests::only_the_printed_suspend_ability_is_the_hand_action();
    super::suspend_control::tests::marker_clears_on_first_control_change();
}

#[test]
fn suspend_special_action_ignores_casting_targets() {
    super::plot_tests::becoming_plotted_triggers_once_and_ordinary_exile_does_not();
    super::plot_tests::library_choice_shows_only_the_inspected_prefix_and_can_be_declined();
    super::suspend::tests::suspension_does_not_require_casting_targets();
}
