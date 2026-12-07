use vizier_core::{ActorId, CheckedI64, ClientCommandId, MatchId, ObjectId, PlayerId};

use super::test_support::*;
use super::{
    AttackBand, BlockAssignment, CombatDamageChoice, CombatDamageTarget, CommandRejection,
    MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome, ManaAbilityActivation, Target,
    ViewerProjection, VisibleActionKind,
};
use crate::CardPack;
use crate::state::{
    CombatStage, DamageState, Duration, EffectKind, MagicEventKind, MatchStatus, ObjectReference,
    ObjectRole, PermanentState, PhaseKind, PriorityState, RegionPlacement, RuleTag, RulesSource,
    StepKind, TurnIdRef, TypedValue, ZoneChangeContext, ZoneChangeRequest, ZoneKind,
    propose_zone_changes,
};

const FIRST_STRIKER: &str = "00000000-0000-4000-8000-000000000031";
/// A first striker too small to kill an ordinary blocker, so the blocker
/// lives to deal its own damage in the second step.
const SMALL_FIRST_STRIKER: &str = "00000000-0000-4000-8000-000000000051";
const DOUBLE_STRIKER: &str = "00000000-0000-4000-8000-000000000032";
const FLYER: &str = "00000000-0000-4000-8000-000000000033";
const DEFENDER: &str = "00000000-0000-4000-8000-000000000034";
const FORESTWALKER: &str = "00000000-0000-4000-8000-000000000035";
const VIGILANT: &str = "00000000-0000-4000-8000-000000000036";
const TRAMPLER: &str = "00000000-0000-4000-8000-000000000037";
const BASILISK_TRIGGER: &str = "00000000-0000-4000-8000-000000000038";
const TOUGH_BLOCKER: &str = "00000000-0000-4000-8000-000000000039";
const WALL_BLOCKER: &str = "00000000-0000-4000-8000-000000000040";
const BLOCK_RELATION_TRIGGER: &str = "00000000-0000-0000-0000-00000000c201";
const COLOR_RELATION_TRIGGER: &str = "00000000-0000-0000-0000-00000000c202";
const GREEN_COMBAT_TARGET: &str = "00000000-0000-0000-0000-00000000c203";
const BANDER: &str = "00000000-0000-4000-8000-000000000041";
const FLYING_BANDER: &str = "00000000-0000-4000-8000-000000000042";
const BODYGUARD: &str = "00000000-0000-4000-8000-000000000043";
const FEARFUL: &str = "00000000-0000-4000-8000-000000000046";
const BLACK_BLOCKER: &str = "00000000-0000-4000-8000-000000000047";
const ARTIFACT_BLOCKER: &str = "00000000-0000-4000-8000-000000000048";
const TWO_HEADED_BLOCKER: &str = "00000000-0000-4000-8000-000000000049";
const MENACE: &str = "00000000-0000-4000-8000-000000000050";
const VENOMOUS_BREATH: &str = "00000000-0000-4000-8000-000000000801";
const VENOMOUS_ATTACKER: &str = "00000000-0000-4000-8000-000000000802";
const VENOMOUS_BLOCKER: &str = "00000000-0000-4000-8000-000000000803";

const ATTACK_PAYMENT_SOURCE: &str = "00000000-0000-4000-8000-0000000000a1";
const ATTACK_PAYMENT_CREATURE: &str = "00000000-0000-4000-8000-0000000000a2";
const ATTACK_PAYMENT_BYSTANDER: &str = "00000000-0000-4000-8000-0000000000a3";

fn combat_keyword_cards() -> String {
    format!(
        "{CARDS}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000031","name":"First Striker","layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Warrior","oracle_text":"First strike","power":"2","toughness":"2","keywords":["First strike"],"produced_mana":null}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000051","name":"Small First Striker","layout":"normal","mana_cost":"{G}","type_line":"Creature — Warrior","oracle_text":"First strike","power":"1","toughness":"2","keywords":["First strike"],"produced_mana":null}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000032","name":"Double Striker","layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Warrior","oracle_text":"Double strike","power":"2","toughness":"2","keywords":["Double strike"],"produced_mana":null}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000033","name":"Sky Creature","layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Bird","oracle_text":"Flying","power":"2","toughness":"2","keywords":["Flying"],"produced_mana":null}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000034","name":"Wall Creature","layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Wall","oracle_text":"Defender","power":"0","toughness":"4","keywords":["Defender"],"produced_mana":null}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000035","name":"Forestwalker","layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Dryad","oracle_text":"Forestwalk","power":"2","toughness":"2","keywords":["Landwalk","Forestwalk"],"produced_mana":null}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000036","name":"Vigilant Creature","layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Soldier","oracle_text":"Vigilance","power":"2","toughness":"2","keywords":["Vigilance"],"produced_mana":null}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000037","name":"Trampling Creature","layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Beast","oracle_text":"Trample","power":"5","toughness":"5","keywords":["Trample"],"produced_mana":null}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000041","name":"Rules Bander","layout":"normal","mana_cost":"{W}","type_line":"Creature — Soldier","oracle_text":"Banding","power":"1","toughness":"1","keywords":["Banding"],"produced_mana":null}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000042","name":"Flying Rules Bander","layout":"normal","mana_cost":"{1}{W}","type_line":"Creature — Pegasus","oracle_text":"Flying; banding","power":"1","toughness":"1","keywords":["Flying","Banding"],"produced_mana":null}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000046","name":"Fearful Creature","layout":"normal","mana_cost":"{1}{B}","type_line":"Creature — Shade","oracle_text":"Fear","power":"2","toughness":"2","keywords":["Fear"],"produced_mana":null}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000047","name":"Black Blocker","layout":"normal","mana_cost":"{1}{B}","type_line":"Creature — Knight","oracle_text":"","power":"2","toughness":"2","colors":["B"],"keywords":[],"produced_mana":null}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000048","name":"Artifact Blocker","layout":"normal","mana_cost":"{2}","type_line":"Artifact Creature — Golem","oracle_text":"","power":"2","toughness":"2","colors":[],"keywords":[],"produced_mana":null}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000049","name":"Two-Headed Blocker","layout":"normal","mana_cost":"{4}{R}","type_line":"Creature — Giant","oracle_text":"Trample\nThis creature can block an additional creature each combat.","power":"4","toughness":"4","keywords":["Trample"],"produced_mana":null}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000050","name":"Menace Creature","layout":"normal","mana_cost":"{1}{R}","type_line":"Creature — Beast","oracle_text":"Menace","power":"2","toughness":"2","keywords":["Menace"],"produced_mana":null}"#
    )
}

