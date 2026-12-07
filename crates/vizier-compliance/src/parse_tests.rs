use prost::Message;
use vizier_protocol::vizier::test::compliance::v1 as proto;
use {super::parse_input, crate::ComplianceErrorKind};

#[path = "parse_tests_activation_condition.rs"]
mod activation_condition;
#[path = "parse_tests_chosen_basic_land_type.rs"]
mod chosen_basic_land_type;
#[path = "parse_tests_clockwork.rs"]
mod clockwork;
#[path = "parse_tests_conditional_blast.rs"]
mod conditional_blast;
#[path = "parse_tests_divided_target.rs"]
mod divided_target;
#[path = "parse_tests_divisions.rs"]
mod divisions;
#[path = "parse_tests_entry.rs"]
mod entry;
#[path = "parse_tests_living_artifact.rs"]
mod living_artifact;
#[path = "parse_tests_mana_spend_restriction.rs"]
mod mana_spend_restriction;
#[path = "parse_tests_names.rs"]
mod names;
#[path = "parse_tests_scavenging.rs"]
mod scavenging;
#[path = "parse_tests_static_selected.rs"]
mod static_selected;
#[path = "parse_tests_stored_integer.rs"]
mod stored_integer;
#[path = "parse_tests_triggers.rs"]
mod triggers;
#[path = "parse_tests_untap.rs"]
mod untap;
#[path = "parse_tests_version.rs"]
mod version;

include!("parse_test_inputs.rs");

#[test]
fn shared_bolt_case_has_typed_target() {
    version::assert_language_boundaries();
    let input = parse_input(BOLT, "bolt.mtg").expect("parse");
    let action = input.actions[0].kind.as_ref().expect("kind");
    let proto::action::Kind::Cast(cast) = action else {
        panic!("cast")
    };
    let target = &cast.choices.as_ref().expect("choices").target_groups[0].targets[0];
    assert!(
        matches!(target.kind, Some(proto::target_ref::Kind::Player(ref player)) if player == "A")
    );
    assert_eq!(
        proto::ComplianceInput::decode(input.encode_to_vec().as_slice()).expect("decode"),
        input
    );
}

#[test]
fn chosen_x_effects_preserve_typed_numeric_operands() {
    super::return_cost_tests::assert_return_cost_choice_accepts_multiple_object_aliases();
    for (source, path, operation_key) in [
        (CHOSEN_X_LIFE, "chosen-x-life.mtg", "gain_life"),
        (CHOSEN_X_PUMP, "chosen-x-pump.mtg", "pump_until_end_of_turn"),
    ] {
        let input = parse_input(source, path).expect("parse chosen-X effect");
        let card = input
            .definitions
            .iter()
            .find_map(|definition| match &definition.kind {
                Some(proto::local_definition::Kind::Card(card)) if !card.abilities.is_empty() => {
                    Some(card)
                }
                _ => None,
            })
            .expect("card with chosen-X ability");
        let operation = &card.abilities[0].operations[0];
        assert_eq!(operation.operation_key, operation_key);
        assert!(operation.operands.iter().any(|operand| {
            matches!(
                operand.kind.as_ref(),
                Some(proto::value::Kind::RuleKey(value)) if value == "chosen_x"
            )
        }));
    }
    divisions::divisions_attach_to_their_own_target_group();
    divisions::a_target_group_without_divisions_keeps_an_empty_division_list();
    divisions::divisions_require_one_matching_target_group();
    divided_target::assert_divided_target_groups_preserve_each_target_allocation();
}

#[test]
fn mass_damage_preserves_typed_recipient_filters() {
    mass_damage_assertions::assert_recipient_filters();
}

#[test]
fn local_definition_preserves_repeated_modes() {
    crate::mentor_charm_review_tests::chaos_modes_restrict_targets_and_haste_expires();
    let input = parse_input(LOCAL, "local.mtg").expect("parse");
    assert_eq!(input.definitions.len(), 1);
    let proto::action::Kind::Cast(cast) = input.actions[0].kind.as_ref().expect("cast") else {
        panic!("cast")
    };
    assert_eq!(
        cast.choices.as_ref().expect("choices").mode_groups[0]
            .modes
            .len(),
        3
    );
    assert!(!input.overlay_hash.is_empty());
}

