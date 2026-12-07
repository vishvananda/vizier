use super::*;
use crate::state::{Color, DecisionValue};

const SPELL_COLOR_CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000091","name":"Waiting Spell","layout":"normal","mana_cost":"{0}","type_line":"Creature — Illusion","oracle_text":"","power":"1","toughness":"1"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000092","name":"Blue Setter","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Target spell or permanent becomes blue."}"#,
);
const ZERO_LIFE_GAIN: &str = "00000000-0000-4000-8000-000000000093";
const ZERO_LIFE_GAIN_CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000093","name":"Zero Life Gain","layout":"normal","mana_cost":"{X}{G}","type_line":"Sorcery","oracle_text":"Target player gains X life."}"#,
    "\n",
    r#"{"oracle_id":"b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6","name":"Forest","layout":"normal","mana_cost":"","type_line":"Basic Land — Forest","oracle_text":"({T}: Add {G}.)","keywords":[],"produced_mana":["G"]}"#,
);
const COMPOUND_EXILE: &str = "00000000-0000-4000-8000-000000000094";
const COMPOUND_EXILE_BEAR: &str = "00000000-0000-4000-8000-000000000095";
const COMPOUND_EXILE_CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000094","name":"Typed Plowshares","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Exile target creature. Its controller gains life equal to its power."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000095","name":"Typed Bear","layout":"normal","mana_cost":"{0}","type_line":"Creature — Bear","power":"2","toughness":"2"}"#,
);
const SACRIFICE_MANA_SOURCE: &str = "00000000-0000-4000-8000-000000000096";
const SACRIFICE_MANA_FODDER: &str = "00000000-0000-4000-8000-000000000097";
const SACRIFICE_MANA_CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000096","name":"Typed Sacrifice Mana Source","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"Sacrifice an artifact: Add an amount of {B} equal to the sacrificed artifact's mana value.","keywords":[],"produced_mana":["B"]}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000097","name":"Typed Sacrifice Fodder","layout":"normal","mana_cost":"{3}","type_line":"Artifact Creature — Construct","oracle_text":"","power":"1","toughness":"1","keywords":[]}"#,
);
const TOUGHNESS_LIFE_SOURCE: &str = "00000000-0000-4000-8000-000000000098";
const TOUGHNESS_LIFE_FODDER: &str = "00000000-0000-4000-8000-000000000099";
const TOUGHNESS_LIFE_CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000098","name":"Generic Sacrifice Sanctuary","layout":"normal","mana_cost":"","type_line":"Land","oracle_text":"{T}, Sacrifice a creature: You gain life equal to the sacrificed creature's toughness."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000099","name":"Generic Four-Toughness Creature","layout":"normal","mana_cost":"{0}","type_line":"Creature — Beast","oracle_text":"","power":"2","toughness":"4"}"#,
);
const LIFE_COST_RETURN_SOURCE: &str = "00000000-0000-0000-0000-0000000000a0";
const LIFE_COST_RETURN_CARDS: &str = r#"{"oracle_id":"00000000-0000-0000-0000-0000000000a0","name":"Any Life Familiar","layout":"normal","mana_cost":"{2}{B}","type_line":"Creature — Spirit","oracle_text":"This creature can't block.\n{B}, Pay 1 life: Return this creature to its owner's hand.","power":"3","toughness":"1"}"#;
const OPPONENT_TARGET_SOURCE: &str = "00000000-0000-4000-8000-000000000313";
const OPPONENT_TARGET_CARDS: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000000313","name":"Any Choice Rod","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"{T}: This artifact deals 1 damage to any target and 1 damage to any target of an opponent's choice."}"#;
const DRAW_DISCARD_SOURCE: &str = "00000000-0000-4000-8000-000000000314";
const DRAW_DISCARD_FILLER: &str = "00000000-0000-4000-8000-000000000315";
const DRAW_DISCARD_CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000314","name":"Any Bazaar","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"{T}: Draw two cards, then discard three cards."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000315","name":"Any Filler","layout":"normal","mana_cost":"{0}","type_line":"Creature","power":"1","toughness":"1"}"#,
);
const METAMORPHOSIS: &str = "00000000-0000-4000-8000-000000000100";
const METAMORPHOSIS_FODDER: &str = "00000000-0000-4000-8000-000000000101";
const METAMORPHOSIS_CREATURE: &str = "00000000-0000-4000-8000-000000000102";
const METAMORPHOSIS_NONCREATURE: &str = "00000000-0000-4000-8000-000000000103";
const METAMORPHOSIS_CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000100","name":"Generic Metamorphosis","layout":"normal","mana_cost":"{G}","type_line":"Sorcery","oracle_text":"As an additional cost to cast this spell, sacrifice a creature.\nAdd X mana of any one color, where X is 1 plus the sacrificed creature's mana value. Spend this mana only to cast creature spells."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000101","name":"Generic Metamorphosis Fodder","layout":"normal","mana_cost":"{2}","type_line":"Creature — Beast","oracle_text":"","power":"2","toughness":"2"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000102","name":"Generic Metamorphosis Creature","layout":"normal","mana_cost":"{2}","type_line":"Creature — Beast","oracle_text":"","power":"2","toughness":"2"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000103","name":"Generic Metamorphosis Noncreature","layout":"normal","mana_cost":"{1}","type_line":"Artifact","oracle_text":"{T}: Add {C}.","produced_mana":["C"]}"#,
);