fn attack_payment_cards() -> String {
    format!(
        "{CARDS}\n{}\n{}\n{}",
        r#"{"oracle_id":"00000000-0000-4000-8000-0000000000a1","name":"Typed Green Attack Tax","layout":"normal","mana_cost":"{2}{U}{B}","type_line":"Enchantment","oracle_text":"Green creatures can't attack unless their controller sacrifices a land of their choice for each green creature they control that's attacking.","colors":["U","B"],"keywords":[]}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-0000000000a2","name":"Typed Green Attacker","layout":"normal","mana_cost":"{G}","type_line":"Creature — Elf","oracle_text":"","power":"2","toughness":"2","colors":["G"],"keywords":[]}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-0000000000a3","name":"Typed White Attacker","layout":"normal","mana_cost":"{W}","type_line":"Creature — Soldier","oracle_text":"","power":"2","toughness":"2","colors":["W"],"keywords":[]}"#,
    )
}

fn basilisk_trigger_cards() -> String {
    format!(
        "{CARDS}\n{}\n{}\n{}",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000038","name":"Rules Basilisk","layout":"normal","mana_cost":"{2}{G}","type_line":"Creature — Basilisk","oracle_text":"Whenever this creature blocks or becomes blocked by a non-Wall creature, destroy that creature at end of combat.","power":"0","toughness":"1","keywords":[],"produced_mana":null}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000039","name":"Tough Blocker","layout":"normal","mana_cost":"{2}{G}","type_line":"Creature — Beast","oracle_text":"","power":"1","toughness":"5","keywords":[],"produced_mana":null}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000040","name":"Wall Blocker","layout":"normal","mana_cost":"{2}{G}","type_line":"Creature — Wall","oracle_text":"Defender","power":"0","toughness":"5","keywords":["Defender"],"produced_mana":null}"#,
    )
}

fn combat_relation_cards() -> String {
    format!(
        "{CARDS}\n{}\n{}\n{}",
        r#"{"oracle_id":"00000000-0000-0000-0000-00000000c201","name":"Generic Creature Relation","layout":"normal","mana_cost":"{2}{G}","type_line":"Creature — Gorgon","oracle_text":"Whenever this creature blocks a creature, destroy that creature at end of combat.","power":"0","toughness":"5","keywords":[]}"#,
        r#"{"oracle_id":"00000000-0000-0000-0000-00000000c202","name":"Generic Color Relation","layout":"normal","mana_cost":"{2}{B}","type_line":"Creature — Horror","oracle_text":"Whenever this creature blocks or becomes blocked by a green or white creature, destroy that creature at end of combat.","power":"0","toughness":"5","colors":["B"],"keywords":[]}"#,
        r#"{"oracle_id":"00000000-0000-0000-0000-00000000c203","name":"Generic Green Combat Target","layout":"normal","mana_cost":"{G}","type_line":"Creature — Elf","oracle_text":"","power":"0","toughness":"5","colors":["G"],"keywords":[]}"#,
    )
}

fn venomous_breath_cards() -> String {
    format!(
        "{CARDS}\n{}\n{}\n{}",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000801","name":"Venomous Breath","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Choose target creature. At this turn's next end of combat, destroy all creatures that blocked or were blocked by it this turn."}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000802","name":"Venomous Attacker","layout":"normal","mana_cost":"{0}","type_line":"Creature — Beast","oracle_text":"","power":"0","toughness":"5"}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000803","name":"Venomous Blocker","layout":"normal","mana_cost":"{0}","type_line":"Creature — Beast","oracle_text":"","power":"0","toughness":"5"}"#,
    )
}