#[test]
fn activated_damage_preserves_cost_operation_and_target() {
    crate::virtuous_role_foundation_tests::assert_noncombat();
    template_morph_form_preserves_the_existing_definition();
    let input = parse_input(ACTIVATED_DAMAGE, "activated-damage.mtg").expect("parse");
    let Some(proto::local_definition::Kind::Card(card)) = &input.definitions[0].kind else {
        panic!("card")
    };
    let ability = &card.abilities[0];
    assert_eq!(ability.kind(), proto::AbilityKind::Activated);
    assert!(ability.taps_source);
    assert!(
        ability
            .activation_mana_cost
            .as_ref()
            .expect("mana cost")
            .requirements
            .is_empty()
    );
    assert_eq!(ability.operations[0].operation_key, "deal_damage");
    assert_eq!(ability.operations[0].operands.len(), 4);

    let proto::action::Kind::Activate(activate) = input.actions[0].kind.as_ref().expect("activate")
    else {
        panic!("activate")
    };
    let target = &activate.choices.as_ref().expect("choices").target_groups[0].targets[0];
    assert!(
        matches!(target.kind, Some(proto::target_ref::Kind::Player(ref player)) if player == "B")
    );
    assert_eq!(
        proto::ComplianceInput::decode(input.encode_to_vec().as_slice()).expect("decode"),
        input
    );

    let input = parse_input(PAID_MANA, "paid-mana.mtg").expect("parse paid mana");
    let definition = input
        .definitions
        .iter()
        .find(|definition| definition.alias == "paid_any_color_mana")
        .expect("paid mana definition");
    let Some(proto::local_definition::Kind::Card(card)) = &definition.kind else {
        panic!("card")
    };
    let ability = &card.abilities[0];
    assert_eq!(ability.kind(), proto::AbilityKind::Mana);
    assert!(ability.taps_source);
    assert_eq!(
        ability
            .activation_mana_cost
            .as_ref()
            .expect("activation cost")
            .requirements[0]
            .amount,
        2
    );
    let sacrificed = input
        .definitions
        .iter()
        .find(|definition| definition.alias == "sacrificed_any_color_mana")
        .expect("sacrificed mana definition");
    let Some(proto::local_definition::Kind::Card(card)) = &sacrificed.kind else {
        panic!("card")
    };
    let ability = &card.abilities[0];
    assert!(ability.taps_source);
    assert!(ability.sacrifices_source);
    assert_eq!(
        ability.operations[0].operands[1].kind,
        Some(proto::value::Kind::Integer(3))
    );
    let self_untap = input
        .definitions
        .iter()
        .find(|definition| definition.alias == "activated_self_untap")
        .expect("source-relative untap definition");
    let Some(proto::local_definition::Kind::Card(card)) = &self_untap.kind else {
        panic!("card")
    };
    assert_eq!(card.abilities[0].operations[0].operation_key, "set_tapped");
    assert!(matches!(
        card.abilities[0].operations[0].operands[0].kind.as_ref(),
        Some(proto::value::Kind::RuleKey(value)) if value == "source"
    ));
    let untap_restriction = input
        .definitions
        .iter()
        .find(|definition| definition.alias == "static_untap_restriction")
        .expect("static untap restriction definition");
    let Some(proto::local_definition::Kind::Card(card)) = &untap_restriction.kind else {
        panic!("card")
    };
    assert_eq!(
        card.abilities[0].operations[0].operation_key,
        "static_does_not_untap_during_untap_step"
    );
    let power_untap_restriction = input
        .definitions
        .iter()
        .find(|definition| definition.alias == "static_power_untap_restriction")
        .expect("power-filtered static untap restriction definition");
    let Some(proto::local_definition::Kind::Card(card)) = &power_untap_restriction.kind else {
        panic!("card")
    };
    let operation = &card.abilities[0].operations[0];
    assert_eq!(
        operation.operation_key,
        "static_does_not_untap_during_untap_step"
    );
    assert!(matches!(
        operation.operands[0].kind.as_ref(),
        Some(proto::value::Kind::RuleKey(value)) if value == "creature_power_at_least"
    ));
    assert_eq!(
        operation.operands[1].kind,
        Some(proto::value::Kind::Integer(3))
    );
    let untap_maximum = input
        .definitions
        .iter()
        .find(|definition| definition.alias == "static_untap_maximum")
        .expect("static untap maximum definition");
    let Some(proto::local_definition::Kind::Card(card)) = &untap_maximum.kind else {
        panic!("card")
    };
    let operation = &card.abilities[0].operations[0];
    assert_eq!(operation.operation_key, "static_untap_maximum");
    assert!(matches!(
        operation.operands[0].kind.as_ref(),
        Some(proto::value::Kind::CardType(value)) if value == "land"
    ));
    assert_eq!(
        operation.operands[1].kind,
        Some(proto::value::Kind::Integer(1))
    );
    assert!(matches!(
        operation.operands[2].kind.as_ref(),
        Some(proto::value::Kind::RuleKey(value)) if value == "untapped"
    ));
    let creature_untap_maximum = input
        .definitions
        .iter()
        .find(|definition| definition.alias == "static_creature_untap_maximum")
        .expect("static creature untap maximum definition");
    let Some(proto::local_definition::Kind::Card(card)) = &creature_untap_maximum.kind else {
        panic!("card")
    };
    let operation = &card.abilities[0].operations[0];
    assert_eq!(operation.operation_key, "static_untap_maximum");
    assert!(matches!(
        operation.operands[0].kind.as_ref(),
        Some(proto::value::Kind::CardType(value)) if value == "creature"
    ));
    assert!(matches!(
        operation.operands[2].kind.as_ref(),
        Some(proto::value::Kind::RuleKey(value)) if value == "any"
    ));
    let proto::action::Kind::Activate(activate) = input.actions[2].kind.as_ref().expect("activate")
    else {
        panic!("activate")
    };
    assert!(matches!(
        activate.choices.as_ref().expect("choices").choices[0]
            .value
            .as_ref()
            .and_then(|value| value.kind.as_ref()),
        Some(proto::value::Kind::ManaKind(value))
            if *value == proto::ManaKind::Green as i32
    ));
}

#[test]
fn activated_draw_preserves_controller_relative_operation() {
    crate::virtuous_role_foundation_tests::assert_combat_draw();
    let input = parse_input(ACTIVATED_DRAW, "activated-draw.mtg").expect("parse");
    let Some(proto::local_definition::Kind::Card(card)) = &input.definitions[0].kind else {
        panic!("card")
    };
    let ability = &card.abilities[0];
    assert_eq!(ability.kind(), proto::AbilityKind::Activated);
    assert!(ability.taps_source);
    assert_eq!(ability.operations[0].operation_key, "draw_cards");
    assert_eq!(ability.operations[0].operands.len(), 2);
    assert!(
        ability.operations[0].operands[0]
            .kind
            .as_ref()
            .is_some_and(|kind| {
                matches!(kind, proto::value::Kind::RuleKey(value) if value == "source_controller")
            })
    );

    let proto::action::Kind::Activate(activate) = input.actions[0].kind.as_ref().expect("activate")
    else {
        panic!("activate")
    };
    assert!(
        activate
            .choices
            .as_ref()
            .expect("choices")
            .target_groups
            .is_empty()
    );

    let zero = ACTIVATED_DRAW.replace(
        "activated draw_cards source_controller 1",
        "activated draw_cards source_controller 0",
    );
    let error = parse_input(&zero, "activated-draw-zero.mtg").expect_err("zero draw");
    assert_eq!(error.kind(), ComplianceErrorKind::Invalid);
}

#[test]
fn regeneration_operations_are_typed_and_reject_extra_operands() {
    let input = parse_input(REGENERATION, "regeneration.mtg").expect("parse regeneration");
    let Some(proto::local_definition::Kind::Card(card)) = &input.definitions[0].kind else {
        panic!("regenerator card")
    };
    let ability = &card.abilities[0];
    assert_eq!(ability.kind(), proto::AbilityKind::Activated);
    assert_eq!(ability.operations[0].operation_key, "self_regenerate");
    assert!(ability.operations[0].operands.is_empty());

    let attached_source =
        REGENERATION.replace("activated self_regenerate", "activated attached_regenerate");
    let attached = parse_input(&attached_source, "regenerate-attached.mtg")
        .expect("parse attached regeneration");
    let Some(proto::local_definition::Kind::Card(card)) = &attached.definitions[0].kind else {
        panic!("attached regeneration card")
    };
    assert_eq!(
        card.abilities[0].operations[0].operation_key,
        "attached_regenerate"
    );
    assert!(card.abilities[0].operations[0].operands.is_empty());

    let spell_source = REGENERATION.replace(
        "spell destroy_target card_type creature",
        "spell regenerate_target",
    );
    let spell = parse_input(&spell_source, "regenerate-target.mtg").expect("parse spell");
    let Some(proto::local_definition::Kind::Card(card)) = &spell.definitions[1].kind else {
        panic!("regeneration spell")
    };
    assert_eq!(card.abilities[0].kind(), proto::AbilityKind::Spell);
    assert_eq!(
        card.abilities[0].operations[0].operation_key,
        "regenerate_target"
    );
    assert!(card.abilities[0].operations[0].operands.is_empty());

    for (source, path) in [
        (
            REGENERATION.replace(
                "activated self_regenerate",
                "activated self_regenerate target",
            ),
            "regenerate-self-extra.mtg",
        ),
        (
            spell_source.replace(
                "spell regenerate_target",
                "spell regenerate_target creature",
            ),
            "regenerate-target-extra.mtg",
        ),
        (
            attached_source.replace(
                "activated attached_regenerate",
                "activated attached_regenerate target",
            ),
            "regenerate-attached-extra.mtg",
        ),
    ] {
        let error = parse_input(&source, path).expect_err("extra regeneration operand");
        assert_eq!(error.kind(), ComplianceErrorKind::Invalid);
    }
}

