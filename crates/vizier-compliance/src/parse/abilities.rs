use super::{
    ComplianceError, Statement, assignment, boolean, children, color, invalid_at, mana_kind,
    parse_activation_source_disposition, parse_mana_cost, proto, single_word, token_integer,
    token_word, word_list,
};
#[path = "abilities_activated.rs"]
mod activated;
#[path = "abilities_black_vise.rs"]
mod black_vise;
#[path = "abilities_clockwork.rs"]
mod clockwork;
#[path = "abilities_combat_static.rs"]
mod combat_static;
#[path = "abilities_copy.rs"]
mod copy;
#[path = "abilities_cumulative_upkeep.rs"]
mod cumulative_upkeep;
#[path = "abilities_delayed_draw.rs"]
mod delayed_draw;
#[path = "abilities_draw.rs"]
mod draw;
#[path = "abilities_enter_damage.rs"]
mod enter_damage;
#[path = "abilities_enters_pump_target.rs"]
mod enters_pump_target;
#[path = "abilities_extremal_destruction.rs"]
mod extremal_destruction;
#[path = "abilities_fastbond.rs"]
mod fastbond;
#[path = "abilities_fight.rs"]
mod fight;
#[path = "abilities_gaea.rs"]
mod gaea;
#[path = "abilities_hand_reset.rs"]
mod hand_reset;
#[path = "abilities_static.rs"]
mod intrinsic_static;
#[path = "abilities_keyword_trigger.rs"]
mod keyword_trigger;
#[path = "abilities_living_artifact.rs"]
mod living_artifact;
#[path = "abilities_mana.rs"]
mod mana;
#[path = "abilities_morph.rs"]
mod morph;
#[path = "abilities_move_target.rs"]
mod move_target;
#[path = "abilities_opponent_damage.rs"]
mod opponent_damage;
#[path = "abilities_ordered_zone_move.rs"]
mod ordered_zone_move;
#[path = "abilities_player_life.rs"]
mod player_life;
#[path = "abilities_resolution_object.rs"]
mod resolution_object;
#[path = "abilities_scavenging.rs"]
mod scavenging;
#[path = "abilities_schedule.rs"]
mod schedule;
#[path = "abilities_scry.rs"]
mod scry;
#[path = "abilities_source_death.rs"]
mod source_death;
mod source_entry;
#[path = "abilities_special_spell.rs"]
mod special_spell;
#[path = "abilities_state.rs"]
mod state;
#[path = "abilities_static_qualifiers.rs"]
mod static_qualifiers;
#[path = "abilities_stored_integer.rs"]
mod stored_integer;
#[path = "abilities_surveil.rs"]
mod surveil;
#[path = "abilities_tap_state.rs"]
mod tap_state;
#[path = "abilities_target_player.rs"]
mod target_player;
#[path = "abilities_token.rs"]
mod token;
#[path = "abilities_turn_damage.rs"]
mod turn_damage;
#[path = "abilities_values.rs"]
mod values;
pub(super) use values::{
    ability_definition, boolean_value, card_type_value, color_value, integer_value, keyword_value,
    mana_kind_value, operation, rule_key_value, subtype_value,
};

