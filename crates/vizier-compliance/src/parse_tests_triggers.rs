use super::*;

const SPELL_COUNTER: &str =
    include_str!("testdata/parse-spell-cast-opponent-adds-source-counter.mtg");
const DEATH_MANA: &str = include_str!("testdata/source-death-adds-mana.mtg");
const TYPE_PAYMENT: &str =
    include_str!("testdata/parse-spell-cast-card-type-payment-gains-life.mtg");
const SCHEDULED_TOKEN: &str = include_str!("testdata/source-death-schedules-token.mtg");
const STATE_NO_CONTROLLED_TYPE: &str =
    include_str!("testdata/parse-state-no-controlled-card-type-sacrifices-source.mtg");
const STATE_NO_PERMANENTS: &str =
    include_str!("testdata/parse-state-no-permanents-sacrifices-source.mtg");
const SACRIFICE_SUBTYPE: &str =
    include_str!("testdata/sacrifice-subtype-followup-applies-original.mtg");
const EXTREMAL_DESTRUCTION: &str =
    include_str!("testdata/upkeep-destroys-one-least-power-original.mtg");
const UNIQUE_LIFE_LEADER: &str = include_str!("testdata/parse-unique-life-leader.mtg");
const NONSACRIFICE_ZONE_TRIGGER: &str =
    include_str!("testdata/nonsacrifice-zone-trigger-draws-original.mtg");
const SOURCE_ENTRY_LIFE: &str = include_str!("testdata/source-entry-gains-life-creature.mtg");
const DELAYED_LIFE_LOSS: &str = include_str!("testdata/parse-delayed-life-loss-unpaid.mtg");
const TRIGGERED_KEYWORD: &str = include_str!("testdata/parse-triggered-keyword.mtg");
const COMBAT_BLOCK_TRIGGER: &str =
    include_str!("testdata/combat-block-delays-destruction-and-excludes-walls-original.mtg");

#[test]
fn step_keyword_grant_preserves_independent_typed_axes() {
    let input = parse_input(TRIGGERED_KEYWORD, "triggered-keyword.mtg")
        .expect("parse triggered keyword grant");
    let operation = first_operation(&input);
    assert_eq!(operation.operation_key, "step_grant_keyword");
    assert!(matches!(
        operation.operands.as_slice(),
        [
            proto::Value { kind: Some(proto::value::Kind::RuleKey(step)) },
            proto::Value { kind: Some(proto::value::Kind::RuleKey(scope)) },
            proto::Value { kind: Some(proto::value::Kind::Keyword(keyword)) },
            proto::Value { kind: Some(proto::value::Kind::RuleKey(recipient)) },
            proto::Value { kind: Some(proto::value::Kind::CardType(card_type)) },
            proto::Value { kind: Some(proto::value::Kind::RuleKey(exclusion)) },
            proto::Value { kind: Some(proto::value::Kind::Subtype(subtype)) },
            proto::Value { kind: Some(proto::value::Kind::RuleKey(controller)) },
            proto::Value { kind: Some(proto::value::Kind::RuleKey(duration)) },
        ] if step == "upkeep"
            && scope == "source_controller"
            && keyword == "forestwalk"
            && recipient == "target"
            && card_type == "creature"
            && exclusion == "excluding_subtype"
            && subtype == "wall"
            && controller == "opponent"
            && duration == "next_upkeep"
    ));
    crate::compile_local_definitions(&input.definitions).expect("typed keyword grant compiles");

    let legacy = TRIGGERED_KEYWORD.replace(
        "recipient target creature excluding_subtype wall controller opponent duration next_upkeep",
        "target creature excluding_subtype wall controller opponent until_next upkeep",
    );
    let legacy = parse_input(&legacy, "legacy-triggered-keyword.mtg")
        .expect("legacy keyword grammar remains compatible");
    assert_eq!(first_operation(&legacy), operation);
}

#[test]
fn legacy_combat_relation_grammar_lowers_to_the_generic_operation() {
    let generic = parse_input(COMBAT_BLOCK_TRIGGER, "combat-relation.mtg")
        .expect("generic combat relation grammar");
    let operation = first_operation(&generic);
    assert_eq!(operation.operation_key, "combat_block_delayed_destroy");
    assert!(matches!(
        operation.operands.as_slice(),
        [
            proto::Value { kind: Some(proto::value::Kind::RuleKey(role)) },
            proto::Value { kind: Some(proto::value::Kind::RuleKey(relation)) },
            proto::Value { kind: Some(proto::value::Kind::Subtype(subtype)) },
        ] if role == "either" && relation == "non_subtype" && subtype == "wall"
    ));
    let legacy = COMBAT_BLOCK_TRIGGER.replace(
        "combat_block source_role either matching non_subtype wall",
        "combat_block matching non_subtype wall",
    );
    let legacy = parse_input(&legacy, "legacy-combat-relation.mtg")
        .expect("legacy combat relation grammar remains compatible");
    assert_eq!(first_operation(&legacy), first_operation(&generic));
}