#[path = "balance_tests.rs"]
mod balance;
#[path = "banding_tests.rs"]
mod banding;
#[path = "combat_bands_with_other_tests.rs"]
mod bands_with_other;
#[path = "combat_blocker_count_tests.rs"]
mod blocker_count;
#[path = "combat_blocker_power_tests.rs"]
mod blocker_power;
#[path = "combat_checkpoint_tests.rs"]
mod checkpoint;
#[path = "combat_color_block_power_tests.rs"]
mod color_block_power;
#[path = "combat_damage_tests.rs"]
mod damage;
#[path = "damage_as_unblocked_tests.rs"]
pub(in crate::game) mod damage_as_unblocked;
#[path = "damage_redirection_tests.rs"]
mod damage_redirection;
#[path = "combat_empty_tests.rs"]
mod empty;
#[path = "end_step_condition_tests.rs"]
mod end_step_condition;
#[path = "final_lane_tests.rs"]
mod final_lane;
#[path = "flanking_tests.rs"]
mod flanking;
#[path = "combat_history_tests.rs"]
mod history;
#[path = "ice_upkeep_capability_tests.rs"]
mod ice_capability;
#[path = "inspired_tests.rs"]
mod inspired;
#[path = "island_dependency_tests.rs"]
mod island_dependency;
#[path = "island_sanctuary_tests.rs"]
mod island_sanctuary;
#[path = "jandors_ring_tests.rs"]
mod jandors_ring;
#[path = "library_of_leng_tests.rs"]
mod library_of_leng;
#[path = "lich_tests.rs"]
mod lich;
#[path = "linked_exile_tests.rs"]
mod linked_exile;
#[path = "combat_loss_tests.rs"]
mod loss;
#[path = "optional_sacrifice_tests.rs"]
mod optional_sacrifice;
#[path = "outside_game_replacement_tests.rs"]
mod outside_game_replacement;
#[path = "permanent_tap_trigger_tests.rs"]
mod permanent_tap_trigger;
#[path = "combat_protocol_tests.rs"]
mod protocol;
#[path = "random_card_tests.rs"]
mod random_card;
#[path = "resolution_staged_spell_tests.rs"]
mod resolution_staged_spell;
#[path = "combat_static_restriction_tests.rs"]
mod static_restriction;
#[path = "time_vault_tests.rs"]
pub(crate) mod time_vault;
#[path = "unblocked_trigger_tests.rs"]
mod unblocked_trigger;
#[path = "upkeep_trigger_tests.rs"]
mod upkeep_trigger;
#[test]
fn summoning_sickness_expires_on_controllers_next_turn() {
    super::enlist_player_view_tests::enlist_views_roundtrip_and_rebuild_each_declaration_choice();
    super::enlist_attack::tests::enlist_domain_excludes_attackers_foreign_sick_and_already_used_creatures();
    super::enlist_attack::tests::enlist_choice_checkpoint_resolves_separate_reflexive_power_trigger(
    );
    super::exert::tests::repeated_exert_is_not_a_tap_and_skips_exactly_one_untap_with_replay();
    super::exert::tests::exert_remembers_its_player_and_a_new_incarnation_does_not_inherit_it();
    super::exert::tests::typed_exert_action_executes_without_tapping();
    super::exert::tests::attack_exert_choice_is_optional_validated_and_replayed_before_triggers();
    let (mut engine, _, mut driver, bear, _) = setup_two_bears(MatchId(*b"summoning-sick-1"));
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let opening_turn = engine.active_flow().turn.turn;
    assert_eq!(engine.rules_query().previous_completed_turn(p1), None);
    let entered_this_turn = engine.state.next_timestamp;
    let ObjectRole::Permanent(permanent) = &mut engine
        .state
        .objects_mut()
        .get_mut(bear)
        .expect("summoning-sick bear")
        .role
    else {
        panic!("bear permanent");
    };
    permanent.controlled_since = entered_this_turn;
    engine.initial_state = crate::game::share_state(engine.state.clone());
    driver.enter_attack_declaration(&mut engine);
    assert!(!engine.can_attack(bear, p1));
    let view = engine.project(p1);
    let attack = view
        .actions
        .iter()
        .find(|offer| offer.kind == VisibleActionKind::DeclareAttackers)
        .expect("attack offer");
    assert!(attack.object_candidates.is_empty());
    driver.rejected(
        &mut engine,
        p1,
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: vec![bear],
            defender: PlayerId(2),
            bands: Vec::new(),
        },
        CommandRejection::IllegalAttacker,
    );
    driver.commit(
        &mut engine,
        p1,
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: Vec::new(),
            defender: PlayerId(2),
            bands: Vec::new(),
        },
    );
    driver.finish_turn(&mut engine);
    let opponent_turn = engine.active_flow().turn.turn;
    assert_eq!(
        engine.rules_query().previous_completed_turn(p1),
        Some(opening_turn)
    );
    assert_eq!(engine.rules_query().previous_completed_turn(p2), None);
    driver.enter_main(&mut engine);
    driver.finish_turn(&mut engine);
    assert_eq!(
        engine.rules_query().previous_completed_turn(p1),
        Some(opening_turn)
    );
    assert_eq!(
        engine.rules_query().previous_completed_turn(p2),
        Some(opponent_turn)
    );
    driver.enter_main(&mut engine);
    driver.enter_attack_declaration(&mut engine);
    assert!(engine.can_attack(bear, p1));
    let game = engine.state.root_game;
    let flow = engine.active_flow_id();
    let turn = engine.active_flow().turn.turn;
    let created_at = engine.state.next_timestamp;
    engine
        .state
        .effects_mut()
        .insert_with(|id| crate::state::EffectState {
            id,
            game,
            flow: Some(flow),
            source: RulesSource::Rule(RuleTag(997)),
            controller: Some(p2),
            created_at,
            duration: Duration::UntilEndOfTurn(TurnIdRef { game, flow, turn }),
            program: super::query::CORE_SPELL_PROGRAM,
            kind: EffectKind::Query(crate::state::RuleQueryEffect {
                kind: crate::state::RuleQueryKind::Restriction,
                query: super::rule_query_effect::CANT_ATTACK,
                predicate: None,
                priority: 0,
            }),
            captured: vec![TypedValue::Player(p2)],
        })
        .expect("cant-attack effect");
    assert!(!engine.can_attack(bear, p1));
}
#[test]
fn blocked_bears_die_simultaneously_without_player_damage() {
    super::skulk::tests::power_changes_refresh_permission_but_do_not_undo_declared_blocks();
    super::combat_targeting_tests::activated_ability_can_target_an_attacker_or_blocker();
    let (mut engine, initial, mut driver, attacker, blocker) =
        setup_two_bears(MatchId(*b"bears-trade-test"));
    declare_attack(&mut engine, &mut driver, attacker);
    driver.commit(
        &mut engine,
        PlayerId(2),
        MagicCommand::DeclareBlockers {
            blocks: vec![BlockAssignment { blocker, attacker }],
        },
    );
    driver.pass_window(&mut engine);

    assert_eq!(engine.player(PlayerId(1)).expect("player").life.get(), 20);
    assert_eq!(engine.player(PlayerId(2)).expect("player").life.get(), 20);
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .len(),
        4
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(1))))
            .len(),
        1
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(2))))
            .len(),
        1
    );
    let batch = engine.batches().last().expect("combat damage batch");
    let damage = batch
        .events
        .iter()
        .map(|event| &event.kind)
        .find_map(|mutation| match mutation {
            MagicEventKind::DamageDealt(damage) => Some(damage),
            _ => None,
        })
        .expect("semantic combat damage");
    assert_eq!(damage.assignments.len(), 2);
    assert!(
        damage
            .assignments
            .iter()
            .all(|assignment| assignment.combat)
    );
    assert!(damage.assignments.iter().any(|assignment| {
        assignment.source == ObjectReference::Live(attacker)
            && matches!(
                assignment.recipients.as_slice(),
                [crate::state::DamageRecipient::Object { object, amount }]
                    if *object == blocker && amount.get() == 2
            )
    }));
    assert!(damage.assignments.iter().any(|assignment| {
        assignment.source == ObjectReference::Live(blocker)
            && matches!(
                assignment.recipients.as_slice(),
                [crate::state::DamageRecipient::Object { object, amount }]
                    if *object == attacker && amount.get() == 2
            )
    }));
    let deaths = batch
        .events
        .iter()
        .map(|event| &event.kind)
        .find_map(|mutation| match mutation {
            MagicEventKind::ZoneChanged(batch) if batch.transitions.len() == 2 => Some(batch),
            _ => None,
        })
        .expect("simultaneous deaths");
    assert_eq!(deaths.transitions.len(), 2);
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
        engine.state
    );
}