const LIBRARY_SEARCH: &str = "search_controller_library_to_hand";
type AbilityResult = Result<proto::AbilityDefinition, ComplianceError>;
pub(super) fn parse_abilities(
    statement: &Statement,
) -> Result<Vec<proto::AbilityDefinition>, ComplianceError> {
    children(statement)?
        .iter()
        .enumerate()
        .map(|(index, ability)| parse_ability(ability, index + 1))
        .collect()
}
fn parse_ability(ability: &Statement, ordinal: usize) -> AbilityResult {
    let head = &ability.head;
    if morph::matches(ability) {
        return morph::parse(ability, ordinal);
    }
    if token_word(head.first()) == Some("keyword") {
        let keyword = token_word(head.get(1))
            .ok_or_else(|| invalid_at(&ability.span, "keyword ability requires a keyword"))?;
        let mut definition = ability_definition(
            format!("keyword_{ordinal}"),
            proto::AbilityKind::Static,
            vec![keyword.to_owned()],
            Vec::new(),
        );
        if matches!(keyword, "flashback" | "madness" | "miracle" | "foretell") {
            let fields = children(ability)?;
            if fields.len() != 1 {
                return Err(invalid_at(
                    &ability.span,
                    "costed keyword requires one mana_cost field",
                ));
            }
            let (name, values) = assignment(&fields[0])?;
            if name != "mana_cost" {
                return Err(invalid_at(
                    &fields[0].span,
                    "costed keyword requires mana_cost",
                ));
            }
            definition.activation_mana_cost = Some(parse_mana_cost(values, &fields[0])?);
        }
        return Ok(definition);
    }
    if token_word(head.first()) == Some("spell") {
        return parse_spell_ability(ability, ordinal);
    }
    if token_word(head.first()) == Some("static") {
        return parse_static_ability(ability, ordinal);
    }
    if token_word(head.first()) == Some("activated") {
        return activated::parse(ability, ordinal);
    }
    if token_word(head.first()) == Some("trigger") {
        return parse_triggered_ability(ability, ordinal);
    }
    if let Some(definition) = mana::parse(ability, ordinal)? {
        return Ok(definition);
    }
    Err(invalid_at(
        &ability.span,
        "unsupported local ability definition",
    ))
}
fn parse_triggered_ability(
    ability: &Statement,
    ordinal: usize,
) -> Result<proto::AbilityDefinition, ComplianceError> {
    let head = &ability.head;
    if let Some(definition) = enter_damage::parse(ability, ordinal)? {
        return Ok(definition);
    }
    if let Some(definition) = fight::parse(ability, ordinal)? {
        return Ok(definition);
    }
    if let Some(definition) = opponent_damage::parse(ability, ordinal)? {
        return Ok(definition);
    }
    if let Some(definition) = cumulative_upkeep::parse(ability, ordinal)? {
        return Ok(definition);
    }
    if let Some(definition) = delayed_draw::parse_trigger(ability, ordinal) {
        return Ok(definition);
    }
    if let Some(definition) = enters_pump_target::parse(ability, ordinal)? {
        return Ok(definition);
    }
    if let Some(definition) = stored_integer::parse_trigger(ability, ordinal)? {
        return Ok(definition);
    }
    if let Some(definition) = keyword_trigger::parse(ability, ordinal)? {
        return Ok(definition);
    }
    if head.len() >= 2
        && token_word(head.get(1)) == Some("upkeep")
        && token_word(head.get(3)) == Some("become_copy_target_creature")
    {
        return copy::parse_trigger(ability, ordinal);
    }
    if let Some(definition) = source_death::parse(ability, ordinal)? {
        return Ok(definition);
    }
    if let Some(definition) = source_entry::parse(ability, ordinal)? {
        return Ok(definition);
    }
    if let Some(definition) = resolution_object::parse_trigger(ability, ordinal)? {
        return Ok(definition);
    }
    if let Some(definition) = extremal_destruction::parse_trigger(ability, ordinal)? {
        return Ok(definition);
    }
    if let Some(definition) = player_life::parse_trigger(ability, ordinal) {
        return Ok(definition);
    }
    if let Some(definition) = parse_early_trigger(ability, ordinal)? {
        return Ok(definition);
    }
    if head.len() == 8
        && token_word(head.get(1)) == Some("draw_step")
        && token_word(head.get(2)) == Some("active_player")
        && token_word(head.get(3)) == Some("source_untapped")
        && token_word(head.get(5)) == Some("effect")
        && token_word(head.get(6)) == Some("draw_cards")
    {
        let requires_untapped_source = match token_word(head.get(4)) {
            Some("true") => true,
            Some("false") => false,
            _ => {
                return Err(invalid_at(
                    &ability.span,
                    "draw-step source condition must be true or false",
                ));
            }
        };
        let count = token_integer(head.get(7))
            .filter(|count| *count > 0)
            .ok_or_else(|| invalid_at(&ability.span, "trigger draw count must be positive"))?;
        return Ok(ability_definition(
            format!("trigger_{ordinal}"),
            proto::AbilityKind::Triggered,
            Vec::new(),
            vec![operation(
                "draw_step_active_player_draw",
                vec![
                    integer_value(count),
                    boolean_value(requires_untapped_source),
                ],
            )],
        ));
    }
    if let Some(definition) = parse_active_player_basic_land_damage(ability, ordinal)? {
        return Ok(definition);
    }
    if let Some(definition) =
        super::step_abilities::parse_active_player_turn_start_land_damage(ability, ordinal)
    {
        return Ok(definition);
    }
    if let Some(definition) = parse_active_player_damage(ability, ordinal)? {
        return Ok(definition);
    }
    if let Some(definition) = black_vise::parse_trigger(ability, ordinal)? {
        return Ok(definition);
    }
    if let Some(definition) = parse_end_step_trigger(ability, ordinal)? {
        return Ok(definition);
    }
    if let Some(definition) = clockwork::parse_trigger(ability, ordinal) {
        return Ok(definition);
    }
    if let Some(definition) = scavenging::parse_trigger(ability, ordinal) {
        return Ok(definition);
    }
    if head.len() == 6
        && token_word(head.get(1)) == Some("upkeep")
        && token_word(head.get(2)) == Some("attached_controller")
        && token_word(head.get(3)) == Some("effect")
        && token_word(head.get(4)) == Some("deal_damage")
    {
        let amount = token_integer(head.get(5))
            .filter(|amount| *amount > 0)
            .ok_or_else(|| invalid_at(&ability.span, "trigger damage amount must be positive"))?;
        return Ok(ability_definition(
            format!("trigger_{ordinal}"),
            proto::AbilityKind::Triggered,
            Vec::new(),
            vec![operation(
                "upkeep_attached_controller_damage",
                vec![integer_value(amount)],
            )],
        ));
    }
    if let Some(definition) = state::parse_trigger(ability, ordinal)? {
        return Ok(definition);
    }
    if head.len() == 9
        && token_word(head.get(1)) == Some("combat_block")
        && token_word(head.get(2)) == Some("source_role")
        && token_word(head.get(4)) == Some("matching")
        && token_word(head.get(7)) == Some("effect")
        && token_word(head.get(8)) == Some("destroy_at_end_of_combat")
    {
        let source_role = token_word(head.get(3))
            .filter(|value| matches!(*value, "either" | "attacker" | "blocker"))
            .ok_or_else(|| invalid_at(&ability.span, "combat trigger source role is invalid"))?;
        let relation = token_word(head.get(5))
            .filter(|value| matches!(*value, "subtype" | "non_subtype"))
            .ok_or_else(|| {
                invalid_at(&ability.span, "combat trigger subtype relation is invalid")
            })?;
        let subtype = token_word(head.get(6))
            .ok_or_else(|| invalid_at(&ability.span, "combat trigger subtype is required"))?;
        return Ok(ability_definition(
            format!("trigger_{ordinal}"),
            proto::AbilityKind::Triggered,
            Vec::new(),
            vec![operation(
                "combat_block_delayed_destroy",
                vec![
                    rule_key_value(source_role),
                    rule_key_value(relation),
                    subtype_value(subtype.to_owned()),
                ],
            )],
        ));
    }
    if head.len() == 7
        && token_word(head.get(1)) == Some("combat_block")
        && token_word(head.get(2)) == Some("matching")
        && token_word(head.get(3)) == Some("non_subtype")
        && token_word(head.get(5)) == Some("effect")
        && token_word(head.get(6)) == Some("destroy_at_end_of_combat")
    {
        let subtype = token_word(head.get(4))
            .ok_or_else(|| invalid_at(&ability.span, "combat trigger subtype is required"))?;
        return Ok(ability_definition(
            format!("trigger_{ordinal}"),
            proto::AbilityKind::Triggered,
            Vec::new(),
            vec![operation(
                "combat_block_delayed_destroy",
                vec![
                    rule_key_value("either"),
                    rule_key_value("non_subtype"),
                    subtype_value(subtype.to_owned()),
                ],
            )],
        ));
    }
    parse_zone_change_trigger(ability, ordinal)
}

