use super::{
    ComplianceError, Statement, ability_definition, assignment, boolean, card_type_value, children,
    color, color_value, integer_value, invalid_at, keyword_value, operation,
    parse_activated_counter, parse_activated_damage, parse_activated_destroy,
    parse_activated_set_tapped, parse_activation_source_disposition, parse_destroy,
    parse_mana_cost, proto, rule_key_value, single_word, subtype_value, token, token_integer,
    token_word,
};

type ParseResult = Result<proto::AbilityDefinition, ComplianceError>;
const SELF_PUMP_KEYWORD_CHOICE: &str = "self_pump_and_keyword_choice_until_end_of_turn";
#[path = "abilities_activated_typecycling.rs"]
mod typecycling;

pub(super) fn parse(ability: &Statement, ordinal: usize) -> ParseResult {
    if token_word(ability.head.get(1)) == Some("create_token") && ability.head.len() == 2 {
        return token::parse_activated(ability, ordinal);
    }
    if let Some(definition) = super::scavenging::parse_activated(ability, ordinal)? {
        return Ok(definition);
    }
    parse_activation_fields(
        ability,
        ability_definition(
            format!("activated_{ordinal}"),
            proto::AbilityKind::Activated,
            Vec::new(),
            vec![parse_operation(ability)?],
        ),
    )
}