#[test]
fn unblocked_bear_deals_two_damage() {
    super::wither_tests::wither_and_infect_share_creature_counters_and_preserve_poison();
    super::wither_tests::wither_combat_loses_life_and_still_gains_lifelink();
    super::wither_tests::wither_noncombat_replays_counter_consequences_and_preserves_deathtouch();
    super::wither_tests::wither_player_damage_triggers_speed_increase();
    super::wither_tests::wither_uses_last_known_source_and_keeps_noncreature_damage_ordinary();
    super::combat_targeting_tests::targeted_prevention_protects_a_recipient_from_combat_damage();
    super::infect_tests::infect_and_ordinary_damage_mix_and_invalid_counters_roll_back();
    super::infect_tests::infect_combat_poisons_without_life_loss_and_still_gains_lifelink();
    super::infect_tests::infect_noncombat_replays_counter_consequences_and_preserves_deathtouch();
    super::infect_tests::infect_uses_last_known_source_and_keeps_noncreature_damage_ordinary();
    super::damage_toxic_tests::combat_adds_poison_without_a_trigger_and_replays();
    super::damage_toxic_tests::only_positive_combat_damage_to_players_gives_total_toxic_value();
    super::life_change_triggers::gain_tests::gain_observations_use_controller_and_do_not_match_losses();
    super::life_change_triggers::gain_tests::simultaneous_lifelink_sources_produce_separate_gains();
    super::life_gain_prohibition_tests::prohibition_applies_to_both_players_ordered_changes_lifelink_and_raw_events();
    super::lifelink_tests::assert_lifelink_behavior();
    super::life_gain_increase::tests::current_controller_and_separate_events_qualify_increases();
    let (mut engine, initial, mut driver, attacker, _) =
        setup_two_bears(MatchId(*b"bear-hit-test-01"));
    declare_attack(&mut engine, &mut driver, attacker);
    resolve_unblocked_combat(&mut engine, &mut driver);

    assert_eq!(engine.player(PlayerId(2)).expect("player").life.get(), 18);
    let damage = engine
        .batches()
        .last()
        .expect("combat damage batch")
        .events
        .iter()
        .map(|event| &event.kind)
        .find_map(|mutation| match mutation {
            MagicEventKind::DamageDealt(damage) => Some(damage),
            _ => None,
        })
        .expect("semantic combat damage");
    assert_eq!(
        damage.assignments[0].source,
        ObjectReference::Live(attacker)
    );
    assert!(damage.assignments[0].combat);
    assert!(matches!(
        damage.assignments[0].recipients.as_slice(),
        [crate::state::DamageRecipient::Player { player, amount, .. }]
            if *player == PlayerId(2) && amount.get() == 2
    ));
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
        engine.state
    );
}

#[test]
fn negative_power_never_increases_a_defenders_life() {
    let (mut engine, _, mut driver, attacker, _) = setup_two_bears(MatchId(*b"negative-power-1"));
    change_power(&mut engine, attacker, -3);
    let initial = engine.state.clone();
    engine.batches.clear();

    declare_attack(&mut engine, &mut driver, attacker);
    resolve_unblocked_combat(&mut engine, &mut driver);

    assert_eq!(engine.player(PlayerId(2)).expect("player").life.get(), 20);
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
        engine.state
    );
}

#[test]
fn first_strike_kills_a_blocker_before_the_regular_damage_step() {
    let cards = combat_keyword_cards();
    let (mut engine, initial, mut driver, attacker, blocker) =
        setup_two_creatures(MatchId(*b"first-strike-001"), &cards, FIRST_STRIKER, BEARS);
    declare_attack(&mut engine, &mut driver, attacker);
    driver.commit(
        &mut engine,
        PlayerId(2),
        MagicCommand::DeclareBlockers {
            blocks: vec![BlockAssignment { blocker, attacker }],
        },
    );

    driver.pass_window(&mut engine);
    assert_eq!(
        engine.active_flow().turn.step,
        Some(StepKind::FirstStrikeCombatDamage)
    );
    assert!(engine.state.objects().get(blocker).is_none());
    assert_eq!(
        engine
            .state
            .objects()
            .get(attacker)
            .and_then(|object| match &object.role {
                ObjectRole::Permanent(permanent) => Some(permanent.damage.marked.get()),
                _ => None,
            }),
        Some(0)
    );

    driver.pass_window(&mut engine);
    assert_eq!(engine.active_flow().turn.step, Some(StepKind::CombatDamage));
    assert_eq!(engine.player(PlayerId(2)).expect("player").life.get(), 20);
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
        engine.state
    );
}

/// A surviving blocker retains its status after killing its last attacker.
/// Its empty attacker list must survive damage-step advancement and replay.
/// The retained test name describes the former failure, rather than CR 509.1g.
#[test]
fn a_blocker_that_kills_its_only_attacker_leaves_the_damage_step_with_it() {
    let cards = combat_keyword_cards();
    let (mut engine, initial, mut driver, attacker, blocker) = setup_two_creatures(
        MatchId(*b"first-strike-002"),
        &cards,
        SMALL_FIRST_STRIKER,
        BEARS,
    );
    declare_attack(&mut engine, &mut driver, attacker);
    driver.commit(
        &mut engine,
        PlayerId(2),
        MagicCommand::DeclareBlockers {
            blocks: vec![BlockAssignment { blocker, attacker }],
        },
    );

    driver.pass_window(&mut engine);
    assert_eq!(
        engine.active_flow().turn.step,
        Some(StepKind::FirstStrikeCombatDamage)
    );
    // One power of first strike does not kill a two-toughness blocker.
    assert_eq!(marked_damage(&engine, blocker), Some(1));

    driver.pass_window(&mut engine);
    assert_eq!(engine.active_flow().turn.step, Some(StepKind::CombatDamage));
    assert!(
        engine.state.objects().get(attacker).is_none(),
        "the blocker's two power kills a two-toughness first striker"
    );
    assert_eq!(marked_damage(&engine, blocker), Some(1));

    let combat = engine.active_flow().combat.as_ref().expect("combat");
    assert!(combat.attackers.is_empty());
    assert_eq!(combat.blockers.len(), 1);
    assert_eq!(combat.blockers[0].blocker, blocker);
    assert!(combat.blockers[0].attackers.is_empty());
    let record = engine.serialization_record();
    let restored = MagicEngine::from_serialization_record(engine.pack.clone(), record)
        .expect("restore combat with a blocker but no attackers");
    assert_eq!(restored.state, engine.state);
    for player in [PlayerId(1), PlayerId(2)] {
        assert_eq!(restored.project(player), engine.project(player));
        let graph = engine
            .semantic_reference_graph(player)
            .expect("recipient graph");
        assert_eq!(graph.combat.as_ref().expect("combat").blockers.len(), 1);
        assert_eq!(
            restored
                .semantic_reference_graph(player)
                .expect("restored graph"),
            graph
        );
    }

    // The step is left rather than offered again.
    driver.pass_window(&mut engine);
    assert_eq!(
        engine.active_flow().turn.step,
        Some(StepKind::EndOfCombat),
        "a refused transaction would leave the step where it was"
    );
    assert_eq!(engine.player(PlayerId(2)).expect("player").life.get(), 20);
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
        engine.state
    );
}

/// Damage marked on a permanent, or `None` once it has left the battlefield.
fn marked_damage(engine: &MagicEngine, object: ObjectId) -> Option<i64> {
    engine
        .state
        .objects()
        .get(object)
        .and_then(|object| match &object.role {
            ObjectRole::Permanent(permanent) => Some(permanent.damage.marked.get()),
            _ => None,
        })
}