fn parse_zone_change_trigger(
    ability: &Statement,
    ordinal: usize,
) -> Result<proto::AbilityDefinition, ComplianceError> {
    let head = &ability.head;
    let has_reason = head.len() == 19
        && token_word(head.get(13)) == Some("reason")
        && matches!(
            token_word(head.get(14)),
            Some("any" | "sacrifice" | "not_sacrifice")
        );
    if (head.len() != 17 && !has_reason)
        || token_word(head.get(1)) != Some("zone_change")
        || token_word(head.get(2)) != Some("from")
        || token_word(head.get(4)) != Some("to")
        || token_word(head.get(6)) != Some("matching")
        || token_word(head.get(7)) != Some("card_type")
        || token_word(head.get(9)) != Some("controller")
        || token_word(head.get(11)) != Some("excluding_source")
        || token_word(head.get(if has_reason { 15 } else { 13 })) != Some("effect")
    {
        return Err(invalid_at(
            &ability.span,
            "trigger requires a supported typed event, filter, and effect",
        ));
    }
    let from = trigger_zone(ability, 3)?;
    let to = trigger_zone(ability, 5)?;
    let card_type = token_word(head.get(8))
        .ok_or_else(|| invalid_at(&ability.span, "trigger card type is required"))?;
    let controller = match token_word(head.get(10)) {
        Some("any") => "any",
        Some("source_controller") => "source_controller",
        _ => {
            return Err(invalid_at(
                &ability.span,
                "trigger controller scope must be any or source_controller",
            ));
        }
    };
    let exclude_source = match token_word(head.get(12)) {
        Some("true") => true,
        Some("false") => false,
        _ => {
            return Err(invalid_at(
                &ability.span,
                "trigger source exclusion must be true or false",
            ));
        }
    };
    let effect_index = if has_reason { 16 } else { 14 };
    let effect = match token_word(head.get(effect_index)) {
        Some("deal_damage") => "deal_damage",
        Some("gain_life") => "gain_life",
        Some("may_gain_life") => "may_gain_life",
        Some("draw") => "draw",
        _ => return Err(invalid_at(&ability.span, "unsupported zone-trigger effect")),
    };
    let player = match token_word(head.get(effect_index + 1)) {
        Some("ability_controller") => "ability_controller",
        Some("subject_controller") => "subject_controller",
        _ => {
            return Err(invalid_at(
                &ability.span,
                "unsupported trigger player selector",
            ));
        }
    };
    let amount = token_integer(head.get(effect_index + 2))
        .filter(|amount| *amount > 0)
        .ok_or_else(|| invalid_at(&ability.span, "trigger effect amount must be positive"))?;
    Ok(ability_definition(
        format!("trigger_{ordinal}"),
        proto::AbilityKind::Triggered,
        Vec::new(),
        vec![operation(
            "zone_change_trigger",
            vec![
                rule_key_value(from),
                rule_key_value(to),
                card_type_value(card_type.to_owned()),
                rule_key_value(controller),
                boolean_value(exclude_source),
                rule_key_value(if has_reason {
                    token_word(head.get(14)).expect("validated reason")
                } else {
                    "any"
                }),
                rule_key_value(effect),
                rule_key_value(player),
                integer_value(amount),
            ],
        )],
    ))
}

fn parse_early_trigger(
    ability: &Statement,
    ordinal: usize,
) -> Result<Option<proto::AbilityDefinition>, ComplianceError> {
    if let Some(definition) = fastbond::parse_trigger(ability, ordinal)? {
        return Ok(Some(definition));
    }
    if let Some(definition) = living_artifact::parse_trigger(ability, ordinal)? {
        return Ok(Some(definition));
    }
    if let Some(definition) = super::parse_specialized_trigger(ability, ordinal)? {
        return Ok(Some(definition));
    }
    if let Some(definition) =
        super::attachment_abilities::parse_attachment_trigger(ability, ordinal)?
    {
        return Ok(Some(definition));
    }
    super::step_abilities::parse_source_controller_draw_trigger(ability, ordinal)
}

fn parse_end_step_trigger(
    ability: &Statement,
    ordinal: usize,
) -> Result<Option<proto::AbilityDefinition>, ComplianceError> {
    let head = &ability.head;
    if head.len() != 7
        || token_word(head.get(1)) != Some("end_step")
        || token_word(head.get(2)) != Some("intervening_no_permanents")
        || token_word(head.get(3)) != Some("card_type")
        || token_word(head.get(5)) != Some("effect")
        || token_word(head.get(6)) != Some("sacrifice_source")
    {
        return Ok(None);
    }
    let card_type = token_word(head.get(4))
        .ok_or_else(|| invalid_at(&ability.span, "end-step card type is required"))?;
    Ok(Some(ability_definition(
        format!("trigger_{ordinal}"),
        proto::AbilityKind::Triggered,
        Vec::new(),
        vec![operation(
            "end_step_no_permanents_sacrifice_source",
            vec![card_type_value(card_type.to_owned())],
        )],
    )))
}

fn parse_active_player_basic_land_damage(
    ability: &Statement,
    ordinal: usize,
) -> Result<Option<proto::AbilityDefinition>, ComplianceError> {
    let head = &ability.head;
    if head.len() != 6
        || token_word(head.get(1)) != Some("upkeep")
        || token_word(head.get(2)) != Some("active_player")
        || token_word(head.get(3)) != Some("effect")
        || token_word(head.get(4)) != Some("deal_damage_equal_to_controlled_basic_land")
    {
        return Ok(None);
    }
    let land_type = token_word(head.get(5))
        .ok_or_else(|| invalid_at(&ability.span, "basic land type is required"))?;
    Ok(Some(ability_definition(
        format!("trigger_{ordinal}"),
        proto::AbilityKind::Triggered,
        Vec::new(),
        vec![operation(
            "upkeep_active_player_damage_equal_to_controlled_basic_land",
            vec![subtype_value(land_type.to_owned())],
        )],
    )))
}

fn parse_active_player_damage(
    ability: &Statement,
    ordinal: usize,
) -> Result<Option<proto::AbilityDefinition>, ComplianceError> {
    let head = &ability.head;
    if head.len() != 6
        || token_word(head.get(1)) != Some("upkeep")
        || token_word(head.get(2)) != Some("active_player")
        || token_word(head.get(3)) != Some("effect")
        || token_word(head.get(4)) != Some("deal_damage")
    {
        return Ok(None);
    }
    let amount = token_integer(head.get(5))
        .filter(|amount| *amount > 0)
        .ok_or_else(|| invalid_at(&ability.span, "trigger damage amount must be positive"))?;
    Ok(Some(ability_definition(
        format!("trigger_{ordinal}"),
        proto::AbilityKind::Triggered,
        Vec::new(),
        vec![operation(
            "upkeep_active_player_damage",
            vec![integer_value(amount)],
        )],
    )))
}

fn trigger_zone(ability: &Statement, index: usize) -> Result<&'static str, ComplianceError> {
    match token_word(ability.head.get(index)) {
        Some("any") => Ok("any"),
        Some("battlefield") => Ok("battlefield"),
        Some("graveyard") => Ok("graveyard"),
        _ => Err(invalid_at(
            &ability.span,
            "trigger zone must be any, battlefield, or graveyard",
        )),
    }
}