#[test]
fn resolving_mana_uses_locked_mana_value_and_carries_cast_restriction() {
    crate::game::spell_prohibition::spell_mastery_tests::mastery_count_uses_the_controller_graveyard_and_counts_each_card_once();
    crate::game::fuse_tests::halves_and_fused_spell_preserve_checkpoint_and_replay();
    crate::game::fuse_tests::fuse_choice_and_selected_continuation_are_hand_only();
    crate::game::converted_cast::tests::converted_cast_permission_and_cost_are_bound_to_front_and_existing_zone_rights();
    crate::game::converted_cast::tests::converted_cast_payment_checkpoint_replays_back_spell_and_resolution();
    crate::game::mayhem::tests::discarded_incarnation_casts_for_alternative_cost_with_recipient_roots_and_replay();
    crate::game::disturb::tests::disturb_permission_and_cost_are_bound_to_the_owner_and_front();
    crate::game::disturb::tests::disturb_payment_checkpoint_replays_the_transformed_spell_and_resolution();
    crate::game::blitz_tests::cost_election_checkpoint_haste_sacrifice_and_death_draw();
    crate::game::dash_tests::cost_election_checkpoint_haste_and_delayed_return();
    crate::game::escape::tests::escape_cost_validation_excludes_self_foreign_duplicates_and_last_known();
    crate::game::escape::tests::escape_suspended_payment_checkpoint_and_replay_keep_cost_provenance(
    );
    crate::game::jump_start::tests::jump_start_cost_accepts_exactly_one_owned_card_in_hand();
    crate::game::jump_start::tests::jump_start_payment_checkpoint_replay_and_both_recipient_roots();
    crate::game::jump_start::tests::jump_start_rejects_departed_land_and_spell_incarnations();
    crate::game::jump_start::tests::jump_start_replaces_every_stack_departure_only_for_its_cast_method();
    crate::game::jump_start::view_tests::jump_start_view_roundtrips_and_issued_discard_payment_completes();
    crate::game::retrace::tests::retrace_cost_only_accepts_one_live_owned_land_in_hand();
    crate::game::retrace::tests::retrace_payment_checkpoint_replay_and_both_recipient_roots();
    crate::game::splice::tests::election_cost_retention_execution_and_checkpoint();
    crate::game::foretell::tests::foretell_permission_starts_on_later_turn_and_uses_printed_cost();
    crate::game::warp_tests::cost_election_checkpoint_delayed_exile_and_later_normal_cast();
    crate::game::warp_tests::exile_permission_is_limited_to_its_first_exile_incarnation();
    crate::game::bestow::tests::variable_bestow_cost_retains_aura_form_through_checkpoint();
    crate::game::aftermath::tests::face_permission_and_resolution_preserve_checkpoint_and_replay();
    crate::game::aftermath::tests::every_stack_destination_is_exile_but_a_copy_is_not_replaced();
    crate::game::flashback::tests::assert_printed_flashback_cost_is_distinct_from_normal_spell_cost(
    );
    crate::game::graveyard_power_cast::tests::exile_replaces_every_stack_departure_but_not_normal_casts_or_copies();
    crate::game::graveyard_power_cast::tests::optional_helper_reduces_only_generic_and_refuses_extra_or_foreign_helpers();
    crate::game::graveyard_power_cast::tests::payment_checkpoint_replay_and_both_recipient_roots();
    crate::game::graveyard_power_cast::view_tests::wire_views_and_issued_tap_payment_complete();
    crate::game::spell_prohibition::tests::assert_opponent_spell_prohibition_follows_source_controller_and_turn();
    crate::game::spell_prohibition::tests::assert_counter_request_leaves_uncounterable_spell_on_stack();
    let pack = CardPack::from_json_lines(METAMORPHOSIS_CARDS).expect("metamorphosis pack");
    let metamorphosis = pack.id_for_oracle(METAMORPHOSIS).expect("metamorphosis");
    let fodder_definition = pack.id_for_oracle(METAMORPHOSIS_FODDER).expect("fodder");
    let creature_definition = pack
        .id_for_oracle(METAMORPHOSIS_CREATURE)
        .expect("creature");
    let noncreature_definition = pack
        .id_for_oracle(METAMORPHOSIS_NONCREATURE)
        .expect("noncreature");
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"metamorphosis-01"),
        [25; 32],
        pack,
        [
            (
                p1,
                vec![
                    fodder_definition,
                    metamorphosis,
                    noncreature_definition,
                    creature_definition,
                ],
            ),
            (p2, vec![fodder_definition; 4]),
        ],
        4,
    )
    .expect("game");
    let game = engine.state.root_game;
    engine
        .state
        .instances
        .get_mut(game)
        .expect("game")
        .players
        .get_mut(&p1)
        .expect("player")
        .unlimited_mana = true;

    let fodder = object_in(&engine, Some(p1), ZoneKind::Hand, METAMORPHOSIS_FODDER);
    committed(&engine.submit(
        meta(&engine, p1, 1),
        MagicCommand::CastSpell { object: fodder },
    ));
    committed(&engine.submit(meta(&engine, p1, 2), MagicCommand::PassPriority));
    committed(&engine.submit(meta(&engine, p2, 3), MagicCommand::PassPriority));
    let fodder = object_in(&engine, None, ZoneKind::Battlefield, METAMORPHOSIS_FODDER);
    let spell = object_in(&engine, Some(p1), ZoneKind::Hand, METAMORPHOSIS);
    let MagicOutcome::SuspendedPayment(payment) = engine.submit(
        meta(&engine, p1, 4),
        MagicCommand::CastSpell { object: spell },
    ) else {
        panic!("additional sacrifice payment")
    };
    committed(&engine.submit(
        meta(&engine, p1, 4),
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::AutoPay {
                sacrifices: vec![fodder],
            },
        },
    ));
    committed(&engine.submit(meta(&engine, p1, 5), MagicCommand::PassPriority));
    let outcome = engine.submit(meta(&engine, p2, 6), MagicCommand::PassPriority);
    let choice = engine
        .pending_value_decision()
        .unwrap_or_else(|| panic!("mana color is chosen during resolution: {outcome:?}"));
    assert_eq!(choice.player, p1);
    assert_eq!(choice.authority, p1);
    assert!(engine.player(p1).expect("player").mana.is_empty());
    assert_eq!(choice.candidates, Color::ALL.map(DecisionValue::Color));
    let mut answer = meta(&engine, p1, 6);
    answer.command_id = engine.pending_command_id().expect("resolution command");
    committed(&engine.submit(
        answer,
        MagicCommand::ChooseValue {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            value: DecisionValue::Color(Color::Red),
        },
    ));

    let player = engine.player(p1).expect("player");
    assert_eq!(player.mana.len(), 1);
    assert_eq!(player.mana[0].kind, crate::state::ManaKind::Red);
    assert_eq!(player.mana[0].amount.get(), 3);
    assert_eq!(player.mana[0].restrictions.len(), 1);
    engine
        .state
        .instances
        .get_mut(game)
        .expect("game")
        .players
        .get_mut(&p1)
        .expect("player")
        .unlimited_mana = false;

    let noncreature = object_in(&engine, Some(p1), ZoneKind::Hand, METAMORPHOSIS_NONCREATURE);
    assert_eq!(
        engine.submit(
            meta(&engine, p1, 7),
            MagicCommand::CastSpell {
                object: noncreature,
            },
        ),
        MagicOutcome::Rejected(CommandRejection::CannotPay)
    );
    let creature = object_in(&engine, Some(p1), ZoneKind::Hand, METAMORPHOSIS_CREATURE);
    let outcome = engine.submit(
        meta(&engine, p1, 8),
        MagicCommand::CastSpell { object: creature },
    );
    match outcome {
        MagicOutcome::SuspendedPayment(payment) => committed(&engine.submit(
            meta(&engine, p1, 8),
            MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: ManaPaymentChoice::auto_pay(),
            },
        )),
        MagicOutcome::Committed(_) => {}
        other => panic!("restricted mana pays for creature spell: {other:?}"),
    }
    assert_eq!(engine.player(p1).expect("player").mana[0].amount.get(), 1);
    committed(&engine.submit(meta(&engine, p1, 9), MagicCommand::PassPriority));
    committed(&engine.submit(meta(&engine, p2, 10), MagicCommand::PassPriority));
    assert_eq!(
        engine.submit(
            meta(&engine, p1, 11),
            MagicCommand::CastSpell {
                object: noncreature,
            },
        ),
        MagicOutcome::Rejected(CommandRejection::CannotPay),
        "partially spent mana keeps its restriction after its linked fodder departed"
    );
}