#[test]
fn delayed_life_loss_preserves_loss_and_cancellation_cost() {
    let input =
        parse_input(DELAYED_LIFE_LOSS, "delayed-life-loss.mtg").expect("parse delayed life loss");
    let operation = first_operation(&input);
    assert_eq!(
        operation.operation_key,
        "damage_player_delayed_life_loss_unless_paid"
    );
    assert!(matches!(
        operation.operands.as_slice(),
        [
            proto::Value {
                kind: Some(proto::value::Kind::Integer(1))
            },
            proto::Value {
                kind: Some(proto::value::Kind::Integer(1))
            },
        ]
    ));
    crate::compile_local_definitions(&input.definitions).expect("delayed life loss compiles");
}

#[test]
fn spell_cast_counter_trigger_preserves_typed_parts() {
    let input = parse_input(SPELL_COUNTER, "spell-counter.mtg").expect("parse spell trigger");
    let operation = first_operation(&input);
    assert_eq!(operation.operation_key, "spell_cast_change_source_counters");
    assert!(matches!(
        operation.operands[0].kind,
        Some(proto::value::Kind::CardType(ref value)) if value == "artifact"
    ));
    assert!(matches!(
        operation.operands[1].kind,
        Some(proto::value::Kind::RuleKey(ref value))
            if value == "opponent_of_source_controller"
    ));
    crate::compile_local_definitions(&input.definitions).expect("counter trigger compiles");
}

#[test]
fn source_death_mana_trigger_preserves_kind_and_amount() {
    let input = parse_input(DEATH_MANA, "death-mana.mtg").expect("parse death trigger");
    let operation = first_operation(&input);
    assert_eq!(operation.operation_key, "source_dies_add_mana");
    assert!(matches!(
        operation.operands.as_slice(),
        [
            proto::Value {
                kind: Some(proto::value::Kind::ManaKind(kind)),
            },
            proto::Value {
                kind: Some(proto::value::Kind::Integer(4)),
            }
        ] if *kind == proto::ManaKind::Colorless as i32
    ));
    crate::compile_local_definitions(&input.definitions).expect("death mana trigger compiles");
}

#[test]
fn spell_cast_payment_accepts_a_typed_card_type_filter() {
    let input = parse_input(TYPE_PAYMENT, "type-payment.mtg").expect("parse payment trigger");
    let operation = first_operation(&input);
    assert_eq!(
        operation.operation_key,
        "spell_cast_controller_may_pay_gain_life"
    );
    assert!(matches!(
        operation.operands[0].kind,
        Some(proto::value::Kind::CardType(ref value)) if value == "artifact"
    ));
    crate::compile_local_definitions(&input.definitions).expect("type payment trigger compiles");
}

#[test]
fn delayed_token_and_state_absence_forms_preserve_typed_operands() {
    let scheduled =
        parse_input(SCHEDULED_TOKEN, "scheduled-token.mtg").expect("parse scheduled token trigger");
    assert_eq!(
        first_operation(&scheduled).operation_key,
        "source_dies_schedule_token_next_end_step"
    );
    crate::compile_local_definitions(&scheduled.definitions).expect("scheduled token compiles");

    for (source, path, operation_key) in [
        (
            STATE_NO_CONTROLLED_TYPE,
            "state-no-controlled.mtg",
            "state_no_controlled_card_type_sacrifice_source",
        ),
        (
            STATE_NO_PERMANENTS,
            "state-no-permanents.mtg",
            "state_no_permanents_sacrifice_source",
        ),
    ] {
        let input = parse_input(source, path).expect("parse state absence trigger");
        let operation = first_operation(&input);
        assert_eq!(operation.operation_key, operation_key);
        assert!(matches!(
            operation.operands[0].kind,
            Some(proto::value::Kind::CardType(_))
        ));
        crate::compile_local_definitions(&input.definitions).expect("state trigger compiles");
    }
}

#[test]
fn delayed_token_and_state_absence_forms_reject_unknown_shapes() {
    assert!(
        parse_input(
            &SCHEDULED_TOKEN.replace("next_end_step", "next_upkeep"),
            "bad-scheduled-token.mtg",
        )
        .is_err()
    );
    assert!(
        parse_input(
            &STATE_NO_PERMANENTS.replace(" effect sacrifice_source", " sacrifice_source"),
            "bad-state-trigger.mtg",
        )
        .is_err()
    );
}