#[test]
fn nonregenerable_destruction_preserves_selector_domains() {
    let targeted = parse_input(DESTROY_WITHOUT_REGENERATION, "no-regen-target.mtg")
        .expect("targeted destruction");
    let Some(proto::local_definition::Kind::Card(card)) = &targeted.definitions[1].kind else {
        panic!("targeted destruction card")
    };
    let operation = &card.abilities[0].operations[0];
    assert_eq!(
        operation.operation_key,
        "destroy_target_without_regeneration"
    );
    assert!(matches!(
        operation.operands[0].kind,
        Some(proto::value::Kind::Subtype(ref subtype)) if subtype == "wall"
    ));
    crate::compile_local_definitions(&targeted.definitions).expect("targeted operation compiles");

    let mass = parse_input(DESTROY_ALL_WITHOUT_REGENERATION, "no-regen-all.mtg")
        .expect("mass destruction");
    let Some(proto::local_definition::Kind::Card(card)) = &mass.definitions[1].kind else {
        panic!("mass destruction card")
    };
    let operation = &card.abilities[0].operations[0];
    assert_eq!(operation.operation_key, "destroy_all_without_regeneration");
    assert!(matches!(
        operation.operands[0].kind,
        Some(proto::value::Kind::CardType(ref card_type)) if card_type == "creature"
    ));
    crate::compile_local_definitions(&mass.definitions).expect("mass operation compiles");

    let constrained = parse_input(CONSTRAINED_DESTROY, "constrained-destroy.mtg")
        .expect("constrained destruction");
    let Some(proto::local_definition::Kind::Card(card)) = &constrained.definitions[1].kind else {
        panic!("constrained destruction card")
    };
    let operation = &card.abilities[0].operations[0];
    assert_eq!(
        operation.operation_key,
        "destroy_target_without_regeneration"
    );
    assert!(matches!(
        operation.operands[0].kind,
        Some(proto::value::Kind::RuleKey(ref key)) if key == "permanent_characteristics"
    ));
    assert!(matches!(
        operation.operands[5].kind,
        Some(proto::value::Kind::Color(color))
            if color == proto::Color::Black as i32
    ));
    crate::compile_local_definitions(&constrained.definitions)
        .expect("constrained operation compiles");
}

#[test]
fn compound_exile_preserves_its_creature_target_domain() {
    let input = parse_input(COMPOUND_EXILE, "compound-exile.mtg").expect("compound exile");
    let Some(proto::local_definition::Kind::Card(card)) = &input.definitions[0].kind else {
        panic!("compound exile card")
    };
    let operation = &card.abilities[0].operations[0];
    assert_eq!(
        operation.operation_key,
        "exile_target_gain_life_equal_power"
    );
    assert!(matches!(
        operation.operands[0].kind,
        Some(proto::value::Kind::CardType(ref card_type)) if card_type == "creature"
    ));
    crate::compile_local_definitions(&input.definitions).expect("compound exile compiles");
}

#[test]
fn enchant_land_is_typed_and_rejects_extra_operands() {
    crate::virtuous_role_foundation_tests::assert_targets();
    let input = parse_input(LAND_AURA, "land-aura.mtg").expect("parse land Aura");
    let Some(proto::local_definition::Kind::Card(card)) = &input.definitions[0].kind else {
        panic!("land Aura")
    };
    assert_eq!(
        card.abilities[0].operations[0].operation_key,
        "aura_enchant_land"
    );
    assert!(card.abilities[0].operations[0].operands.is_empty());

    let invalid = LAND_AURA.replace("spell aura_enchant_land", "spell aura_enchant_land target");
    let error = parse_input(&invalid, "land-aura-extra.mtg").expect_err("extra target operand");
    assert_eq!(error.kind(), ComplianceErrorKind::Invalid);
}

#[test]
fn enchant_artifact_is_typed_and_rejects_extra_operands() {
    crate::mentor_charm_review_tests::artifact_grants_include_noncreatures_and_follow_controller_and_departure();
    let input = parse_input(ARTIFACT_AURA, "artifact-aura.mtg").expect("parse artifact Aura");
    let Some(proto::local_definition::Kind::Card(card)) = &input.definitions[0].kind else {
        panic!("artifact Aura")
    };
    assert_eq!(
        card.abilities[0].operations[0].operation_key,
        "aura_enchant_artifact"
    );
    assert!(card.abilities[0].operations[0].operands.is_empty());

    let invalid = ARTIFACT_AURA.replace(
        "spell aura_enchant_artifact",
        "spell aura_enchant_artifact target",
    );
    let error = parse_input(&invalid, "artifact-aura-extra.mtg").expect_err("extra target operand");
    assert_eq!(error.kind(), ComplianceErrorKind::Invalid);
}

#[test]
fn attached_control_contribution_is_typed_and_rejects_other_selectors() {
    let input = parse_input(CONTROL_AURA, "control-aura.mtg").expect("parse control Aura");
    let Some(proto::local_definition::Kind::Card(card)) = &input.definitions[0].kind else {
        panic!("control Aura")
    };
    let operation = &card.abilities[1].operations[0];
    assert_eq!(
        operation.operation_key,
        "static_set_controller_to_source_controller"
    );
    assert_eq!(operation.operands.len(), 1);

    let invalid = CONTROL_AURA.replace("attached_creature", "creature");
    let error = parse_input(&invalid, "control-aura-selector.mtg")
        .expect_err("non-attached control selector");
    assert_eq!(error.kind(), ComplianceErrorKind::Invalid);
}

#[test]
fn modal_blast_operation_preserves_color_and_rejects_missing_domain() {
    crate::mentor_charm_review_tests::darigaaz_modes_restrict_graveyard_and_type_and_pump_expires();
    crate::restraint_packet_tests::reusable_grant_and_modal_token_foundations();
    let input = parse_input(MODAL_BLAST, "modal-blast.mtg").expect("modal blast");
    let Some(proto::local_definition::Kind::Card(card)) = &input.definitions[0].kind else {
        panic!("modal blast card")
    };
    let operation = &card.abilities[0].operations[0];
    assert_eq!(operation.operation_key, "counter_or_destroy_target");
    assert!(matches!(
        operation.operands[0].kind,
        Some(proto::value::Kind::Color(value)) if value == proto::Color::Red as i32
    ));

    let invalid = MODAL_BLAST.replace(
        "counter_or_destroy_target color red",
        "counter_or_destroy_target red",
    );
    assert_eq!(
        parse_input(&invalid, "modal-blast-domain.mtg")
            .expect_err("missing color domain")
            .kind(),
        ComplianceErrorKind::Invalid
    );
    conditional_blast::assert_conditional_blast_adds_a_mode_key_and_rejects_an_unknown_one();
}