#[test]
fn ground_creature_cannot_block_flying_attacker() {
    super::shadow_tests::shadow_blocking_is_symmetric_and_respects_other_restrictions();
    super::flying_only_block_tests::flying_only_block_restriction_matches_preview_and_command();
    super::combat_horsemanship_tests::only_horsemanship_blocks_horsemanship_and_ground_creatures_stay_blockable();
    let cards = combat_keyword_cards();
    let (mut engine, _, mut driver, attacker, blocker) =
        setup_two_creatures(MatchId(*b"flying-block-001"), &cards, FLYER, BEARS);
    declare_attack(&mut engine, &mut driver, attacker);
    let view = engine.project(PlayerId(2));
    let preview = view
        .actions
        .iter()
        .find(|a| a.kind == VisibleActionKind::DeclareBlockers)
        .and_then(|a| a.preview.as_ref())
        .expect("public block preview");
    assert!(preview.blocks.iter().all(|option| option.groups.is_empty()));

    driver.rejected(
        &mut engine,
        PlayerId(2),
        MagicCommand::DeclareBlockers {
            blocks: vec![BlockAssignment { blocker, attacker }],
        },
        CommandRejection::IllegalBlocker,
    );
}

#[test]
fn nonartifact_nonblack_creature_cannot_block_fearful_attacker() {
    super::skulk::tests::signed_current_powers_and_other_evasions_control_declaration();
    super::intimidate::tests::block_permission_uses_artifacts_or_any_shared_current_color();
    super::intimidate::tests::printed_intimidate_controls_blocking_and_combines_with_other_restrictions();
    let cards = combat_keyword_cards();
    let (mut engine, _, mut driver, attacker, blocker) =
        setup_two_creatures(MatchId(*b"fear-reject-test"), &cards, FEARFUL, BEARS);
    declare_attack(&mut engine, &mut driver, attacker);
    driver.rejected(
        &mut engine,
        PlayerId(2),
        MagicCommand::DeclareBlockers {
            blocks: vec![BlockAssignment { blocker, attacker }],
        },
        CommandRejection::IllegalBlocker,
    );
    blocker_count::mandatory_blocks_maximize_only_legal_declarations();
    blocker_count::zero_and_one_blocker_are_legal_but_multiple_blockers_are_rejected();
    menace_attacker_requires_two_or_more_blockers();
}

/// Grants `player` this combat's blocker declaration, as a resolved
/// "you choose which creatures block" spell does.
fn grant_blocker_control(engine: &mut MagicEngine, player: PlayerId) {
    let game = engine.state.root_game;
    let flow = engine.active_flow_id();
    let created_at = engine.state.next_timestamp;
    engine
        .state
        .effects_mut()
        .insert_with(|id| crate::state::EffectState {
            id,
            game,
            flow: Some(flow),
            source: RulesSource::Rule(RuleTag(997)),
            controller: Some(player),
            created_at,
            duration: Duration::Permanent,
            program: super::query::CORE_SPELL_PROGRAM,
            kind: EffectKind::Query(crate::state::RuleQueryEffect {
                kind: crate::state::RuleQueryKind::Permission,
                query: super::rule_query_effect::CONTROL_BLOCKERS,
                predicate: None,
                priority: 0,
            }),
            captured: vec![TypedValue::Player(player)],
        })
        .expect("blocker-control effect");
}

/// While one player chooses this combat's blocks, the defending player no
/// longer declares them and the chooser assigns the defender's creatures.
#[test]
fn blocker_control_moves_the_declaration_off_the_defending_player() {
    let cards = combat_keyword_cards();
    let (mut engine, _, mut driver, attackers, blockers) =
        setup_battlefield(MatchId(*b"blocker-control1"), &cards, &[BEARS], &[BEARS]);
    let attacker = attackers[0];
    declare_attack(&mut engine, &mut driver, attacker);
    grant_blocker_control(&mut engine, PlayerId(1));
    let block = MagicCommand::DeclareBlockers {
        blocks: vec![BlockAssignment {
            blocker: blockers[0],
            attacker,
        }],
    };
    driver.rejected(
        &mut engine,
        PlayerId(2),
        block.clone(),
        CommandRejection::NotDefendingPlayer,
    );
    driver.commit(&mut engine, PlayerId(1), block);
    let combat = engine.active_flow().combat.clone().expect("combat");
    assert_eq!(
        combat
            .blockers
            .iter()
            .map(|blocker| (blocker.blocker, blocker.controller))
            .collect::<Vec<_>>(),
        vec![(blockers[0], PlayerId(2))],
        "a declared blocker keeps its own controller"
    );
}

/// Menace restricts the declaration as a whole: one blocker is illegal, two
/// are legal, and leaving the attacker unblocked stays legal.
fn menace_attacker_requires_two_or_more_blockers() {
    let cards = combat_keyword_cards();
    let menace_combat = |match_id| {
        let (mut engine, _, mut driver, attackers, blockers) =
            setup_battlefield(match_id, &cards, &[MENACE], &[BEARS, BEARS]);
        declare_attack(&mut engine, &mut driver, attackers[0]);
        (engine, driver, attackers[0], blockers)
    };

    let (mut engine, mut driver, attacker, blockers) = menace_combat(MatchId(*b"menace-block-one"));
    driver.rejected(
        &mut engine,
        PlayerId(2),
        MagicCommand::DeclareBlockers {
            blocks: vec![BlockAssignment {
                blocker: blockers[0],
                attacker,
            }],
        },
        CommandRejection::IllegalBlocker,
    );

    let (mut engine, mut driver, attacker, blockers) = menace_combat(MatchId(*b"menace-block-two"));
    driver.commit(
        &mut engine,
        PlayerId(2),
        MagicCommand::DeclareBlockers {
            blocks: blockers
                .iter()
                .map(|blocker| BlockAssignment {
                    blocker: *blocker,
                    attacker,
                })
                .collect(),
        },
    );
    let combat = engine.active_flow().combat.as_ref().expect("combat");
    assert_eq!(combat.blockers.len(), 2);

    let (mut engine, mut driver, _, _) = menace_combat(MatchId(*b"menace-block-nil"));
    driver.commit(
        &mut engine,
        PlayerId(2),
        MagicCommand::DeclareBlockers { blocks: Vec::new() },
    );
}

#[test]
fn black_and_artifact_creatures_can_block_fearful_attacker() {
    let cards = combat_keyword_cards();
    for (match_id, blocker_definition) in [
        (MatchId(*b"fear-black-test1"), BLACK_BLOCKER),
        (MatchId(*b"fear-artifact001"), ARTIFACT_BLOCKER),
    ] {
        let (mut engine, _, mut driver, attacker, blocker) =
            setup_two_creatures(match_id, &cards, FEARFUL, blocker_definition);
        declare_attack(&mut engine, &mut driver, attacker);
        driver.commit(
            &mut engine,
            PlayerId(2),
            MagicCommand::DeclareBlockers {
                blocks: vec![BlockAssignment { blocker, attacker }],
            },
        );
    }
}