fn parse_activated_destroy(ability: &Statement) -> Result<proto::TypedOperation, ComplianceError> {
    let head = &ability.head;
    if head.len() == 4
        && token_word(head.get(2)) == Some("target")
        && token_word(head.get(3)) == Some("tapped_creature")
    {
        return Ok(operation(
            "destroy_target",
            vec![rule_key_value("target"), rule_key_value("tapped_creature")],
        ));
    }
    if head.len() == 5 && token_word(head.get(2)) == Some("target") {
        let selector = token_word(head.get(3));
        let value = token_word(head.get(4)).ok_or_else(|| {
            invalid_at(&ability.span, "activated destroy selector requires a value")
        })?;
        let (selector, operand) = match selector {
            Some("permanent_color") => {
                ("permanent_color", color_value(color(Some(value), ability)?))
            }
            Some("permanent_subtype") => ("permanent_subtype", subtype_value(value.to_owned())),
            _ => {
                return Err(invalid_at(
                    &ability.span,
                    "unsupported activated destroy selector",
                ));
            }
        };
        return Ok(operation(
            "destroy_target",
            vec![rule_key_value("target"), rule_key_value(selector), operand],
        ));
    }
    Err(invalid_at(
        &ability.span,
        "activated destroy requires one typed target selector",
    ))
}

fn parse_activated_counter(ability: &Statement) -> Result<proto::TypedOperation, ComplianceError> {
    let head = &ability.head;
    if head.len() != 5
        || token_word(head.get(2)) != Some("target")
        || token_word(head.get(3)) != Some("spell_color")
    {
        return Err(invalid_at(
            &ability.span,
            "activated counter requires target spell_color and a color",
        ));
    }
    Ok(operation(
        "counter_target_spell",
        vec![
            rule_key_value("target"),
            rule_key_value("spell_color"),
            color_value(color(token_word(head.get(4)), ability)?),
        ],
    ))
}

fn parse_activated_set_tapped(
    ability: &Statement,
) -> Result<proto::TypedOperation, ComplianceError> {
    let head = &ability.head;
    if head.len() == 6
        && token_word(head.get(2)) == Some("attached")
        && token_word(head.get(3)) == Some("false")
        && token_word(head.get(4)) == Some("controller_turn")
        && token_word(head.get(5)) == Some("once_each_turn")
    {
        return Ok(operation(
            "set_tapped",
            vec![
                rule_key_value("attached"),
                boolean_value(false),
                rule_key_value("controller_turn"),
                rule_key_value("once_each_turn"),
            ],
        ));
    }
    if head.len() == 4 && token_word(head.get(2)) == Some("source") {
        let tapped = match token_word(head.get(3)) {
            Some("true") => true,
            Some("false") => false,
            _ => {
                return Err(invalid_at(
                    &ability.span,
                    "set-tapped state must be true or false",
                ));
            }
        };
        return Ok(operation(
            "set_tapped",
            vec![rule_key_value("source"), boolean_value(tapped)],
        ));
    }
    if head.len() < 8
        || token_word(head.get(2)) != Some("target")
        || token_word(head.get(4)) != Some("card_types")
    {
        return Err(invalid_at(
            &ability.span,
            "set-tapped requires target, a boolean, and card types",
        ));
    }
    let tapped = match token_word(head.get(3)) {
        Some("true") => true,
        Some("false") => false,
        _ => {
            return Err(invalid_at(
                &ability.span,
                "set-tapped state must be true or false",
            ));
        }
    };
    let card_types = word_list(&head[5..], ability)?;
    let mut operands = vec![rule_key_value("target"), boolean_value(tapped)];
    operands.extend(card_types.into_iter().map(card_type_value));
    Ok(operation("set_tapped", operands))
}

fn parse_activated_damage(ability: &Statement) -> Result<proto::TypedOperation, ComplianceError> {
    let head = &ability.head;
    if head.len() != 4 && head.len() != 6 {
        return Err(invalid_at(
            &ability.span,
            "activated damage requires a target amount and optional source-controller amount",
        ));
    }
    let recipient = token_word(head.get(2));
    if !matches!(
        recipient,
        Some(
            "target"
                | "target_creature_or_planeswalker"
                | "target_player_or_planeswalker"
                | "target_opponent"
        )
    ) {
        return Err(invalid_at(
            &ability.span,
            "activated damage recipient must be target or target_player_or_planeswalker",
        ));
    }
    let amount = token_integer(head.get(3))
        .filter(|amount| *amount > 0)
        .ok_or_else(|| invalid_at(&ability.span, "activated damage amount must be positive"))?;
    let mut operands = vec![rule_key_value(recipient.unwrap()), integer_value(amount)];
    if head.len() == 6 {
        if token_word(head.get(4)) != Some("source_controller") {
            return Err(invalid_at(
                &ability.span,
                "activated damage second recipient must be source_controller",
            ));
        }
        let controller_amount = token_integer(head.get(5))
            .filter(|amount| *amount > 0)
            .ok_or_else(|| {
                invalid_at(
                    &ability.span,
                    "activated source-controller damage must be positive",
                )
            })?;
        operands.extend([
            rule_key_value("source_controller"),
            integer_value(controller_amount),
        ]);
    }
    Ok(operation("deal_damage", operands))
}