#[test]
fn draw_then_discard_waits_for_draw_and_discards_the_chosen_batch() {
    crate::game::miracle_tests::first_draw_pauses_before_later_cards_and_casts_only_from_the_trigger();
    let pack = CardPack::from_json_lines(DRAW_DISCARD_CARDS).expect("draw-discard pack");
    let source = pack
        .id_for_oracle(DRAW_DISCARD_SOURCE)
        .expect("draw-discard source");
    let filler = pack.id_for_oracle(DRAW_DISCARD_FILLER).expect("filler");
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"draw-discard-001"),
        [24; 32],
        pack,
        [
            (p1, vec![filler, filler, source, filler, filler, filler]),
            (p2, vec![filler; 6]),
        ],
        4,
    )
    .expect("game");
    let source = object_in(&engine, Some(p1), ZoneKind::Hand, DRAW_DISCARD_SOURCE);
    committed(&engine.submit(
        meta(&engine, p1, 1),
        MagicCommand::CastSpell { object: source },
    ));
    committed(&engine.submit(meta(&engine, p1, 2), MagicCommand::PassPriority));
    committed(&engine.submit(meta(&engine, p2, 3), MagicCommand::PassPriority));
    let source = object_in(&engine, None, ZoneKind::Battlefield, DRAW_DISCARD_SOURCE);
    committed(&engine.submit(
        meta(&engine, p1, 4),
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
    ));
    committed(&engine.submit(meta(&engine, p1, 5), MagicCommand::PassPriority));
    committed(&engine.submit(meta(&engine, p2, 6), MagicCommand::PassPriority));
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Hand, Some(p1)))
            .len(),
        5
    );

    for field in 0..4 {
        let mut record = engine.serialization_record();
        let cursor = record.in_flight.as_mut().unwrap();
        let evaluation = cursor.evaluation.as_mut().unwrap();
        match field {
            0 => evaluation.requests.clear(),
            1 => {
                let Some(crate::state::EvaluationRequest::Discard(request)) =
                    evaluation.requests.front_mut()
                else {
                    panic!("evaluated discard request")
                };
                request.count = 0;
            }
            2 => {
                let Some(crate::state::EvaluationRequest::Discard(request)) =
                    evaluation.requests.front_mut()
                else {
                    panic!("evaluated discard request")
                };
                request.player = PlayerId(u32::MAX);
            }
            3 => cursor.evaluation = None,
            _ => unreachable!(),
        }
        cursor.refresh_hash();
        assert!(
            MagicEngine::from_serialization_record(engine.card_pack().clone(), record).is_err(),
            "corrupt discard request {field}"
        );
    }
    for selection in 0..3 {
        let in_flight = engine.in_flight.as_ref().expect("discard choice");
        let super::super::in_flight::InFlightStage::ObjectChoice { candidates, .. } =
            &in_flight.stage
        else {
            panic!("object choice stage");
        };
        let command = MagicCommand::ChooseObject {
            decision_id: in_flight.decision,
            decision_revision: in_flight.decision_revision,
            object: candidates[0],
        };
        let outcome = engine.submit(meta(&engine, p1, 6), command);
        if selection < 2 {
            assert!(matches!(outcome, MagicOutcome::SuspendedObjectChoice(_)));
        } else {
            committed(&outcome);
        }
    }

    assert!(
        engine.in_flight.is_none(),
        "completed discards retire their evaluator cursor"
    );
    MagicEngine::from_serialization_record(
        engine.card_pack().clone(),
        engine.serialization_record(),
    )
    .expect("completed discard record replays without an orphaned cursor");

    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Hand, Some(p1)))
            .len(),
        2
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(p1)))
            .len(),
        3
    );
    super::super::draw_then_put_on_library_tests::
        brainstorm_draws_before_the_ordered_hand_choice_and_puts_the_first_card_on_top();
    super::super::combat_partition::attacked_controller::tests::attacks_capture_each_creature_only_for_the_defending_controller();
    super::super::combat_partition::battalion_tests::assert_battalion_contract();
    super::super::combat_partition::battle_cry_tests::assert_battle_cry_contract();
    super::super::combat_melee_tests::melee_uses_declared_player_history_after_an_attacker_leaves();
    super::super::combat_melee_tests::melee_grants_preserve_instances_and_exclude_the_source_and_opponents();
    super::super::combat_partition::dethrone::tests::assert_contract();
    super::super::combat_partition::exalted_tests::exalted_captures_only_the_controlled_lone_declared_attacker();
    super::super::combat_partition::exalted_tests::exalted_instances_produce_independent_observations();
    super::super::combat_partition::exalted_tests::exalted_trigger_resolves_after_its_source_leaves(
    );
    super::super::combat_partition::exalted_tests::exalted_does_not_follow_an_attacker_into_a_new_incarnation();
    super::super::combat_partition::tests::
        attack_trigger_captures_the_declared_defender_in_multiplayer();
}

#[test]
fn opponent_chosen_target_group_uses_the_opponents_authority() {
    let pack = CardPack::from_json_lines(OPPONENT_TARGET_CARDS).expect("target authority pack");
    let source = pack
        .id_for_oracle(OPPONENT_TARGET_SOURCE)
        .expect("choice source");
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"target-authority"),
        [22; 32],
        pack,
        [(p1, vec![source]), (p2, vec![source])],
        1,
    )
    .expect("game");

    let source = object_in(&engine, Some(p1), ZoneKind::Hand, OPPONENT_TARGET_SOURCE);
    committed(&engine.submit(
        meta(&engine, p1, 1),
        MagicCommand::CastSpell { object: source },
    ));
    committed(&engine.submit(meta(&engine, p1, 2), MagicCommand::PassPriority));
    committed(&engine.submit(meta(&engine, p2, 3), MagicCommand::PassPriority));

    let source = object_in(&engine, None, ZoneKind::Battlefield, OPPONENT_TARGET_SOURCE);
    let MagicOutcome::Suspended(controller_targets) = engine.submit(
        meta(&engine, p1, 4),
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
    ) else {
        panic!("controller target choice");
    };
    assert_eq!(controller_targets.player, p1);
    assert_eq!(controller_targets.groups[0].id, 1);
    let MagicOutcome::Suspended(opponent_targets) = engine.submit(
        meta(&engine, p1, 4),
        controller_targets
            .choose_single(Target::Player(p2))
            .expect("first target"),
    ) else {
        panic!("opponent target choice");
    };
    assert_eq!(opponent_targets.player, p2);
    assert_eq!(opponent_targets.groups[0].id, 2);
    assert!(matches!(
        engine.submit(meta(&engine, p2, 4), opponent_targets.cancel()),
        MagicOutcome::Rejected(CommandRejection::IllegalTargetDecision)
    ));
    committed(
        &engine.submit(
            meta(&engine, p2, 4),
            opponent_targets
                .choose_single(Target::Player(p1))
                .expect("second target"),
        ),
    );
    committed(&engine.submit(meta(&engine, p1, 5), MagicCommand::PassPriority));
    committed(&engine.submit(meta(&engine, p2, 6), MagicCommand::PassPriority));

    assert_eq!(engine.player(p1).expect("player one").life.get(), 19);
    assert_eq!(engine.player(p2).expect("player two").life.get(), 19);
}