#[test]
fn additional_block_capacity_allows_one_blocker_to_block_two_attackers() {
    let cards = combat_keyword_cards();
    let (mut engine, _, mut driver, attackers, blockers) = setup_battlefield(
        MatchId(*b"twohead-block-01"),
        &cards,
        &[BEARS, BEARS],
        &[TWO_HEADED_BLOCKER],
    );
    driver.enter_attack_declaration(&mut engine);
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: attackers.clone(),
            defender: PlayerId(2),
            bands: Vec::new(),
        },
    );
    driver.pass_window(&mut engine);
    driver.commit(
        &mut engine,
        PlayerId(2),
        MagicCommand::DeclareBlockers {
            blocks: attackers
                .iter()
                .map(|attacker| BlockAssignment {
                    blocker: blockers[0],
                    attacker: *attacker,
                })
                .collect(),
        },
    );

    let combat = engine.active_flow().combat.as_ref().expect("combat");
    assert_eq!(combat.blockers.len(), 1);
    assert_eq!(combat.blockers[0].attackers, attackers.clone());

    driver.pass_window(&mut engine);
    let active_sources = engine
        .project(PlayerId(1))
        .actions
        .iter()
        .filter(|offer| offer.kind == VisibleActionKind::AssignCombatDamage)
        .filter_map(|offer| offer.source)
        .collect::<Vec<_>>();
    let defending_sources = engine
        .project(PlayerId(2))
        .actions
        .iter()
        .filter(|offer| offer.kind == VisibleActionKind::AssignCombatDamage)
        .filter_map(|offer| offer.source)
        .collect::<Vec<_>>();
    assert!(active_sources.is_empty());
    assert_eq!(defending_sources.len(), 1);

    driver.commit(
        &mut engine,
        PlayerId(2),
        MagicCommand::AssignCombatDamage {
            assignments: attackers
                .into_iter()
                .map(|attacker| CombatDamageChoice {
                    source: blockers[0],
                    recipient: CombatDamageTarget::Object(attacker),
                    amount: 2,
                })
                .collect(),
        },
    );
}

#[test]
fn ordinary_blocker_cannot_block_two_attackers() {
    let cards = combat_keyword_cards();
    let (mut engine, _, mut driver, attackers, blockers) = setup_battlefield(
        MatchId(*b"onehead-block-01"),
        &cards,
        &[BEARS, BEARS],
        &[BEARS],
    );
    driver.enter_attack_declaration(&mut engine);
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: attackers.clone(),
            defender: PlayerId(2),
            bands: Vec::new(),
        },
    );
    driver.pass_window(&mut engine);
    driver.rejected(
        &mut engine,
        PlayerId(2),
        MagicCommand::DeclareBlockers {
            blocks: attackers
                .iter()
                .map(|attacker| BlockAssignment {
                    blocker: blockers[0],
                    attacker: *attacker,
                })
                .collect(),
        },
        CommandRejection::IllegalBlocker,
    );
}

#[test]
fn creature_with_defender_cannot_attack() {
    super::goad_requirement::tests::defender_choice_maximizes_simultaneous_goads();
    let cards = combat_keyword_cards();
    let (mut engine, _, mut driver, defender, _) =
        setup_two_creatures(MatchId(*b"defender-test-01"), &cards, DEFENDER, BEARS);
    driver.enter_attack_declaration(&mut engine);
    driver.rejected(
        &mut engine,
        PlayerId(1),
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: vec![defender],
            defender: PlayerId(2),
            bands: Vec::new(),
        },
        CommandRejection::IllegalAttacker,
    );
    declare_attackers_suspends_for_land_payment_and_commits_selected_lands();
    an_attack_cost_counts_only_the_creatures_its_selector_names();
    an_unpayable_attack_cost_rejects_the_declaration();
}

/// The cost applies once per attacking creature the selector names, so an
/// attacker of another color adds nothing and needs no decision of its own.
fn an_attack_cost_counts_only_the_creatures_its_selector_names() {
    let cards = attack_payment_cards();
    let (mut engine, _, mut driver, permanents, _) = setup_battlefield(
        MatchId(*b"attack-payment02"),
        &cards,
        &[
            ATTACK_PAYMENT_SOURCE,
            ATTACK_PAYMENT_CREATURE,
            ATTACK_PAYMENT_BYSTANDER,
            FOREST,
        ],
        &[BEARS],
    );
    let attackers = vec![permanents[1], permanents[2]];
    driver.enter_attack_declaration(&mut engine);
    let outcome = driver.submit(
        &mut engine,
        PlayerId(1),
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: attackers.clone(),
            defender: PlayerId(2),
            bands: Vec::new(),
        },
        "single colored attack payment".to_owned(),
    );
    let MagicOutcome::SuspendedObjectGroup(choice) = outcome else {
        panic!("expected one land payment choice, got {outcome:?}");
    };
    assert_eq!((choice.minimum, choice.maximum), (1, 1));
    let answer = choice
        .choose(choice.candidates[..1].to_vec())
        .expect("land payment answer");
    driver.commit(&mut engine, PlayerId(1), answer);
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(1))))
            .len(),
        1
    );
}

/// Rule 508.1c: each source charges its own land, and a declaration whose
/// cost cannot be paid is illegal while an empty one stays legal. Both
/// sources here name both attackers, so the two of them owe four lands.
fn an_unpayable_attack_cost_rejects_the_declaration() {
    let cards = attack_payment_cards();
    let (mut engine, _, mut driver, permanents, _) = setup_battlefield(
        MatchId(*b"attack-payment03"),
        &cards,
        &[
            ATTACK_PAYMENT_SOURCE,
            ATTACK_PAYMENT_SOURCE,
            ATTACK_PAYMENT_CREATURE,
            ATTACK_PAYMENT_CREATURE,
        ],
        &[BEARS],
    );
    driver.enter_attack_declaration(&mut engine);
    driver.rejected(
        &mut engine,
        PlayerId(1),
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: vec![permanents[2], permanents[3]],
            defender: PlayerId(2),
            bands: Vec::new(),
        },
        CommandRejection::IllegalAttacker,
    );
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: Vec::new(),
            defender: PlayerId(2),
            bands: Vec::new(),
        },
    );
}