fn parse_operation(ability: &Statement) -> Result<proto::TypedOperation, ComplianceError> {
    Ok(match token_word(ability.head.get(1)) {
        Some("equip") => parse_equip(ability)?,
        Some("turn_source_face_up") if ability.head.len() == 2 => {
            operation("turn_source_face_up", Vec::new())
        }
        Some("deal_damage") => parse_activated_damage(ability)?,
        Some("deal_damage_and_destroy_source_next_end_step") => {
            parse_damage_and_destroy_source(ability)?
        }
        Some("deal_damage_each") => super::parse_mass_damage(ability)?,
        Some("deal_damage_each_opponent") if ability.head.len() == 3 => operation(
            "deal_damage_each_opponent",
            vec![super::scalar_value(ability, 2, "opponent damage amount")?],
        ),
        Some("set_tapped") => parse_activated_set_tapped(ability)?,
        Some("tap_and_restrict_untap_step") => parse_tap_and_restrict_untap_step(ability)?,
        Some("set_base_power_toughness") => parse_base_power_toughness(ability)?,
        Some("set_base_power") => parse_base_power(ability)?,
        Some("untap_and_prevent_combat_damage") => parse_untap_and_prevent_combat_damage(ability)?,
        Some("destroy_target") => parse_activated_destroy(ability)?,
        Some("destroy_all") => parse_destroy(ability, "destroy_all")?,
        Some("counter_target_spell") => parse_activated_counter(ability)?,
        Some("look_at_hand") => parse_look_at_hand(ability)?,
        Some("grant_keyword_and_destroy_next_end_step") => parse_delayed_keyword(ability)?,
        Some("grant_keyword_and_destroy_source_when_target_dies") => {
            parse_target_death_source_destroy(ability)?
        }
        Some("chosen_discard")
            if ability.head.len() == 5
                && token_word(ability.head.get(2)) == Some("target")
                && token_word(ability.head.get(3)) == Some("player")
                && token_word(ability.head.get(4)) == Some("controller_turn") =>
        {
            operation(
                "chosen_discard",
                vec![
                    rule_key_value("target"),
                    rule_key_value("player"),
                    rule_key_value("controller_turn"),
                ],
            )
        }
        Some("put_counter_set_basic_land_type")
            if ability.head.len() == 7
                && token_word(ability.head.get(2)) == Some("target")
                && token_word(ability.head.get(3)) == Some("land")
                && token_word(ability.head.get(4)) == Some("mire")
                && token_word(ability.head.get(5)) == Some("swamp")
                && token_word(ability.head.get(6)) == Some("controller_upkeep") =>
        {
            operation(
                "put_counter_set_basic_land_type",
                vec![
                    rule_key_value("target"),
                    rule_key_value("land"),
                    rule_key_value("mire"),
                    subtype_value("swamp".to_owned()),
                    rule_key_value("controller_upkeep"),
                ],
            )
        }
        Some("set_basic_land_type_until_source_leaves") => super::gaea::parse_activated(ability)?,
        Some("put_source_counters_up_to_x" | "put_source_counters") => {
            super::clockwork::parse_activated(ability).ok_or_else(|| {
                invalid_at(&ability.span, "invalid bounded source-counter ability")
            })?
        }
        Some("draw_cards") => parse_draw_cards(ability)?,
        Some("scry") => super::scry::parse(ability)?,
        Some("cycling") if ability.head.len() == 2 => operation("cycling", vec![]),
        Some("unearth") if ability.head.len() == 2 => operation("unearth", vec![]),
        Some("surveil") => super::surveil::parse(ability)?,
        Some("mill_target_player") => parse_target_mill(ability)?,
        Some("typecycling") => typecycling::parse(ability)?,
        Some("draw_then_discard_chosen") if ability.head.len() == 4 => {
            parse_draw_then_discard_chosen(ability)?
        }
        Some("deal_damage_to_target_and_opponent_chosen_target") if ability.head.len() == 3 => {
            let amount = token_integer(ability.head.get(2))
                .filter(|amount| *amount > 0)
                .ok_or_else(|| invalid_at(&ability.span, "damage amount must be positive"))?;
            operation(
                "deal_damage_to_target_and_opponent_chosen_target",
                vec![integer_value(amount)],
            )
        }
        Some("prevent_damage") => parse_fixed_prevention(ability)?,
        Some("prevent_damage_and_return_source_next_end_step") => {
            parse_scheduled_source_return_prevention(ability)?
        }
        value if is_chosen_source_prevention(value) => chosen_source_prevention(ability)?,
        Some("self_pump_until_end_of_turn") => parse_self_pump(ability)?,
        Some(
            operation_key @ ("target_pump_until_end_of_turn" | "target_pump_while_source_tapped"),
        ) => parse_target_pump(ability, operation_key)?,
        Some("gain_control") => parse_gain_control(ability)?,
        Some(SELF_PUMP_KEYWORD_CHOICE) => parse_self_pump_keyword_choice(ability)?,
        Some("self_pump_with_delayed_sacrifice") => parse_threshold_self_pump(ability)?,
        Some("attached_pump_until_end_of_turn") if ability.head.len() == 4 => {
            let power = token_integer(ability.head.get(2)).ok_or_else(|| {
                invalid_at(&ability.span, "attached-pump power must be an integer")
            })?;
            let toughness = token_integer(ability.head.get(3)).ok_or_else(|| {
                invalid_at(&ability.span, "attached-pump toughness must be an integer")
            })?;
            operation(
                "attached_pump_until_end_of_turn",
                vec![integer_value(power), integer_value(toughness)],
            )
        }
        Some("self_grant_keyword_until_end_of_turn")
            if ability.head.len() == 3 && token_word(ability.head.get(2)) == Some("flying") =>
        {
            operation(
                "self_grant_keyword_until_end_of_turn",
                vec![rule_key_value("flying")],
            )
        }
        Some("grant_keyword_until_end_of_turn")
            if ability.head.len() == 5
                && token_word(ability.head.get(2)) == Some("banding")
                && token_word(ability.head.get(3)) == Some("target")
                && token_word(ability.head.get(4)) == Some("creature") =>
        {
            operation(
                "grant_keyword_until_end_of_turn",
                vec![
                    rule_key_value("banding"),
                    rule_key_value("target"),
                    card_type_value("creature".to_owned()),
                ],
            )
        }
        Some("cant_be_blocked_until_end_of_turn")
            if ability.head.len() == 6
                && token_word(ability.head.get(2)) == Some("target")
                && token_word(ability.head.get(3)) == Some("creature")
                && token_word(ability.head.get(4)) == Some("power_at_most") =>
        {
            let maximum = token_integer(ability.head.get(5))
                .filter(|maximum| *maximum >= 0)
                .ok_or_else(|| {
                    invalid_at(
                        &ability.span,
                        "unblockable target power maximum must be nonnegative",
                    )
                })?;
            operation(
                "cant_be_blocked_until_end_of_turn",
                vec![
                    rule_key_value("target"),
                    card_type_value("creature".to_owned()),
                    rule_key_value("power_at_most"),
                    integer_value(maximum),
                ],
            )
        }
        Some("cant_be_regenerated_until_end_of_turn")
            if ability.head.len() == 4
                && token_word(ability.head.get(2)) == Some("target")
                && token_word(ability.head.get(3)) == Some("creature") =>
        {
            operation(
                "cant_be_regenerated_until_end_of_turn",
                vec![
                    rule_key_value("target"),
                    card_type_value("creature".to_owned()),
                ],
            )
        }
        Some("change_characteristics") => parse_animation(ability)?,
        Some("self_regenerate") if ability.head.len() == 2 => {
            operation("self_regenerate", Vec::new())
        }
        Some("attached_regenerate") if ability.head.len() == 2 => {
            operation("attached_regenerate", Vec::new())
        }
        Some("equip_target_creature") if ability.head.len() == 2 => operation("equip", Vec::new()),
        Some("move_owned_region_then_shuffle") => parse_move_owned_region_then_shuffle(ability)?,
        _ => {
            return Err(invalid_at(
                &ability.span,
                "unsupported local activated ability definition",
            ));
        }
    })
}

fn parse_target_mill(ability: &Statement) -> Result<proto::TypedOperation, ComplianceError> {
    if ability.head.len() != 3 {
        return Err(invalid_at(&ability.span, "targeted mill requires a count"));
    }
    let count = token_integer(ability.head.get(2))
        .and_then(|value| u16::try_from(value).ok())
        .filter(|count| *count > 0)
        .ok_or_else(|| invalid_at(&ability.span, "mill count must be positive"))?;
    Ok(operation(
        "mill_target_player",
        vec![integer_value(i64::from(count))],
    ))
}