#[test]
fn sacrifice_subtype_followup_preserves_typed_operands() {
    let input = parse_input(SACRIFICE_SUBTYPE, "sacrifice-subtype.mtg")
        .expect("parse conditional sacrifice trigger");
    let operation = first_operation(&input);
    assert_eq!(
        operation.operation_key,
        "upkeep_sacrifice_permanent_conditional_subtype_damage"
    );
    assert!(matches!(
        operation.operands.as_slice(),
        [
            proto::Value {
                kind: Some(proto::value::Kind::CardType(card_type)),
            },
            proto::Value {
                kind: Some(proto::value::Kind::Subtype(subtype)),
            },
            proto::Value {
                kind: Some(proto::value::Kind::Integer(3)),
            },
        ] if card_type == "land" && subtype == "island"
    ));
    crate::compile_local_definitions(&input.definitions)
        .expect("conditional sacrifice trigger compiles");
}

#[test]
fn extremal_destruction_preserves_typed_choice_contract() {
    let input = parse_input(EXTREMAL_DESTRUCTION, "extremal-destruction.mtg")
        .expect("parse extremal destruction trigger");
    let operation = first_operation(&input);
    assert_eq!(operation.operation_key, "upkeep_choose_destroy_extremal");
    assert!(matches!(
        operation.operands.as_slice(),
        [
            proto::Value {
                kind: Some(proto::value::Kind::CardType(card_type)),
            },
            proto::Value {
                kind: Some(proto::value::Kind::RuleKey(extremum)),
            },
            proto::Value {
                kind: Some(proto::value::Kind::Boolean(false)),
            },
            proto::Value {
                kind: Some(proto::value::Kind::Boolean(false)),
            },
        ] if card_type == "creature" && extremum == "least_power"
    ));
    crate::compile_local_definitions(&input.definitions)
        .expect("extremal destruction trigger compiles");
}

#[test]
fn unique_life_leader_preserves_typed_control_contract() {
    let input = parse_input(UNIQUE_LIFE_LEADER, "unique-life-leader.mtg")
        .expect("parse unique life leader trigger");
    let operation = first_operation(&input);
    assert_eq!(
        operation.operation_key,
        "upkeep_unique_greatest_life_player_controls_source"
    );
    assert!(operation.operands.is_empty());
    crate::compile_local_definitions(&input.definitions)
        .expect("unique life leader trigger compiles");
}

#[test]
fn nonsacrifice_zone_trigger_preserves_reason_and_draw() {
    let input = parse_input(NONSACRIFICE_ZONE_TRIGGER, "nonsacrifice-zone-trigger.mtg")
        .expect("parse nonsacrifice zone trigger");
    let operation = first_operation(&input);
    assert_eq!(operation.operation_key, "zone_change_trigger");
    assert!(matches!(
        operation.operands.as_slice(),
        [
            _,
            _,
            _,
            _,
            _,
            proto::Value {
                kind: Some(proto::value::Kind::RuleKey(reason)),
            },
            proto::Value {
                kind: Some(proto::value::Kind::RuleKey(effect)),
            },
            _,
            proto::Value {
                kind: Some(proto::value::Kind::Integer(1)),
            },
        ] if reason == "not_sacrifice" && effect == "draw"
    ));
    crate::compile_local_definitions(&input.definitions)
        .expect("nonsacrifice zone trigger compiles");

    let entry = parse_input(SOURCE_ENTRY_LIFE, "source-entry-gains-life-creature.mtg")
        .expect("source-only entry case should parse");
    let operation = first_operation(&entry);
    assert_eq!(operation.operation_key, "zone_change_trigger");
    assert!(matches!(
        operation.operands.as_slice(),
        [_, _, _, _, _, _, _, _, _, proto::Value {
            kind: Some(proto::value::Kind::RuleKey(subject)),
        }] if subject == "source"
    ));
    crate::compile_local_definitions(&entry.definitions)
        .expect("source-only entry trigger compiles");
    let wrong_effect = SOURCE_ENTRY_LIFE.replace("effect gain_life", "effect lose_life");
    assert_eq!(
        parse_input(&wrong_effect, "wrong-entry-effect.mtg")
            .expect_err("unsupported effect must be rejected")
            .kind(),
        ComplianceErrorKind::Invalid
    );
}

fn first_operation(input: &proto::ComplianceInput) -> &proto::TypedOperation {
    let Some(proto::local_definition::Kind::Card(card)) = &input.definitions[0].kind else {
        panic!("local trigger card")
    };
    &card.abilities[0].operations[0]
}