fn declare_attackers_suspends_for_land_payment_and_commits_selected_lands() {
    let cards = attack_payment_cards();
    let (mut engine, _, mut driver, permanents, _) = setup_battlefield(
        MatchId(*b"attack-payment01"),
        &cards,
        &[
            ATTACK_PAYMENT_SOURCE,
            ATTACK_PAYMENT_CREATURE,
            ATTACK_PAYMENT_CREATURE,
            FOREST,
        ],
        &[BEARS],
    );
    let attackers = vec![permanents[1], permanents[2]];
    driver.enter_attack_declaration(&mut engine);
    let outcome = driver.submit(
        &mut engine,
        PlayerId(1),
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: attackers.clone(),
            defender: PlayerId(2),
            bands: Vec::new(),
        },
        "attack payment".to_owned(),
    );
    let MagicOutcome::SuspendedObjectGroup(choice) = outcome else {
        panic!("expected land payment choice, got {outcome:?}");
    };
    assert_eq!(choice.minimum, 2);
    assert_eq!(choice.maximum, 2);
    assert_eq!(choice.candidates.len(), 3);
    let selected = choice.candidates[..2].to_vec();
    let selected_lineages = selected
        .iter()
        .map(|object| {
            engine
                .state
                .objects()
                .get(*object)
                .expect("land")
                .provenance
                .lineage
        })
        .collect::<Vec<_>>();
    let answer = choice
        .choose(selected.clone())
        .expect("land payment answer");
    driver.commit(&mut engine, PlayerId(1), answer);

    let graveyard = engine.objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(1))));
    assert!(selected_lineages.iter().all(|lineage| {
        graveyard.iter().any(|object| {
            engine
                .state
                .objects()
                .get(*object)
                .expect("graveyard object")
                .provenance
                .lineage
                == *lineage
        })
    }));
    let declared_attackers = engine
        .active_flow()
        .combat
        .as_ref()
        .expect("combat")
        .attackers
        .iter()
        .map(|assignment| assignment.attacker)
        .collect::<Vec<_>>();
    assert_eq!(declared_attackers, attackers);
}

#[test]
fn forestwalk_prevents_a_player_with_a_forest_from_blocking() {
    super::supertype_landwalk::assert_contract();
    let cards = combat_keyword_cards();
    let (mut engine, _, mut driver, attacker, blocker) =
        setup_two_creatures(MatchId(*b"forestwalk-test1"), &cards, FORESTWALKER, BEARS);
    declare_attack(&mut engine, &mut driver, attacker);
    driver.rejected(
        &mut engine,
        PlayerId(2),
        MagicCommand::DeclareBlockers {
            blocks: vec![BlockAssignment { blocker, attacker }],
        },
        CommandRejection::IllegalBlocker,
    );
}

#[test]
fn vigilance_attacks_without_tapping() {
    let cards = combat_keyword_cards();
    let (mut engine, _, mut driver, attacker, _) =
        setup_two_creatures(MatchId(*b"vigilance-test01"), &cards, VIGILANT, BEARS);
    declare_attack(&mut engine, &mut driver, attacker);
    let permanent = engine
        .state
        .objects()
        .get(attacker)
        .and_then(|object| match &object.role {
            ObjectRole::Permanent(permanent) => Some(permanent),
            _ => None,
        })
        .expect("vigilant attacker");
    assert!(!permanent.tapped);
}

#[test]
fn double_strike_deals_damage_in_both_combat_damage_steps() {
    let cards = combat_keyword_cards();
    let (mut engine, initial, mut driver, attacker, _) =
        setup_two_creatures(MatchId(*b"double-strike-01"), &cards, DOUBLE_STRIKER, BEARS);
    declare_attack(&mut engine, &mut driver, attacker);
    driver.commit(
        &mut engine,
        PlayerId(2),
        MagicCommand::DeclareBlockers { blocks: Vec::new() },
    );

    driver.pass_window(&mut engine);
    assert_eq!(
        engine.active_flow().turn.step,
        Some(StepKind::FirstStrikeCombatDamage)
    );
    assert_eq!(engine.player(PlayerId(2)).expect("player").life.get(), 18);
    driver.pass_window(&mut engine);
    assert_eq!(engine.active_flow().turn.step, Some(StepKind::CombatDamage));
    assert_eq!(engine.player(PlayerId(2)).expect("player").life.get(), 16);
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
        engine.state
    );
}

#[test]
fn combat_block_trigger_destroys_non_wall_at_end_of_combat_after_source_dies() {
    let cards = basilisk_trigger_cards();
    let (mut engine, initial, mut driver, attacker, blocker) = setup_two_creatures(
        MatchId(*b"basilisk-delay01"),
        &cards,
        BASILISK_TRIGGER,
        TOUGH_BLOCKER,
    );
    declare_attack(&mut engine, &mut driver, attacker);
    driver.commit(
        &mut engine,
        PlayerId(2),
        MagicCommand::DeclareBlockers {
            blocks: vec![BlockAssignment { blocker, attacker }],
        },
    );

    driver.pass_window(&mut engine);
    assert_eq!(engine.state.effects().len(), 1, "delayed trigger is armed");
    driver.pass_window(&mut engine);
    let dead_source = object_in(
        &engine,
        Some(PlayerId(1)),
        ZoneKind::Graveyard,
        BASILISK_TRIGGER,
    );
    assert_ne!(dead_source, attacker);
    driver.pass_window(&mut engine);
    assert_eq!(
        engine.stack_objects().len(),
        1,
        "delayed trigger is on stack"
    );
    driver.pass_window(&mut engine);
    let destroyed = object_in(
        &engine,
        Some(PlayerId(2)),
        ZoneKind::Graveyard,
        TOUGH_BLOCKER,
    );
    assert_ne!(destroyed, blocker);
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
        engine.state
    );
}