fn parse_static_ability(
    ability: &Statement,
    ordinal: usize,
) -> Result<proto::AbilityDefinition, ComplianceError> {
    let head = &ability.head;
    if let Some(definition) = stored_integer::parse_static(ability, ordinal)? {
        return Ok(definition);
    }
    if let Some(definition) = copy::parse_static(ability, ordinal)? {
        return Ok(definition);
    }
    if let Some(definition) = fastbond::parse_static(ability, ordinal)? {
        return Ok(definition);
    }
    if let Some(definition) = parse_characteristic_static(ability, ordinal)? {
        return Ok(definition);
    }
    if let Some(intrinsic) = intrinsic_static::parse(ability, ordinal)? {
        return Ok(intrinsic);
    }
    if let Some(restriction) = combat_static::parse(ability, ordinal)? {
        return Ok(restriction);
    }
    if head.len() == 5
        && token_word(head.get(1)) == Some("set_controller")
        && token_word(head.get(2)) == Some("source_controller")
        && token_word(head.get(3)) == Some("where")
        && matches!(
            token_word(head.get(4)),
            Some("attached_creature" | "attached_artifact" | "attached_land")
        )
    {
        let permanent_type = match token_word(head.get(4)) {
            Some("attached_creature") => "creature",
            Some("attached_artifact") => "artifact",
            Some("attached_land") => "land",
            _ => unreachable!("validated attached permanent type"),
        };
        return Ok(ability_definition(
            format!("static_{ordinal}"),
            proto::AbilityKind::Static,
            Vec::new(),
            vec![operation(
                "static_set_controller_to_source_controller",
                vec![card_type_value(permanent_type.to_owned())],
            )],
        ));
    }
    if head.len() == 4 && token_word(head.get(1)) == Some("mana_spend_as") {
        let actual = mana_kind(token_word(head.get(2)), ability)?;
        let allowed_as = mana_kind(token_word(head.get(3)), ability)?;
        if matches!(
            actual,
            proto::ManaKind::Generic | proto::ManaKind::Snow | proto::ManaKind::Variable
        ) || matches!(
            allowed_as,
            proto::ManaKind::Generic | proto::ManaKind::Snow | proto::ManaKind::Variable
        ) {
            return Err(invalid_at(
                &ability.span,
                "static mana spend-as kinds must be white, blue, black, red, green, or colorless",
            ));
        }
        return Ok(ability_definition(
            format!("static_{ordinal}"),
            proto::AbilityKind::Static,
            Vec::new(),
            vec![operation(
                "static_mana_spend_as",
                vec![mana_kind_value(actual), mana_kind_value(allowed_as)],
            )],
        ));
    }
    if matches!(head.len(), 2..=4)
        && token_word(head.get(1)) == Some("does_not_untap_during_untap_step")
    {
        let operands = if head.len() == 2 {
            Vec::new()
        } else if head.len() == 3 && token_word(head.get(2)) == Some("attached") {
            vec![rule_key_value("attached")]
        } else {
            if token_word(head.get(2)) != Some("creature_power_at_least") {
                return Err(invalid_at(
                    &ability.span,
                    "static untap restriction requires a typed subject",
                ));
            }
            let minimum_power = token_integer(head.get(3)).ok_or_else(|| {
                invalid_at(
                    &ability.span,
                    "static untap restriction requires an integer power threshold",
                )
            })?;
            vec![
                rule_key_value("creature_power_at_least"),
                integer_value(minimum_power),
            ]
        };
        return Ok(ability_definition(
            format!("static_{ordinal}"),
            proto::AbilityKind::Static,
            Vec::new(),
            vec![operation(
                "static_does_not_untap_during_untap_step",
                operands,
            )],
        ));
    }
    if token_word(head.get(1)) != Some("modify_power_toughness")
        || head.len() < 6
        || token_word(head.get(4)) != Some("where")
        || !matches!(
            token_word(head.get(5)),
            Some("creature" | "attached_creature")
        )
    {
        return Err(invalid_at(
            &ability.span,
            "unsupported local static ability definition",
        ));
    }
    let power = token_integer(head.get(2))
        .ok_or_else(|| invalid_at(&ability.span, "static power change must be an integer"))?;
    let toughness = token_integer(head.get(3))
        .ok_or_else(|| invalid_at(&ability.span, "static toughness change must be an integer"))?;
    let mut operands = vec![
        integer_value(power),
        integer_value(toughness),
        card_type_value("creature".to_owned()),
    ];
    if token_word(head.get(5)) == Some("attached_creature") {
        operands.extend([rule_key_value("attached_to_source"), boolean_value(true)]);
    }
    static_qualifiers::append(ability, &mut operands)?;
    Ok(ability_definition(
        format!("static_{ordinal}"),
        proto::AbilityKind::Static,
        Vec::new(),
        vec![operation("static_modify_power_toughness", operands)],
    ))
}

fn parse_characteristic_static(
    ability: &Statement,
    ordinal: usize,
) -> Result<Option<proto::AbilityDefinition>, ComplianceError> {
    let head = &ability.head;
    if !matches!(head.len(), 4 | 6)
        || token_word(head.get(1)) != Some("power_toughness_equal_to")
        || token_word(head.get(2)) != Some("count")
    {
        return Ok(None);
    }
    let selector = token_word(head.get(3))
        .ok_or_else(|| invalid_at(&ability.span, "characteristic count is required"))?;
    let mut operands = vec![rule_key_value(selector)];
    if head.len() == 6 {
        if token_word(head.get(4)) != Some("plus") {
            return Err(invalid_at(
                &ability.span,
                "characteristic count adjustment requires `plus <integer>`",
            ));
        }
        let offset = token_integer(head.get(5)).ok_or_else(|| {
            invalid_at(
                &ability.span,
                "characteristic count adjustment requires an integer",
            )
        })?;
        operands.push(integer_value(offset));
    }
    Ok(Some(ability_definition(
        format!("static_{ordinal}"),
        proto::AbilityKind::Static,
        Vec::new(),
        vec![operation(
            "static_define_power_toughness_from_count",
            operands,
        )],
    )))
}