#[test]
fn protection_operation_preserves_color_and_rejects_missing_domain() {
    let input = parse_input(PROTECTION, "protection.mtg").expect("protection");
    let Some(proto::local_definition::Kind::Card(card)) = &input.definitions[0].kind else {
        panic!("protected card")
    };
    let operation = &card.abilities[0].operations[0];
    assert_eq!(operation.operation_key, "static_protection_from_color");
    assert!(matches!(
        operation.operands[0].kind,
        Some(proto::value::Kind::Color(value)) if value == proto::Color::Red as i32
    ));

    let invalid = PROTECTION.replace("protection_from color red", "protection_from red");
    assert_eq!(
        parse_input(&invalid, "protection-domain.mtg")
            .expect_err("missing color domain")
            .kind(),
        ComplianceErrorKind::Invalid
    );
}

#[test]
fn attached_protection_preserves_color_and_source_exemption() {
    let input = parse_input(WARD_PROTECTION, "ward-protection.mtg").expect("ward protection");
    let definition = input
        .definitions
        .iter()
        .find(|definition| definition.alias == "ward")
        .unwrap();
    let Some(proto::local_definition::Kind::Card(card)) = &definition.kind else {
        panic!("ward card")
    };
    let operation = &card.abilities[1].operations[0];
    assert_eq!(
        operation.operation_key,
        "static_attached_protection_from_color"
    );
    assert!(matches!(
        operation.operands[0].kind,
        Some(proto::value::Kind::Color(value)) if value == proto::Color::White as i32
    ));
    assert!(matches!(
        operation.operands[1].kind,
        Some(proto::value::Kind::Boolean(true))
    ));

    let invalid = WARD_PROTECTION.replace(
        "source_attachment_exempt true",
        "source_attachment_exempt maybe",
    );
    assert_eq!(
        parse_input(&invalid, "ward-protection-boolean.mtg")
            .expect_err("invalid exemption")
            .kind(),
        ComplianceErrorKind::Invalid
    );
}

#[test]
fn attached_blocker_restriction_preserves_wall_subtype() {
    crate::restraint_packet_tests::each_aura_rejects_attack_block_and_noncreature_enchantment();
    let input = parse_input(WALL_ONLY_BLOCKING, "wall-only-blocking.mtg").expect("wall blocking");
    let Some(proto::local_definition::Kind::Card(card)) = &input.definitions[0].kind else {
        panic!("aura card")
    };
    let operation = &card.abilities[1].operations[0];
    assert_eq!(
        operation.operation_key,
        "static_attached_blockable_only_by_subtype"
    );
    assert!(matches!(
        operation.operands[0].kind.as_ref(),
        Some(proto::value::Kind::Subtype(value)) if value == "wall"
    ));

    let invalid = WALL_ONLY_BLOCKING.replace("subtype wall", "subtype elf");
    assert_eq!(
        crate::compile_local_definitions(
            &parse_input(&invalid, "unsupported-blocking-subtype.mtg")
                .expect("syntax")
                .definitions,
        )
        .expect_err("unsupported subtype")
        .kind(),
        ComplianceErrorKind::Unsupported
    );
}

#[test]
fn wall_aura_preserves_target_and_defender_exception_subtypes() {
    let input = parse_input(WALL_DEFENDER_EXCEPTION, "wall-defender-exception.mtg")
        .expect("Wall defender exception");
    let Some(proto::local_definition::Kind::Card(card)) = &input.definitions[0].kind else {
        panic!("Aura card")
    };
    assert_eq!(
        card.abilities[0].operations[0].operation_key,
        "aura_enchant_subtype"
    );
    assert!(matches!(
        card.abilities[0].operations[0].operands[0].kind.as_ref(),
        Some(proto::value::Kind::Subtype(value)) if value == "wall"
    ));
    assert_eq!(
        card.abilities[1].operations[0].operation_key,
        "static_attached_can_attack_as_though_no_defender"
    );
    assert!(matches!(
        card.abilities[1].operations[0].operands[0].kind.as_ref(),
        Some(proto::value::Kind::Subtype(value)) if value == "wall"
    ));
}

#[test]
fn characteristic_count_selectors_remain_typed() {
    crate::virtuous_role_foundation_tests::assert_counting();
    let input = parse_input(CHARACTERISTIC_COUNTS, "characteristic-counts.mtg")
        .expect("characteristic counts");
    let expected = [
        "battlefield_creatures_named_source",
        "source_controller_non_wall_creatures",
        "source_controller_swamps",
    ];
    for (definition, expected) in input.definitions.iter().take(3).zip(expected) {
        let Some(proto::local_definition::Kind::Card(card)) = &definition.kind else {
            panic!("creature card")
        };
        let operation = &card.abilities[0].operations[0];
        assert_eq!(
            operation.operation_key,
            "static_define_power_toughness_from_count"
        );
        assert!(matches!(
            operation.operands[0].kind.as_ref(),
            Some(proto::value::Kind::RuleKey(value)) if value == expected
        ));
    }
}

#[test]
fn chosen_x_counter_mana_value_remains_typed() {
    let input = parse_input(CHOSEN_X_COUNTER, "chosen-x-counter.mtg").expect("chosen-X counter");
    let Some(proto::local_definition::Kind::Card(counter)) = &input.definitions[1].kind else {
        panic!("counter card")
    };
    let operation = &counter.abilities[0].operations[0];
    assert_eq!(operation.operation_key, "counter_target_spell");
    assert!(matches!(
        operation.operands[0].kind.as_ref(),
        Some(proto::value::Kind::RuleKey(value)) if value == "chosen_x"
    ));
}

#[test]
fn unblocked_damage_redirection_is_intrinsic_and_rejects_operands() {
    let input = parse_input(UNBLOCKED_DAMAGE_REDIRECTION, "redirection.mtg").expect("redirection");
    let definition = input
        .definitions
        .iter()
        .find(|definition| definition.alias == "bodyguard")
        .unwrap();
    let Some(proto::local_definition::Kind::Card(card)) = &definition.kind else {
        panic!("bodyguard card")
    };
    let operation = &card.abilities[0].operations[0];
    assert_eq!(
        operation.operation_key,
        "static_redirect_unblocked_combat_damage_to_self"
    );
    assert!(operation.operands.is_empty());

    let invalid = UNBLOCKED_DAMAGE_REDIRECTION.replace(
        "redirect_unblocked_combat_damage_to_self;",
        "redirect_unblocked_combat_damage_to_self target;",
    );
    assert_eq!(
        parse_input(&invalid, "redirection-operands.mtg")
            .expect_err("extra operand")
            .kind(),
        ComplianceErrorKind::Invalid
    );
}

