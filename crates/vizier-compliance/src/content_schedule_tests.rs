#[path = "attached_type_packet_tests.rs"]
mod attached_type_packet;

use prost::Message;
use vizier_content_magic::{
    AbilityAst, ActivationTiming, CompiledCard, DamagePreventionAmount, EffectPrimitive,
    EffectSpec, NumberExpr, ScheduleBoundaryKind, ScheduleStep, TriggerStep,
};

use super::{local_card_input, proto};
use crate::parse_input;

fn input(immediate: &str, fields: &str) -> proto::ComplianceInput {
    parse_input(
        &format!(
            r#"
compliance = 3;
id = "test.schedule_fields";
case = "Independent scheduling inputs";
rules = "mcr-2026-08-07";
oracle = "oracle-2026-08-22";
defaults = isolated_action_v3;
definitions {{ card @source {{
  name = "Generic Schedule";
  types = [artifact];
  abilities {{ activated {immediate} {{ mana_cost = [generic 2]; {fields} }} }}
}} }}
state {{}}
actions {{}}
"#
        ),
        "schedule-fields.mtg",
    )
    .unwrap()
}

fn compile(input: &proto::ComplianceInput) -> CompiledCard {
    local_card_input(&input.definitions[0])
        .unwrap()
        .compile(&vizier_content_magic::default_ruleset().unwrap())
        .unwrap()
}

fn assert_programs(left: &CompiledCard, right: &CompiledCard) {
    assert_eq!(left.abilities.len(), right.abilities.len());
    for (left, right) in left.abilities.iter().zip(&right.abilities) {
        assert_eq!(left.spec, right.spec);
        assert_eq!(left.program, right.program);
        assert_eq!(left.link, right.link);
        assert_eq!(left.continuous_programs, right.continuous_programs);
        assert_eq!(left.condition_program, right.condition_program);
    }
}