#[test]
fn ability_controller_selects_the_opponent_in_multiplayer() {
    let pack = CardPack::from_json_lines(OPPONENT_TARGET_CARDS).expect("target authority pack");
    let source = pack
        .id_for_oracle(OPPONENT_TARGET_SOURCE)
        .expect("choice source");
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let p3 = PlayerId(3);
    let topology = TopologyDescriptor {
        players: [p1, p2, p3]
            .into_iter()
            .enumerate()
            .map(|(seat, player)| PlayerTopology {
                seat: SeatId(u32::try_from(seat).expect("seat")),
                player,
                starting_life: 20.into(),
            })
            .collect(),
        teams: Vec::new(),
        active_player: p1,
        enabled_shared_zones: std::collections::BTreeSet::from([
            ZoneKind::Battlefield,
            ZoneKind::Exile,
            ZoneKind::Command,
        ]),
    };
    let mut engine = MagicEngine::new_with_topology(
        MatchId(*b"target-choiceffa"),
        [23; 32],
        pack,
        &topology,
        vec![(p1, vec![source]), (p2, vec![source]), (p3, vec![source])],
        1,
    )
    .expect("game");

    let source = object_in(&engine, Some(p1), ZoneKind::Hand, OPPONENT_TARGET_SOURCE);
    committed(&engine.submit(
        meta(&engine, p1, 1),
        MagicCommand::CastSpell { object: source },
    ));
    committed(&engine.submit(meta(&engine, p1, 2), MagicCommand::PassPriority));
    committed(&engine.submit(meta(&engine, p2, 3), MagicCommand::PassPriority));
    committed(&engine.submit(meta(&engine, p3, 4), MagicCommand::PassPriority));

    let source = object_in(&engine, None, ZoneKind::Battlefield, OPPONENT_TARGET_SOURCE);
    let MagicOutcome::Suspended(first) = engine.submit(
        meta(&engine, p1, 5),
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
    ) else {
        panic!("first target");
    };
    let MagicOutcome::Suspended(opponent) = engine.submit(
        meta(&engine, p1, 5),
        first
            .choose_single(Target::Player(p2))
            .expect("controller target"),
    ) else {
        panic!("opponent selector");
    };
    assert_eq!(opponent.player, p1);
    assert_eq!(opponent.groups[0].id, 0);
    assert_eq!(
        opponent.groups[0].legal_targets,
        vec![Target::Player(p2), Target::Player(p3)]
    );
    let MagicOutcome::Suspended(second) = engine.submit(
        meta(&engine, p1, 5),
        opponent
            .choose_single(Target::Player(p3))
            .expect("selected opponent"),
    ) else {
        panic!("selected opponent target");
    };
    assert_eq!(second.player, p3);
    committed(
        &engine.submit(
            meta(&engine, p3, 5),
            second
                .choose_single(Target::Player(p1))
                .expect("opponent target"),
        ),
    );
    committed(&engine.submit(meta(&engine, p1, 6), MagicCommand::PassPriority));
    committed(&engine.submit(meta(&engine, p2, 7), MagicCommand::PassPriority));
    committed(&engine.submit(meta(&engine, p3, 8), MagicCommand::PassPriority));

    assert_eq!(engine.player(p1).expect("player one").life.get(), 19);
    assert_eq!(engine.player(p2).expect("player two").life.get(), 19);
    assert_eq!(engine.player(p3).expect("player three").life.get(), 20);
}

#[test]
fn activated_additional_sacrifice_uses_last_known_toughness() {
    let pack = CardPack::from_json_lines(TOUGHNESS_LIFE_CARDS).expect("toughness life pack");
    let source = pack
        .id_for_oracle(TOUGHNESS_LIFE_SOURCE)
        .expect("life source");
    let fodder = pack.id_for_oracle(TOUGHNESS_LIFE_FODDER).expect("fodder");
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"toughness-life!!"),
        [21; 32],
        pack,
        [(p1, vec![source, fodder]), (p2, vec![fodder; 2])],
        2,
    )
    .expect("game");

    let source = object_in(&engine, Some(p1), ZoneKind::Hand, TOUGHNESS_LIFE_SOURCE);
    committed(&engine.submit(
        meta(&engine, p1, 1),
        MagicCommand::PlayLand { object: source },
    ));
    let fodder = object_in(&engine, Some(p1), ZoneKind::Hand, TOUGHNESS_LIFE_FODDER);
    committed(&engine.submit(
        meta(&engine, p1, 2),
        MagicCommand::CastSpell { object: fodder },
    ));
    committed(&engine.submit(meta(&engine, p1, 3), MagicCommand::PassPriority));
    committed(&engine.submit(meta(&engine, p2, 4), MagicCommand::PassPriority));

    let source = object_in(&engine, None, ZoneKind::Battlefield, TOUGHNESS_LIFE_SOURCE);
    let fodder = object_in(&engine, None, ZoneKind::Battlefield, TOUGHNESS_LIFE_FODDER);
    let MagicOutcome::SuspendedPayment(payment) = engine.submit(
        meta(&engine, p1, 5),
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
    ) else {
        panic!("additional sacrifice should request payment");
    };
    committed(&engine.submit(
        meta(&engine, p1, 5),
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::AutoPay {
                sacrifices: vec![fodder],
            },
        },
    ));
    committed(&engine.submit(meta(&engine, p1, 6), MagicCommand::PassPriority));
    committed(&engine.submit(meta(&engine, p2, 7), MagicCommand::PassPriority));

    assert_eq!(engine.player(p1).expect("player").life.get(), 24);
    assert!(matches!(
        &engine.state.objects().get(source).expect("source").role,
        ObjectRole::Permanent(permanent) if permanent.tapped
    ));
    let _fodder_in_graveyard = object_in(
        &engine,
        Some(p1),
        ZoneKind::Graveyard,
        TOUGHNESS_LIFE_FODDER,
    );

    activated_life_cost_is_paid_before_source_return_resolves();
}