#[test]
fn upkeep_attached_controller_damage_preserves_amount() {
    crate::restraint_packet_tests::attached_exile_keeps_original_incarnation_and_survives_source_sacrifice();
    let input = parse_input(UPKEEP_ATTACHED_DAMAGE, "upkeep-trigger.mtg").expect("parse");
    let Some(proto::local_definition::Kind::Card(card)) = &input.definitions[0].kind else {
        panic!("upkeep trigger card")
    };
    let operation = &card.abilities[1].operations[0];
    assert_eq!(operation.operation_key, "upkeep_attached_controller_damage");
    assert!(matches!(
        operation.operands[0].kind,
        Some(proto::value::Kind::Integer(1))
    ));
    crate::compile_local_definitions(&input.definitions).expect("typed operation compiles");

    let invalid = UPKEEP_ATTACHED_DAMAGE.replace(
        "attached_controller effect deal_damage 1",
        "attached_controller effect deal_damage 0",
    );
    assert_eq!(
        parse_input(&invalid, "upkeep-trigger-zero.mtg")
            .expect_err("zero damage")
            .kind(),
        ComplianceErrorKind::Invalid
    );
}

#[test]
fn earthbind_trigger_preserves_keyword_and_amount() {
    crate::virtuous_role_foundation_tests::assert_entry_attack();
    let input = parse_input(EARTHBIND_TRIGGER, "earthbind-trigger.mtg").expect("parse");
    let Some(proto::local_definition::Kind::Card(card)) = &input.definitions[0].kind else {
        panic!("Earthbind-style card")
    };
    let operation = &card.abilities[1].operations[0];
    assert_eq!(
        operation.operation_key,
        "source_enters_attached_keyword_damage_and_removal"
    );
    assert!(matches!(
        operation.operands[0].kind,
        Some(proto::value::Kind::Keyword(ref value)) if value == "flying"
    ));
    assert!(matches!(
        operation.operands[1].kind,
        Some(proto::value::Kind::Integer(2))
    ));
    crate::compile_local_definitions(&input.definitions).expect("typed operation compiles");
}

#[test]
fn spell_cast_optional_draw_preserves_type_and_count() {
    let input =
        parse_input(SPELL_CAST_OPTIONAL_DRAW, "spell-cast-optional-draw.mtg").expect("parse");
    let Some(proto::local_definition::Kind::Card(card)) = &input.definitions[0].kind else {
        panic!("spell-cast observer")
    };
    let operation = &card.abilities[0].operations[0];
    assert_eq!(operation.operation_key, "spell_cast_controller_may_draw");
    assert!(matches!(
        operation.operands[0].kind,
        Some(proto::value::Kind::CardType(ref value)) if value == "enchantment"
    ));
    assert!(matches!(
        operation.operands[1].kind,
        Some(proto::value::Kind::Integer(1))
    ));
    crate::compile_local_definitions(&input.definitions).expect("typed operation compiles");
}

#[test]
fn upkeep_active_player_damage_preserves_amount() {
    let input =
        parse_input(UPKEEP_ACTIVE_PLAYER_DAMAGE, "active-upkeep-trigger.mtg").expect("parse");
    let Some(proto::local_definition::Kind::Card(card)) = &input.definitions[0].kind else {
        panic!("upkeep trigger card")
    };
    let operation = &card.abilities[0].operations[0];
    assert_eq!(operation.operation_key, "upkeep_active_player_damage");
    assert!(matches!(
        operation.operands[0].kind,
        Some(proto::value::Kind::Integer(1))
    ));
    crate::compile_local_definitions(&input.definitions).expect("typed operation compiles");
}

#[test]
fn fixed_upkeep_payment_operations_preserve_cost_and_outcome() {
    for (source, operation_key, cost_offset, kind, amount) in [
        (
            UPKEEP_PAY_OR_SACRIFICE,
            "upkeep_controller_pay_or_sacrifice_source",
            0,
            proto::ManaKind::Blue,
            1,
        ),
        (
            UPKEEP_PAY_OR_DAMAGE,
            "upkeep_controller_pay_or_damage",
            1,
            proto::ManaKind::Green,
            4,
        ),
    ] {
        let input = parse_input(source, "fixed-upkeep-payment.mtg").expect("parse");
        let Some(proto::local_definition::Kind::Card(card)) = &input.definitions[0].kind else {
            panic!("upkeep payment card")
        };
        let operation = &card.abilities[0].operations[0];
        assert_eq!(operation.operation_key, operation_key);
        assert!(matches!(
            operation.operands[cost_offset].kind,
            Some(proto::value::Kind::ManaKind(actual)) if actual == kind as i32
        ));
        assert!(matches!(
            operation.operands[cost_offset + 1].kind,
            Some(proto::value::Kind::Integer(actual)) if actual == amount
        ));
        crate::compile_local_definitions(&input.definitions).expect("typed operation compiles");
    }
}

#[test]
fn draw_step_active_player_draw_preserves_count_and_source_condition() {
    let input = parse_input(DRAW_STEP_ACTIVE_PLAYER_DRAW, "draw-step-trigger.mtg").expect("parse");
    let Some(proto::local_definition::Kind::Card(card)) = &input.definitions[0].kind else {
        panic!("draw-step trigger card")
    };
    let operation = &card.abilities[0].operations[0];
    assert_eq!(operation.operation_key, "draw_step_active_player_draw");
    assert!(matches!(
        operation.operands[0].kind,
        Some(proto::value::Kind::Integer(1))
    ));
    assert!(matches!(
        operation.operands[1].kind,
        Some(proto::value::Kind::Boolean(true))
    ));
    crate::compile_local_definitions(&input.definitions).expect("typed operation compiles");
}

#[test]
fn mana_vault_trigger_operations_preserve_typed_cost_and_damage() {
    let upkeep = parse_input(UPKEEP_PAY_TO_UNTAP_SOURCE, "upkeep-source-untap.mtg")
        .expect("parse source untap");
    let Some(proto::local_definition::Kind::Card(card)) = &upkeep.definitions[0].kind else {
        panic!("upkeep source card")
    };
    let operation = &card.abilities[0].operations[0];
    assert_eq!(
        operation.operation_key,
        "upkeep_controller_may_pay_untap_source"
    );
    assert!(matches!(
        operation.operands.as_slice(),
        [
            proto::Value {
                kind: Some(proto::value::Kind::ManaKind(kind)),
            },
            proto::Value {
                kind: Some(proto::value::Kind::Integer(4)),
            }
        ] if *kind == proto::ManaKind::Generic as i32
    ));
    crate::compile_local_definitions(&upkeep.definitions).expect("source untap compiles");

    let draw = parse_input(DRAW_STEP_TAPPED_SOURCE_DAMAGE, "draw-step-damage.mtg")
        .expect("parse draw-step damage");
    let Some(proto::local_definition::Kind::Card(card)) = &draw.definitions[0].kind else {
        panic!("draw-step source card")
    };
    let operation = &card.abilities[0].operations[0];
    assert_eq!(
        operation.operation_key,
        "draw_step_source_controller_tapped_damage"
    );
    assert!(matches!(
        operation.operands[0].kind,
        Some(proto::value::Kind::Integer(1))
    ));
    crate::compile_local_definitions(&draw.definitions).expect("draw-step damage compiles");
}