// The structured front end converts the source to a target before capture.
// A node can capture the object directly. Follow the registers in both cases.
fn immediate_schedule(program: &vizier_rules::Program) -> (bool, i64, ScheduleBoundaryKind) {
    use vizier_rules::{ActionKind, CaptureKind, Operation, ProposalKind, ValueType};
    let [target, source, ability] = program.parameters.as_slice() else {
        panic!("schedule parameters")
    };
    assert_eq!(
        [target.value_type, source.value_type, ability.value_type],
        [ValueType::Target, ValueType::Object, ValueType::Ability]
    );
    let [
        Operation::ValidateTarget {
            target: validated,
            target_spec: 1,
        },
        Operation::ConstInt { out, value },
        immediate,
        rest @ ..,
    ] = program.operations.as_slice()
    else {
        panic!("targeted immediate effect: {program:?}")
    };
    assert_eq!(validated, target);
    let (damage, inputs) = match immediate {
        Operation::ProposeEvent {
            kind: ProposalKind::Damage,
            inputs,
        } => (true, inputs),
        Operation::ApplyAction {
            kind: ActionKind::CreatePreventionShield,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        } => (false, inputs),
        _ => panic!("unexpected immediate effect {immediate:?}"),
    };
    assert_eq!(inputs, &[*target, *out]);
    let (captured, rest) = if let [Operation::AsTarget { out, input }, tail @ ..] = rest {
        assert_eq!(input, source);
        (out, tail)
    } else {
        (source, rest)
    };
    let [capture] = program.captures.as_slice() else {
        panic!("one scheduled source")
    };
    assert_eq!(capture.kind, CaptureKind::SourceAtCreation);
    assert_eq!(capture.value_type, captured.value_type);
    let [
        Operation::Capture {
            capture_tag,
            value: object,
        },
        Operation::ConstScheduleBoundary {
            out: boundary,
            value: when,
        },
        Operation::ApplyAction {
            kind: ActionKind::ScheduleProgram,
            inputs: args,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = rest
    else {
        panic!("source and boundary: {rest:?}")
    };
    assert_eq!((*capture_tag, object), (capture.tag, captured));
    assert_eq!(args, &[*ability, *boundary]);
    (damage, *value, *when)
}

// A delayed return can allocate its controller before or after the
// owner query. Check the actual data flow to the hand and move proposal.
fn owner_hand(program: &vizier_rules::Program) -> bool {
    use vizier_rules::{Operation, ProposalKind, QueryKind, RegionKind, ValueType};
    let [subject, controller] = program.parameters.as_slice() else {
        return false;
    };
    subject.value_type == ValueType::Target
        && controller.value_type == ValueType::Player
        && program.captures.is_empty()
        && matches!(program.operations.as_slice(), [
            Operation::Query {kind: QueryKind::Owner, inputs, out: owner},
            Operation::ResolveRegion {kind: RegionKind::Hand, owner: Some(player), out: region},
            Operation::ProposeEvent {kind: ProposalKind::ZoneMove, inputs: args},
            Operation::Return,
        ] if inputs == &[*subject] && player == owner && args == &[*subject, *region, *controller])
}

fn assert_oracle_programs(local: &CompiledCard, oracle: &CompiledCard) {
    for card in [local, oracle] {
        let [activation, delayed] = card.abilities.as_slice() else {
            panic!("one linked schedule")
        };
        assert_eq!(
            activation.link.as_ref().unwrap().group,
            delayed.link.as_ref().unwrap().group
        );
    }
    for (local, oracle) in local.abilities.iter().zip(&oracle.abilities) {
        // Node lowering emits the effects in the programs rather than retaining
        // the structured input's effect list. Compare the remaining admission
        // facts and all executable programs, including the linked payload.
        let mut local_spec = local.spec.clone();
        let mut oracle_spec = oracle.spec.clone();
        local_spec.effects.clear();
        oracle_spec.effects.clear();
        assert_eq!(local_spec, oracle_spec);
        assert_eq!(local.program.kind, oracle.program.kind);
        assert_eq!(
            local.program.required_capabilities,
            oracle.program.required_capabilities
        );
        if local.spec.activation.is_some() {
            assert_eq!(
                immediate_schedule(&local.program),
                immediate_schedule(&oracle.program)
            );
        } else if owner_hand(&local.program) {
            assert!(owner_hand(&oracle.program));
        } else {
            assert_eq!(local.program, oracle.program);
        }
        assert_eq!(
            local.link.as_ref().unwrap().role,
            oracle.link.as_ref().unwrap().role
        );
        assert_eq!(local.continuous_programs, oracle.continuous_programs);
        assert_eq!(local.condition_program, oracle.condition_program);
        assert_eq!(
            local.payment_preparation_program,
            oracle.payment_preparation_program
        );
        assert_eq!(
            local.payment_alternate_program,
            oracle.payment_alternate_program
        );
    }
}

#[test]
fn schedule_fields_cross_effect_payload_boundary_and_timing_like_oracle() {
    attached_type_packet::assert_type_boundaries();
    attached_type_packet::assert_keyword_cost_boundaries();
    let ruleset = vizier_content_magic::default_ruleset().unwrap();
    for (immediate, clause, is_damage) in [
        (
            "deal_damage target 3",
            "This artifact deals 3 damage to any target.",
            true,
        ),
        (
            "prevent_damage target 2",
            "Prevent the next 2 damage that would be dealt to any target this turn.",
            false,
        ),
    ] {
        for (payload, payload_text, is_destroy) in [
            ("destroy source", "Destroy this artifact", true),
            (
                "move source owner_hand",
                "Return this artifact to its owner's hand",
                false,
            ),
        ] {
            for (boundary, step) in [
                ("next_end_step", ScheduleStep::End),
                ("next_draw_step", ScheduleStep::Draw),
                ("next_end_of_combat_step", ScheduleStep::EndOfCombat),
            ] {
                for (fields, cost, window, timing) in [
                    ("", "{2}", "", ActivationTiming::Any),
                    (
                        "taps_source = true; timing = sorcery;",
                        "{2}, {T}",
                        " Activate only as a sorcery.",
                        ActivationTiming::Sorcery,
                    ),
                    (
                        "timing = continuously_controlled_since_turn_start;",
                        "{2}",
                        " Activate only if you've controlled this artifact continuously since the beginning of your most recent turn.",
                        ActivationTiming::ContinuouslyControlledSinceTurnStart,
                    ),
                ] {
                    let parsed = input(
                        immediate,
                        &format!("{fields} schedule {boundary} {{ {payload}; }}"),
                    );
                    let decoded =
                        proto::ComplianceInput::decode(parsed.encode_to_vec().as_slice()).unwrap();
                    assert_eq!(decoded, parsed);
                    let local = compile(&decoded);
                    let ability = &local.abilities[0].spec;
                    assert_eq!(ability.activation.as_ref().unwrap().timing, timing);
                    let [immediate, delayed] = ability.effects.as_slice() else {
                        panic!("one immediate effect and one delayed effect");
                    };
                    if is_damage {
                        assert!(matches!(
                            immediate,
                            EffectSpec::Primitive(EffectPrimitive::DealDamage {
                                amount: NumberExpr::Constant(3),
                                ..
                            })
                        ));
                    } else {
                        assert!(matches!(
                            immediate,
                            EffectSpec::Primitive(EffectPrimitive::PreventDamage {
                                amount: DamagePreventionAmount::Next(NumberExpr::Constant(2)),
                                ..
                            })
                        ));
                    }
                    let boundary = ScheduleBoundaryKind::any(step);
                    let expected = if is_destroy {
                        EffectSpec::ScheduleEffect {
                            boundary,
                            unless_paid: None,
                            effect: vizier_content_magic::ScheduledPayload::CapturedObject {
                                subject: vizier_content_magic::EffectRecipient::Source,
                                action: vizier_content_magic::ScheduledObjectAction::Destroy {
                                    condition: None,
                                },
                            },
                        }
                    } else {
                        EffectSpec::ScheduleEffect {
                            boundary,
                            unless_paid: None,
                            effect: vizier_content_magic::ScheduledPayload::CapturedObject {
                                subject: vizier_content_magic::EffectRecipient::Source,
                                action: vizier_content_magic::ScheduledObjectAction::Move(
                                    vizier_content_magic::ZoneMoveDestination::OwnerHand,
                                ),
                            },
                        }
                    };
                    assert_eq!(delayed, &expected);
                    if step != ScheduleStep::End {
                        continue;
                    }
                    // The pinned grammar supplies source-bound compound delays at the next end step.
                    let oracle_text = format!(
                        "{cost}: {clause} {payload_text} at the beginning of the next end step.{window}"
                    );
                    let source = serde_json::json!({
                        "oracle_id": "00000000-0000-4000-8000-000000000177",
                        "name": "Generic Schedule", "layout": "normal", "type_line": "Artifact",
                        "oracle_text": oracle_text,
                    });
                    let oracle = crate::oracle_fixture_compiler()
                        .compile_json_line(&source.to_string(), &ruleset)
                        .unwrap_or_else(|error| panic!("{oracle_text}: {error:?}"));
                    assert_oracle_programs(&local, &oracle);
                }
            }
        }
    }
}

#[test]
fn legacy_schedule_aliases_decode_through_the_same_model() {
    for (legacy, immediate, fields) in [
        (
            "deal_damage_and_destroy_source_next_end_step target 1",
            "deal_damage target 1",
            "timing = continuously_controlled_since_turn_start; schedule next_end_step { destroy source; }",
        ),
        (
            "prevent_damage_and_return_source_next_end_step target any 1",
            "prevent_damage target 1",
            "schedule next_end_step { move source owner_hand; }",
        ),
    ] {
        let original = input(legacy, "");
        let bytes = original.encode_to_vec();
        let old = compile(&original);
        let new = compile(&input(immediate, fields));
        assert_programs(&old, &new);
        assert_eq!(old.abilities, new.abilities);
        assert_eq!(
            original.encode_to_vec(),
            bytes,
            "decode must not change source identity"
        );
        for fields in [
            "timing = any;",
            "schedule next_draw_step { destroy source; }",
        ] {
            assert!(local_card_input(&input(legacy, fields).definitions[0]).is_err());
        }
    }
}

#[test]
fn activation_timing_fields_cover_the_shared_typed_windows() {
    crate::haste_hexproof_packet_tests::unearth_rejects_wrong_color_wrong_zone_and_instant_timing();
    crate::haste_hexproof_packet_tests::morph_requires_exact_cost_and_turns_up_at_instant_speed();

    let mut windows = vec![
        ("any".to_owned(), ActivationTiming::Any),
        (
            "controller_turn".to_owned(),
            ActivationTiming::ControllerTurn,
        ),
        ("combat".to_owned(), ActivationTiming::Combat),
        ("sorcery".to_owned(), ActivationTiming::Sorcery),
        (
            "opponent_turn_before_attackers".to_owned(),
            ActivationTiming::OpponentTurnBeforeAttackers,
        ),
        (
            "continuously_controlled_since_turn_start".to_owned(),
            ActivationTiming::ContinuouslyControlledSinceTurnStart,
        ),
    ];
    for (word, step) in [
        ("upkeep", TriggerStep::Upkeep),
        ("draw", TriggerStep::Draw),
        ("beginning_of_combat", TriggerStep::BeginningOfCombat),
        ("end_of_combat", TriggerStep::EndOfCombat),
        ("end", TriggerStep::End),
    ] {
        for (word_turn, turn) in [("any_turn", false), ("activators_turn", true)] {
            windows.push((
                format!("step {word} {word_turn}"),
                ActivationTiming::during_step(step, turn),
            ));
        }
    }
    for (word, expected) in windows {
        let parsed = input("deal_damage target 1", &format!("timing = {word};"));
        let decoded = proto::ComplianceInput::decode(parsed.encode_to_vec().as_slice()).unwrap();
        let ability = ability(&decoded).clone();
        let structured = super::activated::structured(0, &ability).unwrap();
        let AbilityAst::ActivatedEffects { activation, .. } = structured.ast else {
            panic!("activated")
        };
        assert_eq!(activation.timing, expected);
    }
}

fn ability(input: &proto::ComplianceInput) -> &proto::AbilityDefinition {
    let Some(proto::local_definition::Kind::Card(card)) = &input.definitions[0].kind else {
        panic!("card")
    };
    &card.abilities[0]
}

fn rejects(ability: &proto::AbilityDefinition) {
    assert!(
        super::activated::structured(0, ability).is_err(),
        "{ability:?}"
    );
}

#[test]
fn schedule_fields_reject_unrepresentable_compositions_and_proto_values() {
    let parsed = input(
        "deal_damage target 1",
        "timing = any; schedule next_end_step { destroy source; }",
    );
    let original = ability(&parsed);
    for kind in [0, 99] {
        let mut value = original.clone();
        value.activation_timing.as_mut().unwrap().kind = kind;
        rejects(&value);
    }
    for step in [
        proto::Step::Unspecified as i32,
        proto::Step::Upkeep as i32,
        99,
    ] {
        let mut value = original.clone();
        value.scheduled_effects[0].next_step = step;
        rejects(&value);
    }
    let mut extra_step = original.clone();
    extra_step.activation_timing.as_mut().unwrap().step = proto::Step::Draw.into();
    rejects(&extra_step);
    let mut extra_turn = original.clone();
    extra_turn
        .activation_timing
        .as_mut()
        .unwrap()
        .on_activators_turn = true;
    rejects(&extra_turn);
    let mut missing = original.clone();
    missing.scheduled_effects[0].effect = None;
    rejects(&missing);
    let mut extra = original.clone();
    extra
        .scheduled_effects
        .push(extra.scheduled_effects[0].clone());
    rejects(&extra);
    let mut operand = original.clone();
    operand.scheduled_effects[0]
        .effect
        .as_mut()
        .unwrap()
        .operands[0]
        .kind = Some(proto::value::Kind::RuleKey("target".to_owned()));
    rejects(&operand);
    for immediate in [
        "draw_cards source_controller 1",
        "prevent_damage source 1",
        "deal_damage target 1 source_controller 1",
    ] {
        rejects(ability(&input(
            immediate,
            "schedule next_end_step { destroy source; }",
        )));
    }
    for kind in [
        proto::AbilityKind::Spell,
        proto::AbilityKind::Triggered,
        proto::AbilityKind::Static,
        proto::AbilityKind::Mana,
    ] {
        let mut value = original.clone();
        value.kind = kind.into();
        assert!(
            super::structured_abilities(&proto::CardDefinition {
                abilities: vec![value],
                ..Default::default()
            })
            .is_err()
        );
    }
}

#[test]
fn schedule_source_grammar_rejects_unknown_or_extra_fields() {
    let valid = r#"
compliance = 3; id = "test.schedule_invalid"; case = "Invalid schedules";
rules = "mcr-2026-08-07"; oracle = "oracle-2026-08-22"; defaults = isolated_action_v3;
definitions { card @source { name = "Generic Schedule"; types = [artifact];
abilities { activated deal_damage target 1 { mana_cost = [generic 2]; FIELDS } } } }
state {} actions {}
"#;
    for fields in [
        "timing = someday;",
        "timing = any; timing = sorcery;",
        "timing = step upkeep;",
        "timing = step cleanup any_turn;",
        "timing = any extra;",
        "schedule next_upkeep { destroy source; }",
        "schedule next_end_step extra { destroy source; }",
        "schedule next_end_step {}",
        "schedule next_end_step { destroy source; move source owner_hand; }",
        "schedule next_end_step { destroy source {}; }",
        "schedule next_end_step { destroy target; }",
        "schedule next_end_step { move source graveyard; }",
        "schedule next_end_step { destroy source extra; }",
    ] {
        assert!(
            parse_input(&valid.replace("FIELDS", fields), "invalid-schedule.mtg").is_err(),
            "{fields}"
        );
    }
}