fn parse_spell_ability(
    ability: &Statement,
    ordinal: usize,
) -> Result<proto::AbilityDefinition, ComplianceError> {
    if token_word(ability.head.get(1)) == Some("create_token") && ability.head.len() == 2 {
        return token::parse_spell(ability, ordinal);
    }
    if let Some(operation) = fight::parse_spell(ability) {
        return Ok(spell_definition(ordinal, operation));
    }
    if let Some(operation) = delayed_draw::parse_spell(ability)? {
        return Ok(spell_definition(ordinal, operation));
    }
    if let Some(operation) = hand_reset::parse(ability)? {
        return Ok(spell_definition(ordinal, operation));
    }
    if let Some(operation) = turn_damage::parse(ability)? {
        return Ok(spell_definition(ordinal, operation));
    }
    if let Some(operation) = ordered_zone_move::parse(ability)? {
        return Ok(spell_definition(ordinal, operation));
    }
    if let Some(definition) = special_spell::parse(ability, ordinal)? {
        return Ok(definition);
    }
    if let Some(operation) = parse_subtype_library_search(ability)? {
        return Ok(spell_definition(ordinal, operation));
    }
    if let Some(operation) = parse_divided_counters(ability)? {
        return Ok(spell_definition(ordinal, operation));
    }
    if let Some(operation) = parse_counter_or_destroy(ability)? {
        return Ok(spell_definition(ordinal, operation));
    }
    let operation = match token_word(ability.head.get(1)) {
        Some("deal_damage") => parse_damage(ability)?,
        Some("deal_damage_divided_evenly") => super::fireball::parse_spell(ability)?,
        Some("deal_damage_each") => parse_mass_damage(ability)?,
        Some("deal_damage_each_opponent") if ability.head.len() == 3 => operation(
            "deal_damage_each_opponent",
            vec![scalar_value(ability, 2, "opponent damage amount")?],
        ),
        Some(LIBRARY_SEARCH) if ability.head.len() == 2 => operation(LIBRARY_SEARCH, Vec::new()),
        Some("grant_extra_turn")
            if ability.head.len() == 3
                && token_word(ability.head.get(2)) == Some("source_controller") =>
        {
            operation(
                "grant_extra_turn",
                vec![rule_key_value("source_controller")],
            )
        }
        Some(
            key @ ("reassign_defending_blocker"
            | "force_block_all_attackers"
            | "power_based_trample_and_delayed_destroy_if_attacked"
            | "copy_target_spell"
            | "create_life_paid_colorless_mana_permission"
            | "destroy_chosen_x_mountains_then_mass_damage"
            | "counter_unless_target_controller_pays_chosen_x"),
        ) if ability.head.len() == 2 => operation(key, Vec::new()),
        Some("aura_enchant_creature") if ability.head.len() == 2 => {
            operation("aura_enchant_creature", Vec::new())
        }
        Some("aura_enchant_land") if ability.head.len() == 2 => {
            operation("aura_enchant_land", Vec::new())
        }
        Some("aura_enchant_artifact") if ability.head.len() == 2 => {
            operation("aura_enchant_artifact", Vec::new())
        }
        Some("aura_enchant_enchantment") if ability.head.len() == 2 => {
            operation("aura_enchant_enchantment", Vec::new())
        }
        Some("aura_enchant_subtype") if ability.head.len() == 3 => operation(
            "aura_enchant_subtype",
            vec![subtype_value(
                token_word(ability.head.get(2))
                    .ok_or_else(|| invalid_at(&ability.span, "Aura subtype is required"))?
                    .to_owned(),
            )],
        ),
        Some("pump_until_end_of_turn") => parse_pump(ability)?,
        Some("grant_keyword_until_end_of_turn") => parse_keyword_grant(ability)?,
        Some("counter_target_spell") if ability.head.len() == 2 => {
            operation("counter_target_spell", Vec::new())
        }
        Some("counter_target_spell")
            if ability.head.len() == 4 && token_word(ability.head.get(2)) == Some("mana_value") =>
        {
            operation(
                "counter_target_spell",
                vec![scalar_value(ability, 3, "counter mana value")?],
            )
        }
        Some("regenerate_target") if ability.head.len() == 2 => {
            operation("regenerate_target", Vec::new())
        }
        Some("destroy_target") => parse_destroy(ability, "destroy_target")?,
        Some("destroy_all") => parse_destroy(ability, "destroy_all")?,
        Some("destroy_target_without_regeneration") => {
            parse_destroy(ability, "destroy_target_without_regeneration")?
        }
        Some("destroy_all_without_regeneration") => {
            parse_destroy(ability, "destroy_all_without_regeneration")?
        }
        Some("exile_target_gain_life_equal_power")
            if ability.head.len() == 4 && token_word(ability.head.get(2)) == Some("card_type") =>
        {
            operation(
                "exile_target_gain_life_equal_power",
                vec![card_type_value(
                    token_word(ability.head.get(3))
                        .ok_or_else(|| invalid_at(&ability.span, "exile requires a card type"))?
                        .to_owned(),
                )],
            )
        }
        Some("move_target") => move_target::parse_move_target(ability)?,
        Some("cantrip" | "draw_cards" | "controller_draw") => draw::parse(ability)?,
        Some("scry") => scry::parse(ability)?,
        Some("surveil") => surveil::parse(ability)?,
        Some("random_discard") => super::discard::parse_spell(ability)?,
        Some("gain_life") if ability.head.len() == 3 => operation(
            "gain_life",
            vec![scalar_value(ability, 2, "life-gain amount")?],
        ),
        Some("prevent_damage")
            if ability.head.len() == 8
                && token_word(ability.head.get(3)) == Some("repeatable_payment")
                && token_word(ability.head.get(4)) == Some("generic")
                && token_word(ability.head.get(6)) == Some("prevent") =>
        {
            let payment = token_integer(ability.head.get(5))
                .filter(|value| *value > 0)
                .ok_or_else(|| invalid_at(&ability.span, "payment must be positive"))?;
            let additional = token_integer(ability.head.get(7))
                .filter(|value| *value > 0)
                .ok_or_else(|| invalid_at(&ability.span, "prevention must be positive"))?;
            operation(
                "targeted_prevention_with_repeatable_payment",
                vec![
                    scalar_value(ability, 2, "initial prevention amount")?,
                    integer_value(payment),
                    integer_value(additional),
                ],
            )
        }
        Some("prevent_next_damage_from_chosen_source")
            if ability.head.len() == 3 && token_word(ability.head.get(2)) == Some("gain_life") =>
        {
            operation(
                "prevent_next_damage_from_chosen_source_and_gain_life",
                Vec::new(),
            )
        }
        Some("prevent_all_combat_damage") if ability.head.len() == 2 => {
            operation("prevent_all_combat_damage", Vec::new())
        }
        Some("modal_life_gain_or_prevent_damage") if ability.head.len() == 3 => operation(
            "modal_life_gain_or_prevent_damage",
            vec![scalar_value(ability, 2, "modal amount")?],
        ),
        Some("modal_exile_one_or_both") if ability.head.len() == 4 => operation(
            "modal_exile_one_or_both",
            (2..4)
                .map(|index| {
                    token_word(ability.head.get(index))
                        .map(|value| card_type_value(value.to_owned()))
                        .ok_or_else(|| {
                            invalid_at(&ability.span, "modal exile requires two card types")
                        })
                })
                .collect::<Result<Vec<_>, _>>()?,
        ),
        Some("tap_or_untap") => tap_state::parse_tap_state_choice(ability)?,
        Some("tap_all_lands_and_empty_mana") => {
            target_player::parse(ability, "tap_all_lands_and_empty_mana")?
        }
        Some("forced_mana_transfer") => target_player::parse(ability, "forced_mana_transfer")?,
        Some("set_color") if ability.head.len() == 3 => {
            let color = color(token_word(ability.head.get(2)), ability)?;
            operation("set_color", vec![color_value(color)])
        }
        _ => match parse_spell_mana(ability)? {
            Some(operation) => operation,
            None => {
                return Err(invalid_at(
                    &ability.span,
                    "unsupported local ability definition",
                ));
            }
        },
    };
    Ok(spell_definition(ordinal, operation))
}