#[test]
fn island_dependency_operations_preserve_typed_subtypes() {
    for (source, operation_key) in [
        (
            ATTACK_LAND_RESTRICTION,
            "static_attack_unless_defender_controls_basic_land",
        ),
        (
            STATE_SACRIFICE_TRIGGER,
            "state_no_controlled_subtype_sacrifice_source",
        ),
    ] {
        let input = parse_input(source, "island-dependency.mtg").expect("parse");
        let Some(proto::local_definition::Kind::Card(card)) = &input.definitions[0].kind else {
            panic!("Island-dependent card")
        };
        let operation = &card.abilities[0].operations[0];
        assert_eq!(operation.operation_key, operation_key);
        assert!(matches!(
            operation.operands[0].kind,
            Some(proto::value::Kind::Subtype(ref value)) if value == "island"
        ));
        crate::compile_local_definitions(&input.definitions).expect("typed operation compiles");
    }
}

#[test]
fn power_based_trample_operation_is_directly_typed_and_compiles() {
    let source = include_str!("testdata/typed-power-based-trample.mtg");
    let input = parse_input(source, "berserk.mtg").expect("parse Berserk");
    let Some(proto::local_definition::Kind::Card(card)) = &input.definitions[0].kind else {
        panic!("Berserk card")
    };
    let operation = &card.abilities[0].operations[0];
    assert_eq!(
        operation.operation_key,
        "power_based_trample_and_delayed_destroy_if_attacked"
    );
    assert!(operation.operands.is_empty());
    crate::compile_local_definitions(&input.definitions).expect("Berserk definition compiles");
}

#[test]
fn attack_declaration_preserves_explicit_band_members() {
    crate::virtuous_role_foundation_tests::assert_exemplar();
    let source = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases/foundation/03-combat/banding-propagates-and-assigns.mtg"
    ));
    let input = parse_input(source, "banding.mtg").expect("parse band declaration");
    let Some(proto::action::Kind::DeclareAttackers(action)) = input.actions[0].kind.as_ref() else {
        panic!("declare attackers action")
    };
    assert_eq!(action.attackers, ["flyer", "ground"]);
    assert_eq!(action.bands.len(), 1);
    assert_eq!(action.bands[0].attackers, ["flyer", "ground"]);
    assert!(action.hold);
    crate::compile_local_definitions(&input.definitions).expect("Banding definitions compile");
}

#[test]
fn activated_tap_preserves_boolean_and_target_types() {
    let input = parse_input(ACTIVATED_TAP, "activated-tap.mtg").expect("parse");
    let Some(proto::local_definition::Kind::Card(card)) = &input.definitions[0].kind else {
        panic!("card")
    };
    let operation = &card.abilities[0].operations[0];
    assert_eq!(operation.operation_key, "set_tapped");
    assert!(matches!(
        operation.operands[1].kind,
        Some(proto::value::Kind::Boolean(true))
    ));
    assert_eq!(operation.operands.len(), 5);

    let invalid = ACTIVATED_TAP.replace("target true card_types", "target tapped card_types");
    let error = parse_input(&invalid, "activated-tap-invalid.mtg").expect_err("boolean");
    assert_eq!(error.kind(), ComplianceErrorKind::Invalid);

    let destroy =
        parse_input(ACTIVATED_COLOR_DESTROY, "activated-destroy.mtg").expect("parse destroy");
    let Some(proto::local_definition::Kind::Card(card)) = &destroy.definitions[0].kind else {
        panic!("card")
    };
    let operation = &card.abilities[0].operations[0];
    assert_eq!(operation.operation_key, "destroy_target");
    assert_eq!(operation.operands.len(), 3);

    let counter =
        parse_input(ACTIVATED_COLOR_COUNTER, "activated-counter.mtg").expect("parse counter");
    let Some(proto::local_definition::Kind::Card(card)) = &counter.definitions[0].kind else {
        panic!("card")
    };
    let operation = &card.abilities[0].operations[0];
    assert_eq!(operation.operation_key, "counter_target_spell");
    assert_eq!(operation.operands.len(), 3);

    let invalid = ACTIVATED_COLOR_DESTROY.replace("permanent_color", "permanent_kind");
    let error =
        parse_input(&invalid, "activated-destroy-invalid.mtg").expect_err("unknown selector");
    assert_eq!(error.kind(), ComplianceErrorKind::Invalid);
}

#[test]
fn attached_untap_requires_exact_zero_cost_without_tapping_source() {
    crate::restraint_packet_tests::granted_abilities_use_creature_controller_and_end_with_aura();
    let input = parse_input(ATTACHED_UNTAP, "attached-untap.mtg").expect("parse");
    crate::compile_local_definitions(&input.definitions)
        .expect("zero-cost attached untap compiles");

    let paid = ATTACHED_UNTAP.replace("mana_cost = [];", "mana_cost = [generic 1];");
    let input = parse_input(&paid, "attached-untap-paid.mtg").expect("parse paid form");
    let error =
        crate::compile_local_definitions(&input.definitions).expect_err("paid form rejected");
    assert_eq!(error.kind(), ComplianceErrorKind::Invalid);

    let tapping = ATTACHED_UNTAP.replace(
        "mana_cost = [];",
        "mana_cost = [];\n        taps_source = true;",
    );
    let input = parse_input(&tapping, "attached-untap-tapping.mtg").expect("parse tap form");
    let error =
        crate::compile_local_definitions(&input.definitions).expect_err("tap form rejected");
    assert_eq!(error.kind(), ComplianceErrorKind::Invalid);
}

#[test]
fn activated_damage_rejects_missing_cost_and_unknown_recipient() {
    crate::restraint_packet_tests::activation_costs_are_required_and_blight_cannot_use_opponent_creature();
    let no_cost = ACTIVATED_DAMAGE.replace("taps_source = true", "taps_source = false");
    let input = parse_input(&no_cost, "activated-no-cost.mtg").expect("typed parse");
    let error = crate::compile_local_definitions(&input.definitions).expect_err("missing cost");
    assert_eq!(error.kind(), ComplianceErrorKind::Invalid);

    let unknown_recipient = ACTIVATED_DAMAGE.replace(
        "activated deal_damage target 2",
        "activated deal_damage opponent 2",
    );
    let error =
        parse_input(&unknown_recipient, "activated-recipient.mtg").expect_err("unknown recipient");
    assert_eq!(error.kind(), ComplianceErrorKind::Invalid);

    let duplicate_tap = ACTIVATED_DAMAGE.replace(
        "taps_source = true;",
        "taps_source = false; taps_source = true;",
    );
    let error = parse_input(&duplicate_tap, "activated-duplicate-tap.mtg")
        .expect_err("duplicate tap field");
    assert_eq!(error.kind(), ComplianceErrorKind::Invalid);
}