fn parse_draw_then_discard_chosen(
    ability: &Statement,
) -> Result<proto::TypedOperation, ComplianceError> {
    let draw = token_integer(ability.head.get(2))
        .filter(|count| *count > 0)
        .ok_or_else(|| invalid_at(&ability.span, "draw count must be positive"))?;
    let discard = token_integer(ability.head.get(3))
        .filter(|count| *count > 0)
        .ok_or_else(|| invalid_at(&ability.span, "discard count must be positive"))?;
    Ok(operation(
        "draw_then_discard_chosen",
        vec![integer_value(draw), integer_value(discard)],
    ))
}

fn parse_equip(ability: &Statement) -> Result<proto::TypedOperation, ComplianceError> {
    if ability.head.len() != 4
        || token_word(ability.head.get(2)) != Some("target")
        || token_word(ability.head.get(3)) != Some("creature")
    {
        return Err(invalid_at(
            &ability.span,
            "equip requires one creature target",
        ));
    }
    Ok(operation("equip", Vec::new()))
}

fn parse_move_owned_region_then_shuffle(
    ability: &Statement,
) -> Result<proto::TypedOperation, ComplianceError> {
    if ability.head.len() != 4
        || token_word(ability.head.get(2)) != Some("graveyard")
        || token_word(ability.head.get(3)) != Some("library")
    {
        return Err(invalid_at(
            &ability.span,
            "owned-region movement requires graveyard and library",
        ));
    }
    Ok(operation(
        "move_owned_region_then_shuffle",
        vec![rule_key_value("graveyard"), rule_key_value("library")],
    ))
}

fn parse_tap_and_restrict_untap_step(
    ability: &Statement,
) -> Result<proto::TypedOperation, ComplianceError> {
    let head = &ability.head;
    if head.len() < 9
        || token_word(head.get(2)) != Some("target")
        || token_word(head.get(3)) != Some("card_types")
        || token_word(head.get(head.len() - 2)) != Some("duration")
        || token_word(head.last()) != Some("while_source_tapped")
    {
        return Err(invalid_at(
            &ability.span,
            "untap-step restriction requires target card types and a source-tapped duration",
        ));
    }
    let card_types = super::word_list(&head[4..head.len() - 2], ability)?;
    if card_types.is_empty() {
        return Err(invalid_at(
            &ability.span,
            "untap-step restriction requires at least one target card type",
        ));
    }
    let mut operands = vec![rule_key_value("target")];
    operands.extend(card_types.into_iter().map(card_type_value));
    operands.extend([
        rule_key_value("duration"),
        rule_key_value("while_source_tapped"),
    ]);
    Ok(operation("tap_and_restrict_untap_step", operands))
}