/// The spell forms that only add mana, including the sacrifice costs whose
/// mana comes from the sacrificed permanent's mana value.
fn parse_spell_mana(ability: &Statement) -> Result<Option<proto::TypedOperation>, ComplianceError> {
    let operation = match token_word(ability.head.get(1)) {
        Some("add_mana") if ability.head.len() == 4 => {
            let kind = mana_kind(token_word(ability.head.get(2)), ability)?;
            let amount = token_integer(ability.head.get(3))
                .filter(|amount| *amount > 0)
                .ok_or_else(|| invalid_at(&ability.span, "mana amount must be positive"))?;
            operation(
                "add_controller_mana",
                vec![mana_kind_value(kind), integer_value(amount)],
            )
        }
        Some("sacrifice_creature_for_mana_value") if ability.head.len() == 3 => {
            let kind = mana_kind(token_word(ability.head.get(2)), ability)?;
            operation(
                "sacrifice_creature_for_mana_value",
                vec![mana_kind_value(kind)],
            )
        }
        Some("sacrifice_creature_for_mana_combination") if ability.head.len() == 4 => {
            let first = mana_kind(token_word(ability.head.get(2)), ability)?;
            let second = mana_kind(token_word(ability.head.get(3)), ability)?;
            operation(
                "sacrifice_creature_for_mana_combination",
                vec![mana_kind_value(first), mana_kind_value(second)],
            )
        }
        _ => return Ok(None),
    };
    Ok(Some(operation))
}

fn parse_counter_or_destroy(
    ability: &Statement,
) -> Result<Option<proto::TypedOperation>, ComplianceError> {
    if token_word(ability.head.get(1)) != Some("counter_or_destroy_target")
        || token_word(ability.head.get(2)) != Some("color")
    {
        return Ok(None);
    }
    let mut operands = vec![color_value(color(
        token_word(ability.head.get(3)),
        ability,
    )?)];
    match ability.head.len() {
        4 => {}
        5 if token_word(ability.head.get(4)) == Some("conditional") => {
            operands.push(rule_key_value("conditional"));
        }
        _ => return Ok(None),
    }
    Ok(Some(operation("counter_or_destroy_target", operands)))
}

/// `spell search_controller_library_to_battlefield subtype SUBTYPE`
fn parse_subtype_library_search(
    ability: &Statement,
) -> Result<Option<proto::TypedOperation>, ComplianceError> {
    let key = "search_controller_library_to_battlefield";
    if token_word(ability.head.get(1)) != Some(key)
        || ability.head.len() != 4
        || token_word(ability.head.get(2)) != Some("subtype")
    {
        return Ok(None);
    }
    let subtype = token_word(ability.head.get(3))
        .ok_or_else(|| invalid_at(&ability.span, "library subtype is required"))?;
    Ok(Some(operation(
        key,
        vec![subtype_value(subtype.to_owned())],
    )))
}

/// `spell distribute_x_counters_by_opponent_graveyard COUNTER target TYPE`
fn parse_divided_counters(
    ability: &Statement,
) -> Result<Option<proto::TypedOperation>, ComplianceError> {
    let key = "distribute_x_counters_by_opponent_graveyard";
    if token_word(ability.head.get(1)) != Some(key)
        || ability.head.len() != 5
        || token_word(ability.head.get(3)) != Some("target")
    {
        return Ok(None);
    }
    let counter = token_word(ability.head.get(2))
        .ok_or_else(|| invalid_at(&ability.span, "counter kind is required"))?;
    let card_type = token_word(ability.head.get(4))
        .ok_or_else(|| invalid_at(&ability.span, "divided target type is required"))?;
    Ok(Some(operation(
        key,
        vec![
            rule_key_value(counter),
            rule_key_value("target"),
            card_type_value(card_type.to_owned()),
        ],
    )))
}

fn spell_definition(ordinal: usize, operation: proto::TypedOperation) -> proto::AbilityDefinition {
    ability_definition(
        format!("spell_{ordinal}"),
        proto::AbilityKind::Spell,
        Vec::new(),
        vec![operation],
    )
}

fn parse_damage(ability: &Statement) -> Result<proto::TypedOperation, ComplianceError> {
    let head = &ability.head;
    let recipient = token_word(head.get(2));
    if !matches!(head.len(), 4 | 6)
        || !matches!(
            recipient,
            Some(
                "target"
                    | "target_creature_or_planeswalker"
                    | "target_player_or_planeswalker"
                    | "target_opponent"
            )
        )
    {
        return Err(invalid_at(
            &ability.span,
            "damage requires target and a positive amount",
        ));
    }
    let target_amount = token_integer(head.get(3))
        .filter(|amount| *amount > 0)
        .ok_or_else(|| invalid_at(&ability.span, "damage amount must be positive"))?;
    let mut operands = vec![
        rule_key_value(recipient.unwrap()),
        integer_value(target_amount),
    ];
    if head.len() == 6 {
        if token_word(head.get(4)) != Some("source_controller") {
            return Err(invalid_at(
                &ability.span,
                "second damage recipient must be source_controller",
            ));
        }
        let controller_amount = token_integer(head.get(5))
            .filter(|amount| *amount > 0)
            .ok_or_else(|| invalid_at(&ability.span, "damage amount must be positive"))?;
        operands.extend([
            rule_key_value("source_controller"),
            integer_value(controller_amount),
        ]);
    }
    Ok(operation("deal_damage", operands))
}

pub(super) fn parse_mass_damage(
    ability: &Statement,
) -> Result<proto::TypedOperation, ComplianceError> {
    let head = &ability.head;
    if head.len() == 4 && token_word(head.get(3)) == Some("attacking_creature") {
        return Ok(operation(
            "deal_damage_each",
            vec![
                scalar_value(ability, 2, "mass damage amount")?,
                rule_key_value("attacking_creature"),
            ],
        ));
    }
    if (head.len() == 5 || (head.len() == 6 && token_word(head.get(5)) == Some("and_players")))
        && token_word(head.get(3)) == Some("creature")
        && token_word(head.get(4)) == Some("all")
    {
        return Ok(operation(
            "deal_damage_each",
            vec![
                scalar_value(ability, 2, "mass damage amount")?,
                card_type_value("creature".to_owned()),
                rule_key_value("all"),
                boolean_value(head.len() == 6),
            ],
        ));
    }
    if head.len() != 7
        || token_word(head.get(3)) != Some("creature")
        || token_word(head.get(6)) != Some("and_players")
    {
        return Err(invalid_at(
            &ability.span,
            "mass damage requires an amount, creature keyword filter, and_players",
        ));
    }
    let keyword_mode = match token_word(head.get(4)) {
        Some("with_keyword") => "required_keyword",
        Some("without_keyword") => "excluded_keyword",
        _ => {
            return Err(invalid_at(
                &ability.span,
                "mass damage requires with_keyword or without_keyword",
            ));
        }
    };
    let keyword = token_word(head.get(5))
        .ok_or_else(|| invalid_at(&ability.span, "mass damage keyword is required"))?;
    Ok(operation(
        "deal_damage_each",
        vec![
            scalar_value(ability, 2, "mass damage amount")?,
            card_type_value("creature".to_owned()),
            rule_key_value(keyword_mode),
            keyword_value(keyword.to_owned()),
            boolean_value(true),
        ],
    ))
}