fn activated_life_cost_is_paid_before_source_return_resolves() {
    let pack = CardPack::from_json_lines(LIFE_COST_RETURN_CARDS).expect("life cost pack");
    let source = pack
        .id_for_oracle(LIFE_COST_RETURN_SOURCE)
        .expect("life familiar");
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"life-cost-return"),
        [23; 32],
        pack,
        [(p1, vec![source]), (p2, vec![source])],
        1,
    )
    .expect("game");
    let game = engine.state.root_game;
    engine
        .state
        .instances
        .get_mut(game)
        .expect("game")
        .players
        .get_mut(&p1)
        .expect("player")
        .unlimited_mana = true;

    let source_object = object_in(&engine, Some(p1), ZoneKind::Hand, LIFE_COST_RETURN_SOURCE);
    committed(&engine.submit(
        meta(&engine, p1, 1),
        MagicCommand::CastSpell {
            object: source_object,
        },
    ));
    committed(&engine.submit(meta(&engine, p1, 2), MagicCommand::PassPriority));
    committed(&engine.submit(meta(&engine, p2, 3), MagicCommand::PassPriority));
    let source_object = object_in(
        &engine,
        None,
        ZoneKind::Battlefield,
        LIFE_COST_RETURN_SOURCE,
    );

    committed(&engine.submit(
        meta(&engine, p1, 4),
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source: source_object,
                ability_ordinal: 1,
            },
        },
    ));
    assert_eq!(engine.player(p1).expect("player").life.get(), 19);

    committed(&engine.submit(meta(&engine, p1, 5), MagicCommand::PassPriority));
    committed(&engine.submit(meta(&engine, p2, 6), MagicCommand::PassPriority));
    let returned = object_in(&engine, Some(p1), ZoneKind::Hand, LIFE_COST_RETURN_SOURCE);
    assert_ne!(returned, source_object);
}

#[test]
fn additional_cost_object_value_mana_ability_resolves_without_the_stack() {
    let pack = CardPack::from_json_lines(SACRIFICE_MANA_CARDS).expect("sacrifice mana pack");
    let source = pack
        .id_for_oracle(SACRIFICE_MANA_SOURCE)
        .expect("mana source");
    let fodder = pack.id_for_oracle(SACRIFICE_MANA_FODDER).expect("fodder");
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"sacrifice-mana!!"),
        [20; 32],
        pack,
        [(p1, vec![source, fodder]), (p2, vec![fodder; 2])],
        2,
    )
    .expect("game");
    let game = engine.state.root_game;
    engine
        .state
        .instances
        .get_mut(game)
        .expect("game")
        .players
        .get_mut(&p1)
        .expect("player")
        .unlimited_mana = true;

    for command in 1..=2 {
        let oracle = if command == 1 {
            SACRIFICE_MANA_SOURCE
        } else {
            SACRIFICE_MANA_FODDER
        };
        let object = object_in(&engine, Some(p1), ZoneKind::Hand, oracle);
        committed(&engine.submit(
            meta(&engine, p1, command * 3 - 2),
            MagicCommand::CastSpell { object },
        ));
        committed(&engine.submit(
            meta(&engine, p1, command * 3 - 1),
            MagicCommand::PassPriority,
        ));
        committed(&engine.submit(meta(&engine, p2, command * 3), MagicCommand::PassPriority));
    }
    engine
        .state
        .instances
        .get_mut(game)
        .expect("game")
        .players
        .get_mut(&p1)
        .expect("player")
        .unlimited_mana = false;
    let source = object_in(&engine, None, ZoneKind::Battlefield, SACRIFICE_MANA_SOURCE);
    let fodder = object_in(&engine, None, ZoneKind::Battlefield, SACRIFICE_MANA_FODDER);
    assert!(engine.available_mana_abilities(p1).is_empty());

    let MagicOutcome::SuspendedPayment(payment) = engine.submit(
        meta(&engine, p1, 7),
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
    ) else {
        panic!("additional sacrifice should request payment");
    };
    committed(&engine.submit(
        meta(&engine, p1, 7),
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::AutoPay {
                sacrifices: vec![fodder],
            },
        },
    ));

    assert!(engine.stack_objects().is_empty());
    assert_eq!(engine.player(p1).expect("player").mana.len(), 1);
    assert_eq!(engine.player(p1).expect("player").mana[0].amount.get(), 3);
    let _fodder_in_graveyard = object_in(
        &engine,
        Some(p1),
        ZoneKind::Graveyard,
        SACRIFICE_MANA_FODDER,
    );
    super::casting_combination_mana::a_combination_mana_spell_divides_the_sacrificed_mana_value_between_its_colors();
    super::super::payment::delve::tests::assert_delve_generic_payment_and_atomic_exile();
    super::super::payment::delve::tests::assert_delve_cannot_pay_nongeneric_or_abilities();
    super::drought_cost::drought_offers_one_swamp_for_each_black_spell_symbol();
    super::drought_cost::drought_composes_with_a_printed_additional_cost();
    super::drought_cost::drought_leaves_zero_black_symbol_abilities_untaxed();
    super::paid_mana::paid_any_color_mana_ability_pays_life_and_adds_selected_mana();
    super::paid_mana::energy_tap_taps_an_untapped_creature_for_its_mana_value();
    super::super::payment::assist::tests::sacrificed_sources_keep_each_payers_snapshot_provenance();
    super::super::payment::assist::tests::assistant_sources_pay_only_generic_and_commit_before_caster_sources();
    super::super::payment::assist::tests::illegal_contributions_leave_the_handoff_unchanged();
    super::super::payment::assist::tests::assist_is_unavailable_without_the_keyword_or_a_generic_component();
    super::super::payment::improvise::tests::assert_improvise_payment_contract();
    super::super::payment::convoke::tests::assert_convoke_plan_uses_colored_and_generic_creatures_but_ordinary_spell_cannot();
}

#[test]
fn compound_exile_orders_exile_life_gain_and_spell_departure() {
    crate::game::airbend::tests::airbend_permission_is_owner_only_and_does_not_follow_reexile();
    let pack = CardPack::from_json_lines(COMPOUND_EXILE_CARDS).expect("compound exile pack");
    let exile = pack.id_for_oracle(COMPOUND_EXILE).expect("exile spell");
    let bear = pack
        .id_for_oracle(COMPOUND_EXILE_BEAR)
        .expect("target creature");
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"compound-exile!!"),
        [14; 32],
        pack,
        [(p1, vec![bear, exile]), (p2, vec![bear; 2])],
        2,
    )
    .expect("game");

    let bear = object_in(&engine, Some(p1), ZoneKind::Hand, COMPOUND_EXILE_BEAR);
    committed(&engine.submit(
        meta(&engine, p1, 1),
        MagicCommand::CastSpell { object: bear },
    ));
    committed(&engine.submit(meta(&engine, p1, 2), MagicCommand::PassPriority));
    committed(&engine.submit(meta(&engine, p2, 3), MagicCommand::PassPriority));
    let bear = object_in(&engine, None, ZoneKind::Battlefield, COMPOUND_EXILE_BEAR);
    let spell = object_in(&engine, Some(p1), ZoneKind::Hand, COMPOUND_EXILE);
    let MagicOutcome::Suspended(targets) = engine.submit(
        meta(&engine, p1, 4),
        MagicCommand::CastSpell { object: spell },
    ) else {
        panic!("compound exile should request a target");
    };
    committed(
        &engine.submit(
            meta(&engine, p1, 4),
            targets
                .choose_single(Target::Object(bear))
                .expect("creature target"),
        ),
    );
    let spell = *engine.stack_objects().last().expect("exile spell on stack");
    committed(&engine.submit(meta(&engine, p1, 5), MagicCommand::PassPriority));
    let MagicOutcome::Committed(batch) =
        engine.submit(meta(&engine, p2, 6), MagicCommand::PassPriority)
    else {
        panic!("compound exile should resolve");
    };

    let target_exile = event_position(&batch, |kind| zone_event_moves(kind, bear));
    let life_gain = event_position(
        &batch,
        |kind| matches!(kind, MagicEventKind::LifeChanged { player, after, .. } if *player == p1 && after.get() == 22),
    );
    let spell_departure = event_position(&batch, |kind| zone_event_moves(kind, spell));
    assert!(target_exile < life_gain && life_gain < spell_departure);
}