#[test]
fn variable_decision_action_preserves_nonnegative_x_and_y() {
    let source = r#"
compliance = 3;
id = "test.variable_decision";
case = "variable decision";
rules = "mcr-2026-08-07";
oracle = "oracle-2026-08-22";
defaults = isolated_action_v3;
definitions {
  card @bear {
    name = "Variable Decision Bear";
    types = [creature];
    power = 2;
    toughness = 2;
  }
}
state {}
actions { B variables x = 3; }
"#;
    let parsed = parse_input(source, "variable-decision.mtg").expect("typed variable action");
    let Some(proto::action::Kind::ChooseVariables(action)) = &parsed.actions[0].kind else {
        panic!("variable action")
    };
    assert_eq!(action.variables[0].variable, "x");
    assert_eq!(action.variables[0].value, 3);

    let chosen_y = source.replace("x = 3", "y = 2");
    let parsed = parse_input(&chosen_y, "variable-decision-y.mtg").expect("typed Y action");
    let Some(proto::action::Kind::ChooseVariables(action)) = &parsed.actions[0].kind else {
        panic!("variable action")
    };
    assert_eq!(action.variables[0].variable, "y");
    assert_eq!(action.variables[0].value, 2);

    let negative = source.replace("x = 3", "x = -1");
    assert!(parse_input(&negative, "negative-variable.mtg").is_err());

    let unknown = source.replace("x = 3", "z = 1");
    assert!(parse_input(&unknown, "unknown-variable.mtg").is_err());
}

#[test]
fn repeatable_prevention_preserves_typed_operation_and_special_actions() {
    let input = parse_input(REPEATABLE_PREVENTION, "repeatable-prevention.mtg")
        .expect("repeatable prevention fixture");
    let Some(proto::local_definition::Kind::Card(card)) = input.definitions[0].kind.as_ref() else {
        panic!("local card");
    };
    assert_eq!(
        card.abilities[0].operations[0].operation_key,
        "targeted_prevention_with_repeatable_payment"
    );
    assert!(matches!(
        input.actions[1].kind,
        Some(proto::action::Kind::TakeSpecialAction(_))
    ));
    crate::compile_local_definitions(&input.definitions).expect("typed local prevention");
}

#[test]
fn malformed_typed_local_operation_fails_closed() {
    let source = r#"
compliance = 3;
id = "test.bad_local_operation";
case = "bad local operation";
rules = "mcr-2026-08-07";
oracle = "oracle-2026-08-22";
defaults = isolated_action_v3;
definitions {
  card @bad {
    name = "Bad Operation";
    types = [instant];
    abilities { spell interpret_oracle_text; }
  }
}
state {}
actions {}
"#;

    let error = parse_input(source, "bad-operation.mtg").expect_err("unknown operation");
    assert!(
        error
            .to_string()
            .contains("unsupported local ability definition")
    );

    let qualifier = source.replace(
        "spell interpret_oracle_text",
        "spell pump_until_end_of_turn 2 2 target attacking_creature",
    );
    let error = parse_input(&qualifier, "bad-qualifier.mtg").expect_err("unknown qualifier");
    assert!(
        error
            .to_string()
            .contains("pump qualifier must be target blocking_creature")
    );

    let draw = source.replace("spell interpret_oracle_text", "spell draw_cards 0");
    let error = parse_input(&draw, "bad-draw.mtg").expect_err("zero draw count");
    assert_eq!(error.kind(), ComplianceErrorKind::Invalid);

    let damage = source.replace(
        "spell interpret_oracle_text",
        "spell deal_damage target 3 opponent 2",
    );
    let error = parse_input(&damage, "bad-damage.mtg").expect_err("unknown damage recipient");
    assert_eq!(error.kind(), ComplianceErrorKind::Invalid);

    let scheduled_source_destruction = source.replace(
        "spell interpret_oracle_text",
        "activated deal_damage_and_destroy_source_next_end_step target 0 { mana_cost = []; }",
    );
    let error = parse_input(
        &scheduled_source_destruction,
        "bad-scheduled-source-destruction.mtg",
    )
    .expect_err("zero scheduled damage amount");
    assert_eq!(error.kind(), ComplianceErrorKind::Invalid);

    let extra_turn = source.replace(
        "spell interpret_oracle_text",
        "spell grant_extra_turn opponent",
    );
    let error =
        parse_input(&extra_turn, "bad-extra-turn.mtg").expect_err("unknown extra-turn recipient");
    assert_eq!(error.kind(), ComplianceErrorKind::Invalid);

    let static_selector = source.replace(
        "spell interpret_oracle_text",
        "static modify_power_toughness 1 1 where creature owner source_owner",
    );
    let error =
        parse_input(&static_selector, "bad-static.mtg").expect_err("unknown static selector");
    assert_eq!(error.kind(), ComplianceErrorKind::Invalid);

    let mana = source.replace("spell interpret_oracle_text", "mana add colorless 0");
    let error = parse_input(&mana, "bad-mana.mtg").expect_err("zero mana amount");
    assert_eq!(error.kind(), ComplianceErrorKind::Invalid);

    let any_color = source.replace("spell interpret_oracle_text", "mana add any_color 0");
    let error = parse_input(&any_color, "bad-any-color.mtg").expect_err("zero mana amount");
    assert_eq!(error.kind(), ComplianceErrorKind::Invalid);

    let mana_spell = source.replace("spell interpret_oracle_text", "spell add_mana black 0");
    let error = parse_input(&mana_spell, "bad-mana-spell.mtg").expect_err("zero spell mana");
    assert_eq!(error.kind(), ComplianceErrorKind::Invalid);

    let mass_land_tap = source.replace(
        "spell interpret_oracle_text",
        "spell tap_all_lands_and_empty_mana target player extra",
    );
    let error = parse_input(&mass_land_tap, "bad-mass-land-tap.mtg")
        .expect_err("extra mass land-tap operand");
    assert_eq!(error.kind(), ComplianceErrorKind::Invalid);

    let library_search = source.replace(
        "spell interpret_oracle_text",
        "spell search_controller_library_to_hand extra",
    );
    let error = parse_input(&library_search, "bad-library-search.mtg")
        .expect_err("extra library-search operand");
    assert_eq!(error.kind(), ComplianceErrorKind::Invalid);

    let turn_damage_transfer = source.replace(
        "spell interpret_oracle_text",
        "spell gain_life_then_damage_controller_creature_equal_to_controller_damage_this_turn extra",
    );
    let error = parse_input(&turn_damage_transfer, "bad-turn-damage-transfer.mtg")
        .expect_err("extra turn-damage-transfer operand");
    assert_eq!(error.kind(), ComplianceErrorKind::Invalid);

    let filtered_turn_damage = source.replace(
        "spell interpret_oracle_text",
        "spell gain_life damage_this_turn_by artifact times 0",
    );
    let error = parse_input(&filtered_turn_damage, "bad-filtered-turn-damage.mtg")
        .expect_err("nonpositive filtered turn-damage multiplier");
    assert_eq!(error.kind(), ComplianceErrorKind::Invalid);

    let triggered_mana = source.replace(
        "spell interpret_oracle_text",
        "trigger attached_land_tapped_for_mana effect add_mana activating_player green 0",
    );
    let error =
        parse_input(&triggered_mana, "bad-triggered-mana.mtg").expect_err("zero triggered mana");
    assert_eq!(error.kind(), ComplianceErrorKind::Invalid);

    let produced_kind_mana = source.replace(
        "spell interpret_oracle_text",
        "trigger land_tapped_for_mana effect add_mana activating_player produced_kind 0",
    );
    let error = parse_input(&produced_kind_mana, "bad-produced-kind-mana.mtg")
        .expect_err("zero produced-kind mana");
    assert_eq!(error.kind(), ComplianceErrorKind::Invalid);

    let subtype_mana = source.replace(
        "spell interpret_oracle_text",
        "trigger land_subtype_tapped_for_mana mountain effect add_mana activating_player red 0",
    );
    let error = parse_input(&subtype_mana, "bad-subtype-mana.mtg").expect_err("zero subtype mana");
    assert_eq!(error.kind(), ComplianceErrorKind::Invalid);

    let keyword = source.replace(
        "spell interpret_oracle_text",
        "spell grant_keyword_until_end_of_turn trample target creature",
    );
    let error =
        parse_input(&keyword, "bad-keyword-grant.mtg").expect_err("unsupported temporary keyword");
    assert_eq!(error.kind(), ComplianceErrorKind::Invalid);

    let activated_keyword = source.replace(
        "spell interpret_oracle_text",
        "activated self_grant_keyword_until_end_of_turn trample",
    );
    let error = parse_input(&activated_keyword, "bad-activated-keyword.mtg")
        .expect_err("unsupported activated keyword");
    assert_eq!(error.kind(), ComplianceErrorKind::Invalid);

    let subtype = source.replace("spell interpret_oracle_text", "spell destroy_all subtype");
    let error = parse_input(&subtype, "bad-subtype.mtg").expect_err("missing subtype");
    assert_eq!(error.kind(), ComplianceErrorKind::Invalid);

    let movement = source.replace(
        "spell interpret_oracle_text",
        "spell move_target owner_hand card_type",
    );
    let error = parse_input(&movement, "bad-movement.mtg").expect_err("missing card type");
    assert_eq!(error.kind(), ComplianceErrorKind::Invalid);

    let graveyard_movement = source.replace(
        "spell interpret_oracle_text",
        "spell move_target owner_hand from your graveyard",
    );
    let error = parse_input(&graveyard_movement, "bad-graveyard-movement.mtg")
        .expect_err("missing graveyard selector");
    assert_eq!(error.kind(), ComplianceErrorKind::Invalid);

    let unsupported_destination = source.replace(
        "spell interpret_oracle_text",
        "spell move_target command from your graveyard card_type creature",
    );
    let parsed = parse_input(&unsupported_destination, "unsupported-destination.mtg")
        .expect("the grammar preserves typed destination tokens");
    let error = crate::compile_local_definitions(&parsed.definitions)
        .expect_err("semantic decoding rejects unknown move destinations");
    assert_eq!(error.kind(), ComplianceErrorKind::Unsupported);
}