fn parse_gain_control(ability: &Statement) -> Result<proto::TypedOperation, ComplianceError> {
    let words = ability
        .head
        .iter()
        .skip(2)
        .map(|token| {
            token_word(Some(token)).ok_or_else(|| {
                invalid_at(
                    &ability.span,
                    "gain-control target and duration conditions must be words",
                )
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    if words.first().copied() != Some("target") {
        return Err(invalid_at(
            &ability.span,
            "gain-control ability requires target",
        ));
    }
    let Some(duration_index) = words.iter().position(|word| *word == "duration_all") else {
        return Err(invalid_at(
            &ability.span,
            "gain-control ability requires duration_all",
        ));
    };
    let target = &words[1..duration_index];
    if !matches!(
        target,
        ["artifact" | "creature"] | ["creature", "target_power_at_most_source_power"]
    ) {
        return Err(invalid_at(
            &ability.span,
            "unsupported gain-control target predicate",
        ));
    }
    let conditions = &words[duration_index + 1..];
    if conditions.is_empty()
        || conditions.iter().any(|condition| {
            !matches!(
                *condition,
                "source_is_tapped"
                    | "source_controlled_by_effect_controller"
                    | "affected_power_at_most_source_power"
            )
        })
    {
        return Err(invalid_at(
            &ability.span,
            "unsupported gain-control duration condition",
        ));
    }
    Ok(operation(
        "gain_control",
        words[1..].iter().map(|word| rule_key_value(word)).collect(),
    ))
}

fn parse_target_pump(
    ability: &Statement,
    operation_key: &str,
) -> Result<proto::TypedOperation, ComplianceError> {
    if ability.head.len() != 6
        || token_word(ability.head.get(2)) != Some("creature")
        || token_word(ability.head.get(3)) != Some("target")
    {
        return Err(invalid_at(
            &ability.span,
            "target pump requires a creature target, power, and toughness",
        ));
    }
    let power = token_integer(ability.head.get(4))
        .ok_or_else(|| invalid_at(&ability.span, "target-pump power must be an integer"))?;
    let toughness = token_integer(ability.head.get(5))
        .ok_or_else(|| invalid_at(&ability.span, "target-pump toughness must be an integer"))?;
    Ok(operation(
        operation_key,
        vec![integer_value(power), integer_value(toughness)],
    ))
}

fn parse_self_pump(ability: &Statement) -> Result<proto::TypedOperation, ComplianceError> {
    if ability.head.len() != 4 {
        return Err(invalid_at(
            &ability.span,
            "self pump requires power and toughness",
        ));
    }
    let power = token_integer(ability.head.get(2))
        .ok_or_else(|| invalid_at(&ability.span, "self-pump power must be an integer"))?;
    let toughness = token_integer(ability.head.get(3))
        .ok_or_else(|| invalid_at(&ability.span, "self-pump toughness must be an integer"))?;
    Ok(operation(
        "self_pump_until_end_of_turn",
        vec![integer_value(power), integer_value(toughness)],
    ))
}

fn parse_self_pump_keyword_choice(
    ability: &Statement,
) -> Result<proto::TypedOperation, ComplianceError> {
    if ability.head.len() < 6 {
        return Err(invalid_at(
            &ability.span,
            "self-pump keyword choice requires power, toughness, and at least two keywords",
        ));
    }
    let power = token_integer(ability.head.get(2))
        .ok_or_else(|| invalid_at(&ability.span, "self-pump power must be an integer"))?;
    let toughness = token_integer(ability.head.get(3))
        .ok_or_else(|| invalid_at(&ability.span, "self-pump toughness must be an integer"))?;
    let mut operands = vec![integer_value(power), integer_value(toughness)];
    for value in &ability.head[4..] {
        let Some(keyword) = token_word(Some(value)).filter(|keyword| {
            matches!(*keyword, "banding" | "flying" | "first_strike" | "trample")
        }) else {
            return Err(invalid_at(
                &ability.span,
                "self-pump keyword choice uses an unsupported keyword",
            ));
        };
        operands.push(rule_key_value(keyword));
    }
    Ok(operation(SELF_PUMP_KEYWORD_CHOICE, operands))
}

fn parse_fixed_prevention(ability: &Statement) -> Result<proto::TypedOperation, ComplianceError> {
    if ability.head.len() != 4
        || !matches!(
            token_word(ability.head.get(2)),
            Some("ability_controller" | "source" | "target")
        )
    {
        return Err(invalid_at(
            &ability.span,
            "activated prevention requires a recipient and positive amount",
        ));
    }
    let recipient = token_word(ability.head.get(2)).expect("checked recipient");
    let amount = token_integer(ability.head.get(3))
        .filter(|amount| *amount > 0)
        .ok_or_else(|| {
            invalid_at(
                &ability.span,
                "activated prevention amount must be positive",
            )
        })?;
    Ok(operation(
        "prevent_damage",
        vec![rule_key_value(recipient), integer_value(amount)],
    ))
}

fn parse_scheduled_source_return_prevention(
    ability: &Statement,
) -> Result<proto::TypedOperation, ComplianceError> {
    if ability.head.len() != 5
        || token_word(ability.head.get(2)) != Some("target")
        || token_word(ability.head.get(3)) != Some("any")
    {
        return Err(invalid_at(
            &ability.span,
            "scheduled source return prevention requires target any and a positive amount",
        ));
    }
    let amount = token_integer(ability.head.get(4))
        .filter(|amount| *amount > 0)
        .ok_or_else(|| {
            invalid_at(
                &ability.span,
                "scheduled source return prevention amount must be positive",
            )
        })?;
    Ok(operation(
        "prevent_damage_and_return_source_next_end_step",
        vec![
            rule_key_value("target"),
            rule_key_value("any"),
            integer_value(amount),
        ],
    ))
}

fn parse_base_power_toughness(
    ability: &Statement,
) -> Result<proto::TypedOperation, ComplianceError> {
    if ability.head.len() != 7
        || token_word(ability.head.get(2)) != Some("target")
        || token_word(ability.head.get(3)) != Some("creature")
        || token_word(ability.head.get(4)) != Some("other_than_source")
    {
        return Err(invalid_at(
            &ability.span,
            "base power/toughness requires target creature other_than_source and two integers",
        ));
    }
    let power = token_integer(ability.head.get(5))
        .ok_or_else(|| invalid_at(&ability.span, "base power must be an integer"))?;
    let toughness = token_integer(ability.head.get(6))
        .ok_or_else(|| invalid_at(&ability.span, "base toughness must be an integer"))?;
    Ok(operation(
        "set_base_power_toughness",
        vec![
            rule_key_value("target"),
            card_type_value("creature".to_owned()),
            rule_key_value("other_than_source"),
            integer_value(power),
            integer_value(toughness),
        ],
    ))
}

fn parse_base_power(ability: &Statement) -> Result<proto::TypedOperation, ComplianceError> {
    let head = &ability.head;
    let operands = match head.as_slice() {
        [_, _, target, attacking, power]
            if token_word(Some(target)) == Some("target")
                && token_word(Some(attacking)) == Some("attacking_creature") =>
        {
            vec![
                rule_key_value("target"),
                rule_key_value("attacking_creature"),
                integer_value(
                    token_integer(Some(power)).ok_or_else(|| {
                        invalid_at(&ability.span, "base power must be an integer")
                    })?,
                ),
            ]
        }
        [_, _, target, creature, with_keyword, keyword, power]
            if token_word(Some(target)) == Some("target")
                && token_word(Some(creature)) == Some("creature")
                && matches!(
                    token_word(Some(with_keyword)),
                    Some("with_keyword" | "without_keyword")
                ) =>
        {
            let keyword_mode = match token_word(Some(with_keyword)) {
                Some("with_keyword") => "required_keyword",
                Some("without_keyword") => "excluded_keyword",
                _ => unreachable!("guarded keyword mode"),
            };
            vec![
                rule_key_value("target"),
                card_type_value("creature".to_owned()),
                rule_key_value(keyword_mode),
                keyword_value(
                    token_word(Some(keyword))
                        .ok_or_else(|| invalid_at(&ability.span, "target keyword is required"))?
                        .to_owned(),
                ),
                integer_value(
                    token_integer(Some(power)).ok_or_else(|| {
                        invalid_at(&ability.span, "base power must be an integer")
                    })?,
                ),
            ]
        }
        _ => {
            return Err(invalid_at(
                &ability.span,
                "base power requires target attacking_creature or target creature with_keyword <keyword> and one integer",
            ));
        }
    };
    Ok(operation("set_base_power", operands))
}

fn parse_untap_and_prevent_combat_damage(
    ability: &Statement,
) -> Result<proto::TypedOperation, ComplianceError> {
    if ability.head.len() != 4
        || token_word(ability.head.get(2)) != Some("target")
        || token_word(ability.head.get(3)) != Some("attacking_creature_you_control")
    {
        return Err(invalid_at(
            &ability.span,
            "combat prevention requires target attacking_creature_you_control",
        ));
    }
    Ok(operation(
        "untap_and_prevent_combat_damage",
        vec![
            rule_key_value("target"),
            rule_key_value("attacking_creature_you_control"),
        ],
    ))
}

fn parse_damage_and_destroy_source(
    ability: &Statement,
) -> Result<proto::TypedOperation, ComplianceError> {
    if ability.head.len() != 4 || token_word(ability.head.get(2)) != Some("target") {
        return Err(invalid_at(
            &ability.span,
            "scheduled source destruction requires target damage and a positive amount",
        ));
    }
    let amount = token_integer(ability.head.get(3))
        .filter(|amount| *amount > 0)
        .ok_or_else(|| invalid_at(&ability.span, "scheduled damage amount must be positive"))?;
    Ok(operation(
        "deal_damage_and_destroy_source_next_end_step",
        vec![rule_key_value("target"), integer_value(amount)],
    ))
}

fn parse_activation_fields(
    ability: &Statement,
    mut definition: proto::AbilityDefinition,
) -> ParseResult {
    let mut saw_taps_source = false;
    let mut saw_once_each_turn = false;
    let mut saw_sacrifices_source = false;
    let mut saw_source_disposition = false;
    let mut saw_additional_cost = false;
    for field in children(ability)? {
        if token_word(field.head.first()) == Some("schedule") {
            definition
                .scheduled_effects
                .push(super::schedule::parse(field)?);
            continue;
        }
        let (name, values) = assignment(field)?;
        match name {
            "timing" if definition.activation_timing.is_none() => {
                definition.activation_timing = Some(super::schedule::timing(values, field)?);
            }
            "mana_cost" if definition.activation_mana_cost.is_none() => {
                definition.activation_mana_cost = Some(parse_mana_cost(values, field)?);
            }
            "taps_source" if !saw_taps_source => {
                definition.taps_source = boolean(values, field)?;
                saw_taps_source = true;
            }
            "once_each_turn" if !saw_once_each_turn => {
                definition.once_each_turn = boolean(values, field)?;
                saw_once_each_turn = true;
            }
            "sacrifices_source" if !saw_sacrifices_source => {
                if saw_source_disposition {
                    return Err(invalid_at(
                        &field.span,
                        "use either sacrifices_source or source_disposition, not both",
                    ));
                }
                definition.sacrifices_source = boolean(values, field)?;
                saw_sacrifices_source = true;
            }
            "source_disposition" if !saw_source_disposition => {
                if saw_sacrifices_source {
                    return Err(invalid_at(
                        &field.span,
                        "use either sacrifices_source or source_disposition, not both",
                    ));
                }
                definition.source_disposition =
                    parse_activation_source_disposition(values, field)?.into();
                saw_source_disposition = true;
            }
            "additional_cost" if !saw_additional_cost => {
                if token_word(values.first()) == Some("tap_creatures_total_power") {
                    let [_, amount] = values else {
                        return Err(invalid_at(&field.span, "crew cost needs a power threshold"));
                    };
                    let threshold = token_integer(Some(amount)).ok_or_else(|| {
                        invalid_at(&field.span, "crew threshold must be an integer")
                    })?;
                    if !(1..=i64::from(u16::MAX)).contains(&threshold) {
                        return Err(invalid_at(&field.span, "crew threshold is out of range"));
                    }
                    definition.costs.push(proto::Cost {
                        kind: "tap_creatures_total_power".to_owned(),
                        value: Some(integer_value(threshold)),
                    });
                    saw_additional_cost = true;
                    continue;
                }
                let kind = single_word(values, field)?;
                let kind = match kind {
                    "discard_last_drawn" => "discard_last_card_drawn_this_turn",
                    "discard_random" => "discard_random_card",
                    "discard_chosen" => "discard_chosen_card",
                    _ => {
                        return Err(invalid_at(
                            &field.span,
                            "unsupported activated additional cost",
                        ));
                    }
                };
                definition.costs.push(proto::Cost {
                    kind: kind.to_owned(),
                    value: None,
                });
                saw_additional_cost = true;
            }
            "condition" => {
                let [value, comparison, operand] = values else {
                    return Err(invalid_at(
                        &field.span,
                        "activation condition requires a value, comparison, and integer operand",
                    ));
                };
                let value_key = token_word(Some(value)).ok_or_else(|| {
                    invalid_at(
                        &field.span,
                        "activation condition value must be an identifier",
                    )
                })?;
                let comparison_key = token_word(Some(comparison)).ok_or_else(|| {
                    invalid_at(
                        &field.span,
                        "activation condition comparison must be an identifier",
                    )
                })?;
                let operand = token_integer(Some(operand)).ok_or_else(|| {
                    invalid_at(
                        &field.span,
                        "activation condition operand must be an integer",
                    )
                })?;
                definition
                    .activation_conditions
                    .push(proto::ActivationCondition {
                        value_key: value_key.to_owned(),
                        comparison_key: comparison_key.to_owned(),
                        operand,
                    });
            }
            _ => {
                return Err(invalid_at(
                    &field.span,
                    "duplicate or unknown activated cost field",
                ));
            }
        }
    }
    if definition.activation_mana_cost.is_none() {
        return Err(invalid_at(
            &ability.span,
            "activated ability requires one mana_cost field",
        ));
    }
    Ok(definition)
}

fn parse_draw_cards(ability: &Statement) -> Result<proto::TypedOperation, ComplianceError> {
    if ability.head.len() != 4 || token_word(ability.head.get(2)) != Some("source_controller") {
        return Err(invalid_at(
            &ability.span,
            "activated draw requires a source controller and positive count",
        ));
    }
    let count = token_integer(ability.head.get(3))
        .filter(|count| *count > 0)
        .ok_or_else(|| invalid_at(&ability.span, "activated draw count must be positive"))?;
    Ok(operation(
        "draw_cards",
        vec![rule_key_value("source_controller"), integer_value(count)],
    ))
}

fn parse_threshold_self_pump(
    ability: &Statement,
) -> Result<proto::TypedOperation, ComplianceError> {
    if ability.head.len() != 6 || token_word(ability.head.get(4)) != Some("after_activations") {
        return Err(invalid_at(
            &ability.span,
            "threshold self-pump requires power, toughness, and an activation threshold",
        ));
    }
    let power = token_integer(ability.head.get(2)).ok_or_else(|| {
        invalid_at(
            &ability.span,
            "threshold self-pump power must be an integer",
        )
    })?;
    let toughness = token_integer(ability.head.get(3)).ok_or_else(|| {
        invalid_at(
            &ability.span,
            "threshold self-pump toughness must be an integer",
        )
    })?;
    let threshold = token_integer(ability.head.get(5))
        .filter(|value| *value > 0)
        .ok_or_else(|| invalid_at(&ability.span, "activation threshold must be positive"))?;
    Ok(operation(
        "self_pump_with_delayed_sacrifice",
        vec![
            integer_value(power),
            integer_value(toughness),
            integer_value(threshold),
        ],
    ))
}

fn is_chosen_source_prevention(value: Option<&str>) -> bool {
    matches!(
        value,
        Some(
            "prevent_next_damage_from_chosen_source"
                | "prevent_chosen_unblocked_combat_damage_to_controller"
                | "redirect_next_damage_from_chosen_source_to_controller"
                | "redirect_next_damage_from_source_to_owner"
        )
    )
}

fn chosen_source_redirection(
    ability: &Statement,
) -> Result<proto::TypedOperation, ComplianceError> {
    if ability.head.len() != 4
        || token_word(ability.head.get(2)) != Some("target")
        || token_word(ability.head.get(3)) != Some("creature")
    {
        return Err(invalid_at(
            &ability.span,
            "chosen-source redirection requires target creature",
        ));
    }
    Ok(operation(
        "redirect_next_damage_from_chosen_source_to_controller",
        vec![
            rule_key_value("target"),
            card_type_value("creature".to_owned()),
        ],
    ))
}

fn parse_animation(ability: &Statement) -> Result<proto::TypedOperation, ComplianceError> {
    let mut index = 2;
    let mut operands = Vec::new();
    let recipient = token_word(ability.head.get(index));
    match recipient {
        Some("source") => {
            operands.push(rule_key_value("source"));
            index += 1;
        }
        Some("target") => {
            operands.push(rule_key_value("target"));
            let required = token_word(ability.head.get(index + 1));
            let excluding = token_word(ability.head.get(index + 2));
            let excluded = token_word(ability.head.get(index + 3));
            if excluding != Some("excluding")
                || !matches!(
                    required,
                    Some("artifact" | "creature" | "enchantment" | "land")
                )
                || !matches!(
                    excluded,
                    Some("artifact" | "creature" | "enchantment" | "land")
                )
            {
                return Err(invalid_at(
                    &ability.span,
                    "target animation requires a permanent type and one excluded permanent type",
                ));
            }
            operands.push(card_type_value(
                required.expect("validated type").to_owned(),
            ));
            operands.push(rule_key_value("excluding"));
            operands.push(card_type_value(
                excluded.expect("validated type").to_owned(),
            ));
            index += 4;
        }
        _ => {
            return Err(invalid_at(
                &ability.span,
                "animation recipient must be source or target",
            ));
        }
    }

    if token_word(ability.head.get(index)) == Some("counter") {
        if token_word(ability.head.get(index + 1)) != Some("plus_one_plus_one") {
            return Err(invalid_at(
                &ability.span,
                "characteristic counter axis requires a registered counter kind",
            ));
        }
        let amount = token_integer(ability.head.get(index + 2))
            .filter(|amount| *amount > 0)
            .ok_or_else(|| invalid_at(&ability.span, "counter change must be positive"))?;
        operands.extend([
            rule_key_value("counter"),
            rule_key_value("plus_one_plus_one"),
            integer_value(amount),
        ]);
        index += 3;
    }

    if token_word(ability.head.get(index)) != Some("card_types") {
        return Err(invalid_at(
            &ability.span,
            "characteristic change requires an explicit card_types axis",
        ));
    }
    index += 1;
    let close = ability.head[index..]
        .iter()
        .position(|token| token_word(Some(token)) == Some("]"))
        .map(|offset| index + offset)
        .ok_or_else(|| invalid_at(&ability.span, "card_types list is not closed"))?;
    let card_types = super::word_list(&ability.head[index..=close], ability)?;
    if card_types.is_empty()
        || card_types.iter().any(|card_type| {
            !matches!(
                card_type.as_str(),
                "artifact" | "creature" | "enchantment" | "land"
            )
        })
    {
        return Err(invalid_at(
            &ability.span,
            "characteristic change requires supported card types",
        ));
    }
    operands.push(rule_key_value("card_types"));
    operands.extend(card_types.into_iter().map(card_type_value));
    index = close + 1;
    if token_word(ability.head.get(index)) == Some("subtype") {
        let subtype = token_word(ability.head.get(index + 1))
            .ok_or_else(|| invalid_at(&ability.span, "animation subtype must be a word"))?;
        operands.push(rule_key_value("subtype"));
        operands.push(subtype_value(subtype.to_owned()));
        index += 2;
    }
    let type_change = token_word(ability.head.get(index));
    if !matches!(type_change, Some("replace_types" | "retain_types")) {
        return Err(invalid_at(
            &ability.span,
            "animation must replace_types or retain_types",
        ));
    }
    operands.push(rule_key_value(type_change.expect("validated type change")));
    index += 1;

    if token_word(ability.head.get(index)) == Some("power_toughness") {
        operands.push(rule_key_value("power_toughness"));
        index += 1;
        match token_word(ability.head.get(index)) {
            Some("fixed") => {
                operands.push(rule_key_value("fixed"));
                let power = token_integer(ability.head.get(index + 1)).ok_or_else(|| {
                    invalid_at(&ability.span, "fixed base power must be an integer")
                })?;
                let toughness = token_integer(ability.head.get(index + 2)).ok_or_else(|| {
                    invalid_at(&ability.span, "fixed base toughness must be an integer")
                })?;
                operands.push(integer_value(power));
                operands.push(integer_value(toughness));
                index += 3;
            }
            Some("mana_value") => {
                operands.push(rule_key_value("mana_value"));
                index += 1;
            }
            _ => {
                return Err(invalid_at(
                    &ability.span,
                    "power_toughness must be fixed or mana_value",
                ));
            }
        }
    }

    if token_word(ability.head.get(index)) != Some("duration") {
        return Err(invalid_at(
            &ability.span,
            "characteristic change requires a duration",
        ));
    }
    let duration = token_word(ability.head.get(index + 1));
    if !matches!(
        duration,
        Some("end_of_turn" | "end_of_combat" | "next_upkeep" | "permanent")
    ) {
        return Err(invalid_at(
            &ability.span,
            "unsupported characteristic duration",
        ));
    }
    operands.push(rule_key_value("duration"));
    operands.push(rule_key_value(duration.expect("validated duration")));
    index += 2;
    if token_word(ability.head.get(index)) != Some("timing") {
        return Err(invalid_at(
            &ability.span,
            "animation requires activation timing",
        ));
    }
    let timing = token_word(ability.head.get(index + 1));
    if !matches!(timing, Some("any" | "combat")) || index + 2 != ability.head.len() {
        return Err(invalid_at(&ability.span, "unsupported animation timing"));
    }
    operands.push(rule_key_value(timing.expect("validated timing")));
    Ok(operation("change_characteristics", operands))
}

fn parse_look_at_hand(ability: &Statement) -> Result<proto::TypedOperation, ComplianceError> {
    if ability.head.len() != 4
        || token_word(ability.head.get(2)) != Some("target")
        || token_word(ability.head.get(3)) != Some("player")
    {
        return Err(invalid_at(
            &ability.span,
            "hand inspection requires target player",
        ));
    }
    Ok(operation(
        "look_at_hand",
        vec![rule_key_value("target"), rule_key_value("player")],
    ))
}

fn parse_delayed_keyword(ability: &Statement) -> Result<proto::TypedOperation, ComplianceError> {
    if ability.head.len() != 5
        || token_word(ability.head.get(2)) != Some("flying")
        || token_word(ability.head.get(3)) != Some("target")
        || token_word(ability.head.get(4))
            != Some("source_controller_creature_toughness_less_than_source_power")
    {
        return Err(invalid_at(
            &ability.span,
            "delayed keyword grant requires Flying and its source-relative creature target",
        ));
    }
    Ok(operation(
        "grant_keyword_and_destroy_next_end_step",
        vec![
            rule_key_value("flying"),
            rule_key_value("target"),
            rule_key_value("source_controller_creature_toughness_less_than_source_power"),
        ],
    ))
}

fn parse_target_death_source_destroy(
    ability: &Statement,
) -> Result<proto::TypedOperation, ComplianceError> {
    if ability.head.len() != 5
        || token_word(ability.head.get(2)) != Some("islandwalk")
        || token_word(ability.head.get(3)) != Some("target")
        || token_word(ability.head.get(4)) != Some("creature")
    {
        return Err(invalid_at(
            &ability.span,
            "target-death source destruction requires Islandwalk and a creature target",
        ));
    }
    Ok(operation(
        "grant_keyword_and_destroy_source_when_target_dies",
        vec![
            rule_key_value("islandwalk"),
            rule_key_value("target"),
            card_type_value("creature".to_owned()),
        ],
    ))
}

fn chosen_source_prevention(ability: &Statement) -> Result<proto::TypedOperation, ComplianceError> {
    if token_word(ability.head.get(1)) == Some("redirect_next_damage_from_source_to_owner") {
        let amount = token_integer(ability.head.get(2))
            .filter(|amount| *amount > 0)
            .ok_or_else(|| {
                invalid_at(&ability.span, "source redirection amount must be positive")
            })?;
        return Ok(operation(
            "redirect_next_damage_from_source_to_owner",
            vec![integer_value(amount)],
        ));
    }
    if token_word(ability.head.get(1))
        == Some("redirect_next_damage_from_chosen_source_to_controller")
    {
        return chosen_source_redirection(ability);
    }
    if token_word(ability.head.get(1))
        == Some("prevent_chosen_unblocked_combat_damage_to_controller")
    {
        return chosen_unblocked_combat_prevention(ability);
    }
    if ability.head.len() != 4 {
        return Err(invalid_at(
            &ability.span,
            "chosen-source prevention requires a filter kind and value",
        ));
    }
    if token_word(ability.head.get(2)) == Some("card_type") {
        let card_type = token_word(ability.head.get(3))
            .ok_or_else(|| invalid_at(&ability.span, "chosen-source card type must be one word"))?;
        return Ok(operation(
            "prevent_next_damage_from_chosen_source",
            vec![card_type_value(card_type.to_owned())],
        ));
    }
    if token_word(ability.head.get(2)) != Some("color") {
        return Err(invalid_at(
            &ability.span,
            "chosen-source prevention filter must be color or card_type",
        ));
    }
    Ok(operation(
        "prevent_next_damage_from_chosen_source",
        vec![color_value(color(
            token_word(ability.head.get(3)),
            ability,
        )?)],
    ))
}

fn chosen_unblocked_combat_prevention(
    ability: &Statement,
) -> Result<proto::TypedOperation, ComplianceError> {
    if ability.head.len() != 4 || token_word(ability.head.get(2)) != Some("except") {
        return Err(invalid_at(
            &ability.span,
            "chosen unblocked combat prevention requires except and an amount",
        ));
    }
    let amount = token_integer(ability.head.get(3))
        .filter(|amount| *amount >= 0)
        .ok_or_else(|| invalid_at(&ability.span, "unprevented damage must be nonnegative"))?;
    Ok(operation(
        "prevent_chosen_unblocked_combat_damage",
        vec![integer_value(amount)],
    ))
}