fn event_position(
    batch: &crate::state::CommittedBatch,
    predicate: impl Fn(&MagicEventKind) -> bool,
) -> usize {
    batch
        .events
        .iter()
        .position(|event| predicate(&event.kind))
        .expect("expected resolution event")
}

fn zone_event_moves(kind: &MagicEventKind, object: ObjectId) -> bool {
    matches!(kind, MagicEventKind::ZoneChanged(batch) if batch.transitions.iter().any(|transition| transition.old_object == object))
}

#[test]
fn zero_life_gain_does_not_emit_a_life_change_event() {
    crate::game::paid_flash::tests::flash_election_is_single_atomic_and_retained_through_payment_and_roots();
    crate::game::paid_flash::tests::optional_flash_mana_is_added_to_announced_x_without_replacing_the_spell_cost();
    let pack = CardPack::from_json_lines(ZERO_LIFE_GAIN_CARDS).expect("life gain card pack");
    let forest = pack.id_for_oracle(FOREST).expect("Forest");
    let life_gain = pack.id_for_oracle(ZERO_LIFE_GAIN).expect("life gain spell");
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"zero-life-gain!!"),
        [13; 32],
        pack,
        [(p1, vec![forest, life_gain]), (p2, vec![forest; 2])],
        2,
    )
    .expect("game");

    let forest = object_in(&engine, Some(p1), ZoneKind::Hand, FOREST);
    committed(&engine.submit(
        meta(&engine, p1, 1),
        MagicCommand::PlayLand { object: forest },
    ));
    let spell = object_in(&engine, Some(p1), ZoneKind::Hand, ZERO_LIFE_GAIN);
    let MagicOutcome::SuspendedVariables(variables) = engine.submit(
        meta(&engine, p1, 2),
        MagicCommand::CastSpell { object: spell },
    ) else {
        panic!("cast should request X");
    };
    let MagicOutcome::Suspended(targets) = engine.submit(
        meta(&engine, p1, 2),
        variables
            .choose_x(vizier_core::CheckedI64::ZERO)
            .expect("zero should be a legal X"),
    ) else {
        panic!("X choice should request a target");
    };
    let MagicOutcome::SuspendedPayment(payment) = engine.submit(
        meta(&engine, p1, 2),
        targets
            .choose_single(Target::Player(p1))
            .expect("controller should be a legal target"),
    ) else {
        panic!("target choice should request payment");
    };
    committed(&engine.submit(
        meta(&engine, p1, 2),
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::auto_pay(),
        },
    ));
    committed(&engine.submit(meta(&engine, p1, 3), MagicCommand::PassPriority));
    let MagicOutcome::Committed(batch) =
        engine.submit(meta(&engine, p2, 4), MagicCommand::PassPriority)
    else {
        panic!("spell should resolve");
    };

    assert_eq!(engine.player(p1).expect("player").life.get(), 20);
    assert!(
        batch
            .events
            .iter()
            .all(|event| !matches!(event.kind, MagicEventKind::LifeChanged { .. }))
    );
}

#[test]
fn grouped_targets_survive_payment_and_resolve_in_order() {
    crate::game::actions::assert_division_regressions();
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut engine = twin_spark_engine(20);

    let land = object_in(&engine, Some(p1), ZoneKind::Hand, MOUNTAIN);
    committed(&engine.submit(
        meta(&engine, p1, 1),
        MagicCommand::PlayLand { object: land },
    ));
    let spell = object_in(&engine, Some(p1), ZoneKind::Hand, TWIN_SPARK);
    let MagicOutcome::Suspended(targets) = engine.submit(
        meta(&engine, p1, 2),
        MagicCommand::CastSpell { object: spell },
    ) else {
        panic!("cast should request targets");
    };
    assert_eq!(targets.groups.len(), 1);
    assert_eq!(targets.groups[0].maximum, 2);
    let repeated = vec![TargetSelection {
        group_id: targets.groups[0].id,
        targets: vec![Target::Player(p2), Target::Player(p2)],
        divisions: Vec::new(),
    }];
    assert!(matches!(
        engine.submit(
            meta(&engine, p1, 2),
            MagicCommand::ChooseTargets {
                decision_id: targets.id,
                decision_revision: targets.expected_revision,
                groups: repeated,
            },
        ),
        MagicOutcome::Rejected(CommandRejection::IllegalTargetDecision)
    ));
    let selections = vec![TargetSelection {
        group_id: targets.groups[0].id,
        targets: vec![Target::Player(p1), Target::Player(p2)],
        divisions: Vec::new(),
    }];
    let MagicOutcome::SuspendedPayment(payment) = engine.submit(
        meta(&engine, p1, 2),
        MagicCommand::ChooseTargets {
            decision_id: targets.id,
            decision_revision: targets.expected_revision,
            groups: selections,
        },
    ) else {
        panic!("target selection should request payment");
    };
    committed(&engine.submit(
        meta(&engine, p1, 2),
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::auto_pay(),
        },
    ));
    let stack_object = *engine.stack_objects().last().expect("spell on stack");
    let ObjectRole::Spell(spell) = &engine
        .state
        .objects()
        .get(stack_object)
        .expect("stack spell")
        .role
    else {
        panic!("stack object should be a spell");
    };
    assert_eq!(spell.choices.target_groups.len(), 1);
    assert_eq!(
        spell.choices.target_groups[0].occurrence,
        TargetOccurrenceId(1)
    );
    assert_eq!(
        spell.choices.target_groups[0].targets,
        vec![TargetRef::Player(p1), TargetRef::Player(p2)]
    );
    assert_eq!(
        spell.cost.components[0].id,
        spell.payment.payments[0].requirement
    );
    committed(&engine.submit(meta(&engine, p1, 3), MagicCommand::PassPriority));
    committed(&engine.submit(meta(&engine, p2, 4), MagicCommand::PassPriority));

    assert_eq!(engine.player(p1).expect("player one").life.get(), 19);
    assert_eq!(engine.player(p2).expect("player two").life.get(), 19);
}