#[path = "parse_mass_damage_assertions.rs"]
mod mass_damage_assertions;

fn template_morph_form_preserves_the_existing_definition() {
    let source = include_str!("testdata/morph-blue-turn-up-original.mtg");
    let original = crate::parse_input(source, "morph.mtg").unwrap();
    let replacement = source.replace(
        "morph [colored blue 1];",
        "activated morph { mana_cost = [colored blue 1]; }",
    );
    let changed = crate::parse_input(&replacement, "morph.mtg").unwrap();
    assert_eq!(original.definitions, changed.definitions);
    for invalid in [
        "activated morph;",
        "activated morph { mana_cost = [colored blue 1]; taps_source = true; }",
        "activated morph { other = [colored blue 1]; }",
    ] {
        let replacement = source.replace("morph [colored blue 1];", invalid);
        assert!(crate::parse_input(&replacement, "morph.mtg").is_err());
    }
}

#[test]
fn typed_mill_activation_preserves_target_and_count() {
    let source = include_str!("testdata/activated-mill-typed-original.mtg");
    let input = parse_input(source, "typed-mill.mtg").expect("parse typed mill");
    let Some(proto::local_definition::Kind::Card(card)) = &input.definitions[0].kind else {
        panic!("typed mill source");
    };
    assert_eq!(
        card.abilities[0].operations[0].operation_key,
        "mill_target_player"
    );
    crate::compile_local_definitions(&input.definitions).expect("typed mill compiles");
}

#[test]
fn typed_land_entry_life_trigger_preserves_operation() {
    let source = include_str!("testdata/landfall-typed-original.mtg");
    let input = parse_input(source, "typed-landfall.mtg").expect("parse typed landfall");
    let Some(proto::local_definition::Kind::Card(card)) = &input.definitions[0].kind else {
        panic!("typed landfall source");
    };
    assert_eq!(
        card.abilities[0].operations[0].operation_key,
        "zone_change_trigger"
    );
    crate::compile_local_definitions(&input.definitions).expect("typed landfall compiles");
}

#[test]
fn typed_upkeep_turn_start_land_snapshot_preserves_operation() {
    let source = include_str!("testdata/upkeep-land-snapshot-typed-original.mtg");
    let input = parse_input(source, "typed-upkeep-land-snapshot.mtg").expect("parse typed upkeep");
    let Some(proto::local_definition::Kind::Card(card)) = &input.definitions[0].kind else {
        panic!("typed upkeep source");
    };
    assert_eq!(
        card.abilities[0].operations[0].operation_key,
        "upkeep_active_player_damage_equal_to_turn_start_untapped_lands"
    );
    crate::compile_local_definitions(&input.definitions).expect("typed upkeep compiles");
}

#[test]
fn typed_upkeep_basic_land_damage_preserves_operation() {
    let source = include_str!("testdata/upkeep-basic-land-typed-original.mtg");
    let input = parse_input(source, "typed-upkeep-basic-land.mtg").expect("parse typed upkeep");
    let Some(proto::local_definition::Kind::Card(card)) = &input.definitions[0].kind else {
        panic!("typed upkeep source");
    };
    assert_eq!(
        card.abilities[0].operations[0].operation_key,
        "upkeep_active_player_damage_equal_to_controlled_basic_land"
    );
    crate::compile_local_definitions(&input.definitions).expect("typed upkeep compiles");
}