fn parse_keyword_grant(ability: &Statement) -> Result<proto::TypedOperation, ComplianceError> {
    let head = &ability.head;
    if head.len() != 5
        || token_word(head.get(2)) != Some("flying")
        || token_word(head.get(3)) != Some("target")
        || token_word(head.get(4)) != Some("creature")
    {
        return Err(invalid_at(
            &ability.span,
            "keyword grant requires flying target creature",
        ));
    }
    Ok(operation(
        "grant_keyword_until_end_of_turn",
        vec![rule_key_value("flying")],
    ))
}

fn parse_pump(ability: &Statement) -> Result<proto::TypedOperation, ComplianceError> {
    let head = &ability.head;
    if !matches!(head.len(), 4 | 6) {
        return Err(invalid_at(
            &ability.span,
            "unsupported local ability definition",
        ));
    }
    let power = scalar_value(ability, 2, "pump power")?;
    let toughness = scalar_value(ability, 3, "pump toughness")?;
    let mut operands = vec![power, toughness];
    if head.len() == 6 {
        let qualifier = match (token_word(head.get(4)), token_word(head.get(5))) {
            (Some("target"), Some("blocking_creature")) => "blocking_creature",
            (Some("each"), Some("attacking_creature")) => "each_attacking_creature",
            (Some("each"), Some("controlled_creature")) => "each_controlled_creature",
            (Some("each"), Some("blocking_creature")) => "each_blocking_creature",
            (Some("with"), Some("trample")) => "trample",
            _ => {
                return Err(invalid_at(
                    &ability.span,
                    "pump qualifier must be target blocking_creature, each attacking_creature, each blocking_creature, each controlled_creature or with trample",
                ));
            }
        };
        operands.push(rule_key_value(qualifier));
    }
    Ok(operation("pump_until_end_of_turn", operands))
}

fn scalar_value(
    ability: &Statement,
    index: usize,
    label: &str,
) -> Result<proto::Value, ComplianceError> {
    if token_word(ability.head.get(index)) == Some("chosen_x") {
        return Ok(rule_key_value("chosen_x"));
    }
    token_integer(ability.head.get(index))
        .map(integer_value)
        .ok_or_else(|| {
            invalid_at(
                &ability.span,
                format!("{label} must be an integer or chosen_x"),
            )
        })
}

fn parse_destroy(
    ability: &Statement,
    operation_key: &str,
) -> Result<proto::TypedOperation, ComplianceError> {
    if let Some(operation) = parse_constrained_destroy(ability, operation_key)? {
        return Ok(operation);
    }
    let head = &ability.head;
    let (values, subtype_domain) =
        if token_word(head.get(2)) == Some("card_type") && head.len() == 4 {
            (
                vec![
                    token_word(head.get(3))
                        .ok_or_else(|| invalid_at(&ability.span, "destroy requires a card type"))?
                        .to_owned(),
                ],
                false,
            )
        } else if token_word(head.get(2)) == Some("card_types") {
            (word_list(&head[3..], ability)?, false)
        } else if matches!(
            operation_key,
            "destroy_all" | "destroy_all_without_regeneration"
        ) && token_word(head.get(2)) == Some("subtype")
            && head.len() == 4
        {
            (
                vec![
                    token_word(head.get(3))
                        .ok_or_else(|| invalid_at(&ability.span, "destroy requires a subtype"))?
                        .to_owned(),
                ],
                true,
            )
        } else if matches!(
            operation_key,
            "destroy_all" | "destroy_all_without_regeneration"
        ) && token_word(head.get(2)) == Some("subtypes")
        {
            (word_list(&head[3..], ability)?, true)
        } else if operation_key == "destroy_target_without_regeneration"
            && token_word(head.get(2)) == Some("subtype")
            && head.len() == 4
        {
            (
                vec![
                    token_word(head.get(3))
                        .ok_or_else(|| invalid_at(&ability.span, "destroy requires a subtype"))?
                        .to_owned(),
                ],
                true,
            )
        } else {
            return Err(invalid_at(
                &ability.span,
                "unsupported local ability definition",
            ));
        };
    if values.is_empty() {
        return Err(invalid_at(
            &ability.span,
            "destroy requires at least one selector value",
        ));
    }
    Ok(operation(
        operation_key,
        values
            .into_iter()
            .map(if subtype_domain {
                subtype_value
            } else {
                card_type_value
            })
            .collect(),
    ))
}

fn parse_constrained_destroy(
    ability: &Statement,
    operation_key: &str,
) -> Result<Option<proto::TypedOperation>, ComplianceError> {
    let head = &ability.head;
    if operation_key != "destroy_target_without_regeneration"
        || token_word(head.get(2)) != Some("card_type")
        || head.len() != 9
    {
        return Ok(None);
    }
    if token_word(head.get(4)) != Some("excluding")
        || token_word(head.get(5)) != Some("card_type")
        || token_word(head.get(7)) != Some("color")
    {
        return Err(invalid_at(
            &ability.span,
            "constrained destroy requires card-type and color exclusions",
        ));
    }
    let required_type = token_word(head.get(3))
        .ok_or_else(|| invalid_at(&ability.span, "destroy requires a card type"))?;
    let excluded_type = token_word(head.get(6))
        .ok_or_else(|| invalid_at(&ability.span, "destroy exclusion requires a card type"))?;
    let excluded_color = color(token_word(head.get(8)), ability)?;
    Ok(Some(operation(
        operation_key,
        vec![
            rule_key_value("permanent_characteristics"),
            card_type_value(required_type.to_owned()),
            rule_key_value("excluded_card_type"),
            card_type_value(excluded_type.to_owned()),
            rule_key_value("excluded_color"),
            color_value(excluded_color),
        ],
    )))
}