#[test]
fn casts_require_a_legal_target_completion_and_targets_can_cancel() {
    crate::game::licid::tests::independent_forms_restore_only_the_paid_source_and_replay();
    crate::game::energy_cast::tests::energy_cast_uses_affordable_spell_face_and_preserves_checkpoints();
    crate::game::bestow::tests::bestow_checkpoint_and_attachment_loss();
    crate::game::bestow::tests::illegal_bestow_target_resolves_as_creature();
    crate::game::bestow::tests::normal_bestow_cast_has_no_target_and_no_aura_effect();
    crate::game::cascade::cascade_choice_roundtrips_and_casts_for_free_with_recorded_random_bottom(
    );
    crate::game::cascade::cascade_limits_the_selected_face_and_preserves_its_choice();
    crate::game::cascade::discover_casts_equal_value_or_puts_the_hit_in_hand_after_checkpoint();
    crate::game::cascade::discover_uncastable_hit_goes_to_hand_and_a_missing_ability_does_nothing();
    let pack = CardPack::from_json_lines(CARDS).expect("card pack");
    let forest_definition = pack.id_for_oracle(FOREST).expect("Forest");
    let growth_definition = pack.id_for_oracle(GROWTH).expect("Giant Growth");
    let mountain_definition = pack.id_for_oracle(MOUNTAIN).expect("Mountain");
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"target-rollback!"),
        [1; 32],
        pack,
        [
            (p1, vec![forest_definition, growth_definition]),
            (p2, vec![mountain_definition; 2]),
        ],
        2,
    )
    .expect("game");

    let forest = object_in(&engine, Some(p1), ZoneKind::Hand, FOREST);
    committed(&engine.submit(
        meta(&engine, p1, 1),
        MagicCommand::PlayLand { object: forest },
    ));
    let growth = object_in(&engine, Some(p1), ZoneKind::Hand, GROWTH);
    assert!(matches!(
        engine.submit(
            meta(&engine, p1, 2),
            MagicCommand::CastSpell { object: growth }
        ),
        MagicOutcome::Rejected(CommandRejection::NoLegalTargets)
    ));
    let view = engine.project(p1);
    let growth_handle = view
        .players
        .iter()
        .find(|player| player.id == p1)
        .and_then(|player| {
            player
                .hand
                .iter()
                .find(|card| card.definition == growth_definition)
        })
        .expect("visible growth")
        .handle;
    assert!(
        view.actions
            .iter()
            .filter(|offer| offer.kind == super::super::VisibleActionKind::CastSpell)
            .all(|offer| offer.source != Some(growth_handle))
    );

    let pack = CardPack::from_json_lines(CARDS).expect("card pack");
    let mountain = pack.id_for_oracle(MOUNTAIN).expect("Mountain");
    let bolt_definition = pack.id_for_oracle(BOLT).expect("Bolt");
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"cancel-target-01"),
        [2; 32],
        pack,
        [
            (p1, vec![mountain, bolt_definition]),
            (p2, vec![mountain; 2]),
        ],
        2,
    )
    .expect("game");
    let mountain = object_in(&engine, Some(p1), ZoneKind::Hand, MOUNTAIN);
    committed(&engine.submit(
        meta(&engine, p1, 1),
        MagicCommand::PlayLand { object: mountain },
    ));
    let bolt = object_in(&engine, Some(p1), ZoneKind::Hand, BOLT);
    let before = engine.state.clone();
    let MagicOutcome::Suspended(decision) = engine.submit(
        meta(&engine, p1, 2),
        MagicCommand::CastSpell { object: bolt },
    ) else {
        panic!("target decision");
    };
    assert!(engine.project(p1).decision.expect("decision").cancelable);
    assert_eq!(
        engine.submit(meta(&engine, p1, 2), decision.cancel()),
        MagicOutcome::DecisionAborted
    );
    assert_eq!(engine.state, before);
    assert!(engine.in_flight.is_none());
}

#[test]
fn color_effect_can_target_a_spell_on_the_stack() {
    let pack = CardPack::from_json_lines(SPELL_COLOR_CARDS).expect("spell color pack");
    let waiting_definition = pack.id_for_name("Waiting Spell").expect("waiting spell");
    let setter_definition = pack.id_for_name("Blue Setter").expect("color setter");
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"spell-color-test"),
        [3; 32],
        pack,
        [
            (p1, vec![waiting_definition; 2]),
            (p2, vec![setter_definition, waiting_definition]),
        ],
        2,
    )
    .expect("game");

    let waiting = object_in(
        &engine,
        Some(p1),
        ZoneKind::Hand,
        "00000000-0000-4000-8000-000000000091",
    );
    committed(&engine.submit(
        meta(&engine, p1, 1),
        MagicCommand::CastSpell { object: waiting },
    ));
    let waiting = *engine
        .stack_objects()
        .last()
        .expect("waiting spell on stack");
    committed(&engine.submit(meta(&engine, p1, 2), MagicCommand::PassPriority));
    let setter = object_in(
        &engine,
        Some(p2),
        ZoneKind::Hand,
        "00000000-0000-4000-8000-000000000092",
    );
    let MagicOutcome::Suspended(targets) = engine.submit(
        meta(&engine, p2, 3),
        MagicCommand::CastSpell { object: setter },
    ) else {
        panic!("color setter should request a target");
    };
    assert!(
        targets.groups[0]
            .legal_targets
            .contains(&Target::Object(waiting))
    );
    committed(
        &engine.submit(
            meta(&engine, p2, 3),
            targets
                .choose_single(Target::Object(waiting))
                .expect("spell is a legal target"),
        ),
    );
    committed(&engine.submit(meta(&engine, p2, 4), MagicCommand::PassPriority));
    committed(&engine.submit(meta(&engine, p1, 5), MagicCommand::PassPriority));

    let current = engine
        .current_characteristics(waiting)
        .expect("waiting spell characteristics");
    assert!(
        current
            .colors
            .contains(vizier_content_magic::ManaColor::Blue)
    );
    assert_eq!(current.colors.bits(), 1 << 1);
    assert_eq!(
        engine
            .project(p1)
            .stack
            .iter()
            .find(|object| object.definition == engine.card_definition(waiting))
            .expect("visible color-changed spell")
            .colors,
        vec![vizier_content_magic::ManaColor::Blue],
    );

    committed(&engine.submit(meta(&engine, p1, 6), MagicCommand::PassPriority));
    committed(&engine.submit(meta(&engine, p2, 7), MagicCommand::PassPriority));
    assert_eq!(engine.state.effects().len(), 1);
    let permanent = object_in(
        &engine,
        None,
        ZoneKind::Battlefield,
        "00000000-0000-4000-8000-000000000091",
    );
    assert_eq!(
        engine
            .current_characteristics(permanent)
            .expect("permanent characteristics")
            .colors
            .bits(),
        1 << 1
    );
}