/// `setup_battlefield` can only start objects on the battlefield, so the
/// instant is moved back to its owner's hand before the test casts it.
fn return_to_hand(engine: &mut MagicEngine, driver: &mut Driver, object: ObjectId) -> ObjectId {
    let hand = engine.location(ZoneKind::Hand, Some(PlayerId(1)));
    let batch = engine
        .zone_batch(&[ZoneChangeRequest::move_to(
            object,
            engine.state.active_game_id(),
            hand,
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )])
        .expect("return the spell to hand");
    let returned = batch.transitions[0].successors[0].object.id;
    let outcome = engine.commit(
        driver.meta(engine, PlayerId(1)),
        RulesSource::Rule(RuleTag(998)),
        vec![MagicEventKind::ZoneChanged(batch)],
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    driver.next_command += 1;
    returned
}

fn venomous_breath_destroys_only_creatures_related_to_its_target_at_next_end_of_combat() {
    let cards = venomous_breath_cards();
    let (mut engine, initial, mut driver, first, second) = setup_battlefield(
        MatchId(*b"venomous-breath1"),
        &cards,
        &[VENOMOUS_ATTACKER, VENOMOUS_BREATH],
        &[VENOMOUS_BLOCKER],
    );
    let attacker = first[0];
    let spell = return_to_hand(&mut engine, &mut driver, first[1]);
    let blocker = second[0];

    declare_attack(&mut engine, &mut driver, attacker);
    driver.commit(
        &mut engine,
        PlayerId(2),
        MagicCommand::DeclareBlockers {
            blocks: vec![BlockAssignment { blocker, attacker }],
        },
    );
    driver.cast_target(&mut engine, PlayerId(1), spell, Target::Object(attacker));
    driver.pass_window(&mut engine);
    driver.pass_window(&mut engine);
    driver.pass_window(&mut engine);
    assert_eq!(
        engine.stack_objects().len(),
        1,
        "delayed Venomous Breath effect"
    );
    driver.pass_window(&mut engine);

    assert!(engine.state.objects().get(attacker).is_some());
    assert!(engine.state.objects().get(blocker).is_none());
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(2))))
            .iter()
            .any(|object| engine.card_definition(*object)
                == Some(
                    engine
                        .pack
                        .id_for_oracle(VENOMOUS_BLOCKER)
                        .expect("blocker")
                ))
    );
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
        engine.state
    );
}

/// "At this turn's next end of combat" is a promise about this turn only. Cast
/// after the turn's combat phase, the schedule must lapse at cleanup instead of
/// waiting for the next player's combat and destroying that combat's blockers.
fn venomous_breath_schedule_lapses_when_its_turn_ends_without_another_combat() {
    let cards = venomous_breath_cards();
    let (mut engine, initial, mut driver, first, second) = setup_battlefield(
        MatchId(*b"venomous-breath2"),
        &cards,
        &[VENOMOUS_ATTACKER, VENOMOUS_BREATH],
        &[VENOMOUS_BLOCKER],
    );
    let blocked = first[0];
    let spell = return_to_hand(&mut engine, &mut driver, first[1]);
    let opposing = second[0];

    driver.enter_main(&mut engine);
    while engine.active_flow().turn.phase != PhaseKind::PostcombatMain {
        match engine.active_flow().priority {
            PriorityState::Window { .. } => driver.pass_window(&mut engine),
            PriorityState::Unavailable => match engine.active_flow().turn.step {
                Some(StepKind::DeclareAttackers) => driver.commit(
                    &mut engine,
                    PlayerId(1),
                    MagicCommand::DeclareAttackers {
                        attacker_defenders: Vec::new(),
                        attackers: Vec::new(),
                        defender: PlayerId(2),
                        bands: Vec::new(),
                    },
                ),
                Some(StepKind::DeclareBlockers) => driver.commit(
                    &mut engine,
                    PlayerId(2),
                    MagicCommand::DeclareBlockers { blocks: Vec::new() },
                ),
                step => panic!("unexpected unavailable priority at {step:?}"),
            },
            PriorityState::TriggerPlacement { .. } => panic!("unexpected trigger placement"),
        }
    }
    driver.cast_target(&mut engine, PlayerId(1), spell, Target::Object(blocked));
    driver.pass_window(&mut engine);
    assert!(
        engine.stack_objects().is_empty(),
        "Venomous Breath resolved"
    );
    driver.finish_turn(&mut engine);
    assert_eq!(engine.active_player(), Some(PlayerId(2)));

    driver.enter_main(&mut engine);
    declare_attack(&mut engine, &mut driver, opposing);
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::DeclareBlockers {
            blocks: vec![BlockAssignment {
                blocker: blocked,
                attacker: opposing,
            }],
        },
    );
    driver.finish_turn(&mut engine);

    assert!(
        engine.state.objects().get(opposing).is_some(),
        "a lapsed schedule must not destroy the next turn's blocked attacker"
    );
    assert!(engine.state.objects().get(blocked).is_some());
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
        engine.state
    );
}

/// A creature-type relation destroys the creature it blocks and a color
/// relation destroys the matching creature that blocks it. Both keep their
/// own trigger source on the battlefield.
#[test]
fn combat_relation_triggers_destroy_matching_creatures_at_end_of_combat() {
    for (match_id, attacker_card, blocker_card, destroyed_owner) in [
        (
            *b"relation-type-01",
            GREEN_COMBAT_TARGET,
            BLOCK_RELATION_TRIGGER,
            PlayerId(1),
        ),
        (
            *b"relation-color01",
            COLOR_RELATION_TRIGGER,
            GREEN_COMBAT_TARGET,
            PlayerId(2),
        ),
    ] {
        let cards = combat_relation_cards();
        let (mut engine, initial, mut driver, attacker, blocker) =
            setup_two_creatures(MatchId(match_id), &cards, attacker_card, blocker_card);
        declare_attack(&mut engine, &mut driver, attacker);
        driver.commit(
            &mut engine,
            PlayerId(2),
            MagicCommand::DeclareBlockers {
                blocks: vec![BlockAssignment { blocker, attacker }],
            },
        );

        driver.pass_window(&mut engine);
        driver.pass_window(&mut engine);
        driver.pass_window(&mut engine);
        assert_eq!(
            engine.stack_objects().len(),
            1,
            "delayed trigger is on stack"
        );
        driver.pass_window(&mut engine);

        let (destroyed_object, source_object) = if destroyed_owner == PlayerId(1) {
            (attacker, blocker)
        } else {
            (blocker, attacker)
        };
        let destroyed = object_in(
            &engine,
            Some(destroyed_owner),
            ZoneKind::Graveyard,
            GREEN_COMBAT_TARGET,
        );
        assert_ne!(destroyed, destroyed_object);
        assert!(
            engine
                .objects_in(engine.location(ZoneKind::Battlefield, None))
                .contains(&source_object),
            "the trigger source survives combat"
        );
        assert_eq!(
            MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
            engine.state
        );
    }
    venomous_breath_destroys_only_creatures_related_to_its_target_at_next_end_of_combat();
    venomous_breath_schedule_lapses_when_its_turn_ends_without_another_combat();
}

#[test]
fn combat_block_trigger_excludes_wall_subtype() {
    let cards = basilisk_trigger_cards();
    let (mut engine, _, mut driver, attacker, wall) = setup_two_creatures(
        MatchId(*b"basilisk-wall-01"),
        &cards,
        BASILISK_TRIGGER,
        WALL_BLOCKER,
    );
    declare_attack(&mut engine, &mut driver, attacker);
    driver.commit(
        &mut engine,
        PlayerId(2),
        MagicCommand::DeclareBlockers {
            blocks: vec![BlockAssignment {
                blocker: wall,
                attacker,
            }],
        },
    );
    assert!(engine.stack_objects().is_empty());
    assert!(engine.state.effects().is_empty());
}