#[test]
fn simultaneous_lethal_targets_produce_one_draw_result() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut engine = twin_spark_engine(1);
    let initial = engine.state.clone();

    let land = object_in(&engine, Some(p1), ZoneKind::Hand, MOUNTAIN);
    committed(&engine.submit(
        meta(&engine, p1, 1),
        MagicCommand::PlayLand { object: land },
    ));
    let spell = object_in(&engine, Some(p1), ZoneKind::Hand, TWIN_SPARK);
    let MagicOutcome::Suspended(targets) = engine.submit(
        meta(&engine, p1, 2),
        MagicCommand::CastSpell { object: spell },
    ) else {
        panic!("cast should request targets");
    };
    let selections = vec![TargetSelection {
        group_id: targets.groups[0].id,
        targets: vec![Target::Player(p1), Target::Player(p2)],
        divisions: Vec::new(),
    }];
    let MagicOutcome::SuspendedPayment(payment) = engine.submit(
        meta(&engine, p1, 2),
        MagicCommand::ChooseTargets {
            decision_id: targets.id,
            decision_revision: targets.expected_revision,
            groups: selections,
        },
    ) else {
        panic!("target selection should request payment");
    };
    committed(&engine.submit(
        meta(&engine, p1, 2),
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::auto_pay(),
        },
    ));
    committed(&engine.submit(meta(&engine, p1, 3), MagicCommand::PassPriority));
    let MagicOutcome::Committed(batch) =
        engine.submit(meta(&engine, p2, 4), MagicCommand::PassPriority)
    else {
        panic!("spell should resolve");
    };

    let MatchStatus::Ended {
        outcomes, reason, ..
    } = &engine.state.status
    else {
        panic!("game should end");
    };
    assert_eq!(*reason, EndReason::LifeTotal);
    assert!(
        outcomes
            .iter()
            .all(|outcome| outcome.result == WinLossDraw::Draw)
    );
    assert!(matches!(
        engine.player(p1).map(|player| &player.participation),
        Some(PlayerParticipation::Lost { .. })
    ));
    assert!(matches!(
        engine.player(p2).map(|player| &player.participation),
        Some(PlayerParticipation::Lost { .. })
    ));
    assert_eq!(
        batch
            .events
            .iter()
            .map(|event| &event.kind)
            .filter(|mutation| matches!(mutation, MagicEventKind::MatchStatusChanged { .. }))
            .count(),
        1
    );
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
        engine.state
    );
}

#[test]
fn step_mana_expires_while_never_mana_remains() {
    let pack = CardPack::from_json_lines(CARDS).expect("card pack");
    let mountain = pack.id_for_oracle(MOUNTAIN).expect("Mountain");
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut engine = MagicEngine::new_configured(
        MatchId(*b"mana-step-expire"),
        [1; 32],
        pack,
        [(p1, vec![mountain; 2]), (p2, vec![mountain; 2])],
        2,
        20,
    )
    .expect("game");
    let mut command = 1;
    play_and_tap(&mut engine, p1, &mut command, MOUNTAIN);
    let mut lasting = engine.player(p1).expect("player").mana[0].clone();
    lasting.expires = ManaExpiry::Never;
    let root_game = engine.state.root_game;
    engine
        .state
        .instances
        .get_mut(root_game)
        .expect("root game")
        .players
        .get_mut(&p1)
        .expect("player")
        .mana
        .push(lasting);
    let initial = engine.state.clone();
    engine.batches.clear();

    pass(&mut engine, p1, &mut command);
    assert_eq!(engine.player(p1).expect("player").mana.len(), 2);
    pass(&mut engine, p2, &mut command);

    let mana = &engine.player(p1).expect("player").mana;
    assert_eq!(mana.len(), 1);
    assert_eq!(mana[0].expires, ManaExpiry::Never);
    assert!(engine.batches().last().is_some_and(|batch| {
        batch
            .events
            .iter()
            .map(|event| &event.kind)
            .any(|mutation| matches!(mutation, MagicEventKind::ManaChanged { .. }))
    }));
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
        engine.state
    );
}

#[test]
fn payment_can_cancel_before_a_mana_ability_is_activated() {
    let pack = CardPack::from_json_lines(CARDS).expect("card pack");
    let mountain = pack.id_for_oracle(MOUNTAIN).expect("Mountain");
    let bolt = pack.id_for_oracle(BOLT).expect("Bolt");
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut engine = MagicEngine::new_configured(
        MatchId(*b"cancel-payment-1"),
        [1; 32],
        pack,
        [(p1, vec![bolt, mountain]), (p2, vec![mountain, mountain])],
        2,
        20,
    )
    .expect("game");
    let land = object_in(&engine, Some(p1), ZoneKind::Hand, MOUNTAIN);
    committed(&engine.submit(
        meta(&engine, p1, 1),
        MagicCommand::PlayLand { object: land },
    ));
    let committed_state = engine.state.clone();
    let committed_batches = engine.batches.len();
    let spell = object_in(&engine, Some(p1), ZoneKind::Hand, BOLT);
    let MagicOutcome::Suspended(target) = engine.submit(
        meta(&engine, p1, 2),
        MagicCommand::CastSpell { object: spell },
    ) else {
        panic!("target decision");
    };
    let MagicOutcome::SuspendedPayment(payment) = engine.submit(
        meta(&engine, p1, 2),
        target
            .choose_single(Target::Player(p2))
            .expect("legal target"),
    ) else {
        panic!("payment decision");
    };
    assert_eq!(engine.state, committed_state);
    assert_eq!(engine.batches.len(), committed_batches);

    assert_eq!(
        engine.submit(
            meta(&engine, p1, 2),
            MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: ManaPaymentChoice::Cancel,
            },
        ),
        MagicOutcome::DecisionAborted
    );

    assert_eq!(engine.state, committed_state);
    assert_eq!(engine.batches.len(), committed_batches);
    let MagicOutcome::Suspended(target) = engine.submit(
        meta(&engine, p1, 3),
        MagicCommand::CastSpell { object: spell },
    ) else {
        panic!("second target decision");
    };
    let MagicOutcome::SuspendedPayment(payment) = engine.submit(
        meta(&engine, p1, 3),
        target
            .choose_single(Target::Player(p2))
            .expect("legal target"),
    ) else {
        panic!("second payment decision");
    };
    let source = payment.sources[0];
    let payment =
        crate::game::test_support::stage(&mut engine, &crate::game::PaymentPart::Source(source));
    assert_eq!(engine.state, committed_state);
    assert_eq!(engine.batches.len(), committed_batches);
    assert!(
        engine
            .project(p1)
            .battlefield
            .iter()
            .any(|value| value.tapped)
    );
    assert_eq!(
        engine.submit(
            meta(&engine, p1, 3),
            MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: ManaPaymentChoice::Cancel,
            },
        ),
        MagicOutcome::DecisionAborted
    );
    assert_eq!(engine.state, committed_state);
    assert_eq!(engine.batches.len(), committed_batches);

    assert!(matches!(
        engine.active_game().execution,
        ExecutionState::Ready
    ));
    assert_eq!(
        engine.state.objects().get(spell).expect("spell").location,
        engine.location(ZoneKind::Hand, Some(p1))
    );
    let land = object_in(&engine, None, ZoneKind::Battlefield, MOUNTAIN);
    assert!(matches!(
        &engine.state.objects().get(land).expect("land").role,
        ObjectRole::Permanent(permanent) if !permanent.tapped
    ));
}
