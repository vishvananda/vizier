use super::{
    ComplianceError, Statement, ability_definition, boolean_value, color_value, integer_value,
    keyword_value, operation, rule_key_value, subtype_value,
};
use crate::parse::{color, invalid_at, proto, token_integer, token_word};
#[path = "abilities_static_threshold.rs"]
mod threshold;

pub(super) fn parse(
    ability: &Statement,
    ordinal: usize,
) -> Result<Option<proto::AbilityDefinition>, ComplianceError> {
    let head = &ability.head;
    if token_word(head.get(1)) == Some("enters_tapped_unless_any_player_life_at_most") {
        let threshold = token_integer(head.get(2))
            .ok_or_else(|| invalid_at(&ability.span, "entry life threshold must be an integer"))?;
        if head.len() != 3 {
            return Err(invalid_at(
                &ability.span,
                "entry life threshold takes one integer",
            ));
        }
        return Ok(Some(ability_definition(
            format!("static_{ordinal}"),
            proto::AbilityKind::Static,
            Vec::new(),
            vec![operation(
                "enters_tapped_unless_any_player_life_at_most",
                vec![integer_value(threshold)],
            )],
        )));
    }
    if token_word(head.get(1)) == Some("rampage") {
        return parse_rampage(ability, ordinal).map(Some);
    }
    if let Some(permission) = attached_attack_haste(ability, ordinal) {
        return Ok(Some(permission));
    }
    if let Some(choice) = parse_chosen_basic_land_type(ability, ordinal) {
        return Ok(Some(choice));
    }
    if let Some(modifier) = parse_conditional_source_modifier(ability, ordinal)? {
        return Ok(Some(modifier));
    }
    if let Some(modifier) = threshold::parse(ability, ordinal)? {
        return Ok(Some(modifier));
    }
    if let Some(restriction) = parse_targeting_restriction(ability, ordinal)? {
        return Ok(Some(restriction));
    }
    if let Some(interception) = parse_damage_interception(ability, ordinal)? {
        return Ok(Some(interception));
    }
    if let Some(selected) = parse_selected_permanent_effects(ability, ordinal)? {
        return Ok(Some(selected));
    }
    if let Some(maximum) = parse_maximum_hand_size(ability, ordinal)? {
        return Ok(Some(maximum));
    }
    if let Some(simple) = parse_simple_no_operand_static(ability, ordinal) {
        return Ok(Some(simple));
    }
    if token_word(head.get(1)) == Some("animate_basic_land") {
        return parse_animate_basic_land(ability, ordinal).map(Some);
    }
    if let Some(entry) = super::clockwork::parse_static(ability, ordinal)? {
        return Ok(Some(entry));
    }
    if matches!(
        token_word(head.get(1)),
        Some(
            "spell_cost_increase"
                | "morph_cost_increase"
                | "activated_ability_cost_increase"
                | "activated_ability_cost_modifier"
        )
    ) {
        return parse_cost_modifier(ability, ordinal).map(Some);
    }
    if head.len() == 2
        && token_word(head.get(1)) == Some("animate_attached_noncreature_artifact_mana_value")
    {
        return Ok(Some(ability_definition(
            format!("static_{ordinal}"),
            proto::AbilityKind::Static,
            Vec::new(),
            vec![operation(
                "static_animate_attached_noncreature_artifact_mana_value",
                Vec::new(),
            )],
        )));
    }
    if token_word(head.get(1)) == Some("attached_grant_keyword") {
        if head.len() != 6
            || token_word(head.get(3)) != Some("card_type")
            || token_word(head.get(5)) != Some("cant_be_enchanted_by_other_auras")
        {
            return Err(invalid_at(
                &ability.span,
                "attached keyword Aura restriction requires a keyword, card type, and other-Aura exclusion",
            ));
        }
        let keyword = token_word(head.get(2))
            .ok_or_else(|| invalid_at(&ability.span, "attached keyword is required"))?;
        let card_type = token_word(head.get(4))
            .filter(|value| matches!(*value, "artifact" | "creature" | "enchantment" | "land"))
            .ok_or_else(|| invalid_at(&ability.span, "attached card type is unsupported"))?;
        return Ok(Some(ability_definition(
            format!("static_{ordinal}"),
            proto::AbilityKind::Static,
            Vec::new(),
            vec![operation(
                "static_attached_keyword_aura_restriction",
                vec![
                    keyword_value(keyword.to_owned()),
                    super::card_type_value(card_type.to_owned()),
                ],
            )],
        )));
    }
    if head.len() == 3
        && token_word(head.get(1)) == Some("attached_power_toughness_half_controller_basic_lands")
    {
        let land_type = token_word(head.get(2))
            .ok_or_else(|| invalid_at(&ability.span, "basic land type is required"))?;
        return Ok(Some(ability_definition(
            format!("static_{ordinal}"),
            proto::AbilityKind::Static,
            Vec::new(),
            vec![operation(
                "static_attached_power_toughness_half_controller_basic_lands",
                vec![subtype_value(land_type.to_owned())],
            )],
        )));
    }
    if token_word(head.get(1)) == Some("untap_maximum") {
        if token_word(head.get(2)) != Some("card_type") {
            return Err(invalid_at(
                &ability.span,
                "static untap maximum requires a card type and maximum",
            ));
        }
        let card_type = token_word(head.get(3))
            .ok_or_else(|| invalid_at(&ability.span, "untap maximum card type is required"))?;
        let maximum = token_integer(head.get(4))
            .filter(|maximum| *maximum == 1)
            .ok_or_else(|| invalid_at(&ability.span, "untap maximum currently requires one"))?;
        if !matches!(card_type, "artifact" | "creature" | "enchantment" | "land") {
            return Err(invalid_at(
                &ability.span,
                "untap maximum requires a permanent card type",
            ));
        }
        let source_condition = match head.as_slice() {
            [_, _, _, _, _] => "any",
            [_, _, _, _, _, while_source, condition]
                if token_word(Some(while_source)) == Some("while_source")
                    && token_word(Some(condition)) == Some("untapped") =>
            {
                "untapped"
            }
            _ => {
                return Err(invalid_at(
                    &ability.span,
                    "untap maximum accepts only an optional while_source untapped condition",
                ));
            }
        };
        return Ok(Some(ability_definition(
            format!("static_{ordinal}"),
            proto::AbilityKind::Static,
            Vec::new(),
            vec![operation(
                "static_untap_maximum",
                vec![
                    super::card_type_value(card_type.to_owned()),
                    integer_value(maximum),
                    rule_key_value(source_condition),
                ],
            )],
        )));
    }
    if token_word(head.get(1)) == Some("set_basic_land_type")
        && token_word(head.get(3)) == Some("where")
    {
        return parse_basic_land_type(ability, ordinal).map(Some);
    }
    if token_word(head.get(1)) == Some("protection_from") {
        return parse_protection(ability, ordinal).map(Some);
    }
    if head.len() != 4
        || token_word(head.get(1)) != Some("attack_unless_defender_controls")
        || token_word(head.get(2)) != Some("basic_land")
    {
        return Ok(None);
    }
    let land_type = token_word(head.get(3))
        .ok_or_else(|| invalid_at(&ability.span, "basic land type is required"))?;
    Ok(Some(ability_definition(
        format!("static_{ordinal}"),
        proto::AbilityKind::Static,
        Vec::new(),
        vec![operation(
            "static_attack_unless_defender_controls_basic_land",
            vec![subtype_value(land_type.to_owned())],
        )],
    )))
}

fn parse_rampage(
    ability: &Statement,
    ordinal: usize,
) -> Result<proto::AbilityDefinition, ComplianceError> {
    let amount = token_integer(ability.head.get(2))
        .filter(|amount| *amount > 0 && ability.head.len() == 3)
        .ok_or_else(|| invalid_at(&ability.span, "rampage requires one positive integer"))?;
    Ok(ability_definition(
        format!("static_{ordinal}"),
        proto::AbilityKind::Static,
        Vec::new(),
        vec![operation("static_rampage", vec![integer_value(amount)])],
    ))
}

fn parse_conditional_source_modifier(
    ability: &Statement,
    ordinal: usize,
) -> Result<Option<proto::AbilityDefinition>, ComplianceError> {
    let head = &ability.head;
    if head.len() != 8
        || token_word(head.get(1)) != Some("source_power_toughness")
        || token_word(head.get(4)) != Some("while")
        || token_word(head.get(5)) != Some("controller_controls")
        || token_word(head.get(6)) != Some("basic_land")
    {
        return Ok(None);
    }
    let power = token_integer(head.get(2))
        .ok_or_else(|| invalid_at(&ability.span, "power modifier is required"))?;
    let toughness = token_integer(head.get(3))
        .ok_or_else(|| invalid_at(&ability.span, "toughness modifier is required"))?;
    let land_type = token_word(head.get(7))
        .ok_or_else(|| invalid_at(&ability.span, "basic land type is required"))?;
    Ok(Some(ability_definition(
        format!("static_{ordinal}"),
        proto::AbilityKind::Static,
        Vec::new(),
        vec![operation(
            "static_source_power_toughness_while_controller_controls_basic_land",
            vec![
                integer_value(power),
                integer_value(toughness),
                subtype_value(land_type.to_owned()),
            ],
        )],
    )))
}

fn parse_selected_permanent_effects(
    ability: &Statement,
    ordinal: usize,
) -> Result<Option<proto::AbilityDefinition>, ComplianceError> {
    let head = &ability.head;
    if token_word(head.get(1)) != Some("selected_permanents") {
        return Ok(None);
    }
    let required = token_word(head.get(2))
        .filter(|value| matches!(*value, "artifact" | "creature" | "enchantment" | "land"))
        .ok_or_else(|| invalid_at(&ability.span, "selected permanents require one card type"))?;
    let mut operands = vec![super::card_type_value(required.to_owned())];
    let mut index = 3;
    if token_word(head.get(index)) == Some("excluding") {
        let excluded = token_word(head.get(index + 1))
            .filter(|value| matches!(*value, "artifact" | "creature" | "enchantment" | "land"))
            .ok_or_else(|| invalid_at(&ability.span, "excluded permanent type is unsupported"))?;
        operands.push(super::card_type_value(excluded.to_owned()));
        index += 2;
    } else {
        operands.push(rule_key_value("none"));
    }
    if token_word(head.get(index)) == Some("controlled_by_source") {
        operands.push(rule_key_value("source_controller"));
        index += 1;
    } else {
        operands.push(rule_key_value("any_controller"));
    }
    let source_state = match token_word(head.get(index)) {
        Some("while_source_untapped") => {
            index += 1;
            "untapped"
        }
        Some("while_source_tapped") => {
            index += 1;
            "tapped"
        }
        _ => "any",
    };
    operands.push(rule_key_value(source_state));
    if token_word(head.get(index)) == Some("color") {
        operands.push(color_value(color(
            token_word(head.get(index + 1)),
            ability,
        )?));
        index += 2;
    } else {
        operands.push(rule_key_value("any_color"));
    }
    if token_word(head.get(index)) != Some("effects") {
        return Err(invalid_at(
            &ability.span,
            "selected permanents require an effects list",
        ));
    }
    index += 1;
    let mut effect_count = 0;
    while index < head.len() {
        match token_word(head.get(index)) {
            Some("grant_keyword") => {
                let keyword = token_word(head.get(index + 1))
                    .ok_or_else(|| invalid_at(&ability.span, "selected keyword is required"))?;
                operands.extend([
                    rule_key_value("grant_keyword"),
                    keyword_value(keyword.to_owned()),
                ]);
                index += 2;
            }
            Some("cant_be_enchanted") => {
                index += 1;
                let source_exempt = token_word(head.get(index)) == Some("source_exempt");
                index += usize::from(source_exempt);
                let preserve_existing = token_word(head.get(index)) == Some("preserve_existing");
                index += usize::from(preserve_existing);
                operands.extend([
                    rule_key_value("aura_attachment"),
                    boolean_value(source_exempt),
                    boolean_value(preserve_existing),
                ]);
            }
            Some("cant_change_controller_to_other_players") => {
                operands.push(rule_key_value("controller_change_other_players"));
                index += 1;
            }
            Some("attack_cost_sacrifice_land") => {
                operands.push(rule_key_value("attack_cost_sacrifice_land"));
                index += 1;
            }
            _ => {
                return Err(invalid_at(
                    &ability.span,
                    "selected permanent effect is unsupported",
                ));
            }
        }
        effect_count += 1;
    }
    if effect_count == 0 {
        return Err(invalid_at(
            &ability.span,
            "selected permanents require at least one effect",
        ));
    }
    Ok(Some(ability_definition(
        format!("static_{ordinal}"),
        proto::AbilityKind::Static,
        Vec::new(),
        vec![operation("static_selected_permanent_effects", operands)],
    )))
}

fn parse_targeting_restriction(
    ability: &Statement,
    ordinal: usize,
) -> Result<Option<proto::AbilityDefinition>, ComplianceError> {
    let head = &ability.head;
    if token_word(head.get(1)) != Some("cant_be_targeted_by") {
        return Ok(None);
    }
    if token_word(head.get(2)) != Some("origin") {
        return Err(invalid_at(
            &ability.span,
            "targeting restriction requires an origin",
        ));
    }
    let origin = token_word(head.get(3))
        .filter(|origin| matches!(*origin, "spells" | "abilities" | "spells_or_abilities"))
        .ok_or_else(|| invalid_at(&ability.span, "targeting origin is unsupported"))?;
    if token_word(head.get(4)) != Some("source") || token_word(head.get(5)) != Some("card_types") {
        return Err(invalid_at(
            &ability.span,
            "targeting restriction requires source card types",
        ));
    }
    let where_index = head[6..]
        .iter()
        .position(|token| token_word(Some(token)) == Some("where"))
        .map(|index| index + 6)
        .ok_or_else(|| {
            invalid_at(
                &ability.span,
                "targeting restriction requires an affected subject",
            )
        })?;
    if where_index == 6
        || head.len() != where_index + 2
        || token_word(head.get(where_index + 1)) != Some("attached_creature")
    {
        return Err(invalid_at(
            &ability.span,
            "targeting subject must be attached_creature",
        ));
    }
    let mut operands = vec![rule_key_value(origin)];
    for token in &head[6..where_index] {
        let card_type = token_word(Some(token))
            .filter(|value| matches!(*value, "artifact" | "creature" | "enchantment" | "land"))
            .ok_or_else(|| invalid_at(&ability.span, "targeting source type is unsupported"))?;
        operands.push(super::card_type_value(card_type.to_owned()));
    }
    operands.push(rule_key_value("attached_creature"));
    Ok(Some(ability_definition(
        format!("static_{ordinal}"),
        proto::AbilityKind::Static,
        Vec::new(),
        vec![operation(
            "static_cant_be_targeted_by_permanent_types",
            operands,
        )],
    )))
}

fn parse_damage_interception(
    ability: &Statement,
    ordinal: usize,
) -> Result<Option<proto::AbilityDefinition>, ComplianceError> {
    let head = &ability.head;
    if token_word(head.get(1)) != Some("damage_interception") {
        return Ok(None);
    }
    let mut index = 2;
    if token_word(head.get(index)) != Some("outcome") {
        return Err(invalid_at(
            &ability.span,
            "static damage interception requires an outcome",
        ));
    }
    let outcome = token_word(head.get(index + 1))
        .filter(|value| {
            matches!(
                *value,
                "prevent" | "redirect_to_source" | "controller_life_floor"
            )
        })
        .ok_or_else(|| invalid_at(&ability.span, "static damage outcome is unsupported"))?;
    let mut operands = vec![rule_key_value(outcome)];
    index += 2;
    if outcome == "controller_life_floor" {
        if token_word(head.get(index)) != Some("minimum") {
            return Err(invalid_at(
                &ability.span,
                "controller life floor requires a positive minimum",
            ));
        }
        let minimum = token_integer(head.get(index + 1))
            .filter(|value| *value > 0)
            .ok_or_else(|| invalid_at(&ability.span, "life-floor minimum must be positive"))?;
        operands.push(integer_value(minimum));
        index += 2;
    }
    if token_word(head.get(index)) != Some("source") {
        return Err(invalid_at(
            &ability.span,
            "static damage interception requires a source selector",
        ));
    }
    let source_kind = token_word(head.get(index + 1))
        .filter(|value| matches!(*value, "any" | "card_types" | "subtype"))
        .ok_or_else(|| invalid_at(&ability.span, "static damage source is unsupported"))?;
    operands.push(rule_key_value(source_kind));
    index += 2;
    match source_kind {
        "any" => {}
        "subtype" => {
            let subtype = token_word(head.get(index))
                .ok_or_else(|| invalid_at(&ability.span, "damage-source subtype is required"))?;
            operands.push(subtype_value(subtype.to_owned()));
            index += 1;
        }
        "card_types" => {
            let start = index;
            while index < head.len() && token_word(head.get(index)) != Some("recipient") {
                let card_type = token_word(head.get(index))
                    .filter(|value| {
                        matches!(*value, "artifact" | "creature" | "enchantment" | "land")
                    })
                    .ok_or_else(|| {
                        invalid_at(&ability.span, "damage-source card type is unsupported")
                    })?;
                operands.push(super::card_type_value(card_type.to_owned()));
                index += 1;
            }
            if index == start {
                return Err(invalid_at(
                    &ability.span,
                    "damage-source card types cannot be empty",
                ));
            }
        }
        _ => unreachable!("source kind was validated"),
    }
    if token_word(head.get(index)) != Some("recipient") {
        return Err(invalid_at(
            &ability.span,
            "static damage interception requires a recipient",
        ));
    }
    let recipient = token_word(head.get(index + 1))
        .filter(|value| {
            matches!(
                *value,
                "source" | "attached_object" | "source_and_band" | "controller"
            )
        })
        .ok_or_else(|| invalid_at(&ability.span, "static damage recipient is unsupported"))?;
    operands.push(rule_key_value(recipient));
    index += 2;
    if token_word(head.get(index)) != Some("condition") {
        return Err(invalid_at(
            &ability.span,
            "static damage interception requires a condition",
        ));
    }
    let condition = token_word(head.get(index + 1))
        .filter(|value| matches!(*value, "always" | "attacking" | "untapped"))
        .ok_or_else(|| invalid_at(&ability.span, "static damage condition is unsupported"))?;
    if index + 2 != head.len() {
        return Err(invalid_at(
            &ability.span,
            "static damage interception has unexpected trailing operands",
        ));
    }
    operands.push(rule_key_value(condition));
    Ok(Some(ability_definition(
        format!("static_{ordinal}"),
        proto::AbilityKind::Static,
        Vec::new(),
        vec![operation("static_damage_interception", operands)],
    )))
}

fn parse_simple_no_operand_static(
    ability: &Statement,
    ordinal: usize,
) -> Option<proto::AbilityDefinition> {
    if ability.head.len() != 2 {
        return None;
    }
    let operation_key = match token_word(ability.head.get(1))? {
        "enters_tapped" => "enters_tapped",
        "as_enters_choose_opponent" => "enters_choose_opponent",
        "redirect_unblocked_combat_damage_to_self" => {
            "static_redirect_unblocked_combat_damage_to_self"
        }
        "players_skip_untap_steps" => "static_players_skip_untap_steps",
        "may_choose_not_to_untap_source" => "static_may_choose_not_to_untap_source",
        "optional_skip_turn_while_tapped" => "static_optional_skip_turn_while_tapped",
        "optional_skip_draw_during_draw_step" => "static_optional_skip_draw_during_draw_step",
        "maximum_hand_size_unlimited" => {
            return Some(ability_definition(
                format!("static_{ordinal}"),
                proto::AbilityKind::Static,
                Vec::new(),
                vec![operation(
                    "static_maximum_hand_size",
                    vec![
                        rule_key_value("source_controller"),
                        rule_key_value("unlimited"),
                    ],
                )],
            ));
        }
        "effect_discard_may_topdeck" => "static_effect_discard_may_topdeck",
        "cant_lose_for_life_total" => "static_cant_lose_for_life_total",
        "replace_life_gain_with_draw" => "static_replace_life_gain_with_draw",
        "enters_lose_controller_life_total" => "enters_lose_controller_life_total",
        _ => return None,
    };
    Some(ability_definition(
        format!("static_{ordinal}"),
        proto::AbilityKind::Static,
        Vec::new(),
        vec![operation(operation_key, Vec::new())],
    ))
}

fn parse_maximum_hand_size(
    ability: &Statement,
    ordinal: usize,
) -> Result<Option<proto::AbilityDefinition>, ComplianceError> {
    if token_word(ability.head.get(1)) != Some("maximum_hand_size") {
        return Ok(None);
    }
    if ability.head.len() != 4 {
        return Err(invalid_at(
            &ability.span,
            "maximum hand size requires a player and nonnegative integer maximum",
        ));
    }
    let player = token_word(ability.head.get(2))
        .filter(|value| matches!(*value, "source_controller" | "chosen_player"))
        .ok_or_else(|| invalid_at(&ability.span, "maximum hand size player is unsupported"))?;
    let maximum = token_integer(ability.head.get(3))
        .filter(|value| *value >= 0)
        .ok_or_else(|| invalid_at(&ability.span, "maximum hand size must be nonnegative"))?;
    Ok(Some(ability_definition(
        format!("static_{ordinal}"),
        proto::AbilityKind::Static,
        Vec::new(),
        vec![operation(
            "static_maximum_hand_size",
            vec![rule_key_value(player), integer_value(maximum)],
        )],
    )))
}

fn parse_chosen_basic_land_type(
    ability: &Statement,
    ordinal: usize,
) -> Option<proto::AbilityDefinition> {
    let (operation_key, operands) = match ability.head.as_slice() {
        [_, choice] if token_word(Some(choice)) == Some("as_enters_choose_basic_land_type") => {
            ("enters_choose_basic_land_type", Vec::new())
        }
        [_, effect, chosen]
            if token_word(Some(effect)) == Some("attached_basic_land_type")
                && token_word(Some(chosen)) == Some("chosen") =>
        {
            (
                "static_attached_chosen_basic_land_type",
                vec![rule_key_value("chosen")],
            )
        }
        _ => return None,
    };
    Some(ability_definition(
        format!("static_{ordinal}"),
        proto::AbilityKind::Static,
        Vec::new(),
        vec![operation(operation_key, operands)],
    ))
}

fn parse_cost_modifier(
    ability: &Statement,
    ordinal: usize,
) -> Result<proto::AbilityDefinition, ComplianceError> {
    let head = &ability.head;
    let (operation_key, operands) = match token_word(head.get(1)) {
        Some("morph_cost_increase") if head.len() == 3 => {
            let generic = token_integer(head.get(2))
                .filter(|value| *value > 0)
                .ok_or_else(|| invalid_at(&ability.span, "morph cost increase must be positive"))?;
            ("static_morph_cost_increase", vec![integer_value(generic)])
        }
        Some("spell_cost_increase") if head.len() == 4 => {
            let color = color(token_word(head.get(2)), ability)?;
            let generic = token_integer(head.get(3))
                .filter(|value| *value > 0)
                .ok_or_else(|| invalid_at(&ability.span, "spell cost increase must be positive"))?;
            (
                "static_spell_cost_increase",
                vec![color_value(color), integer_value(generic)],
            )
        }
        Some("activated_ability_cost_increase") if head.len() == 5 => {
            let color = color(token_word(head.get(2)), ability)?;
            let permanent_type = token_word(head.get(3))
                .filter(|value| matches!(*value, "artifact" | "creature" | "enchantment" | "land"))
                .ok_or_else(|| {
                    invalid_at(&ability.span, "cost increase card type is unsupported")
                })?;
            let generic = token_integer(head.get(4))
                .filter(|value| *value > 0)
                .ok_or_else(|| {
                    invalid_at(
                        &ability.span,
                        "activated-ability cost increase must be positive",
                    )
                })?;
            (
                "static_activated_ability_cost_modifier",
                vec![
                    rule_key_value("any"),
                    color_value(color),
                    super::card_type_value(permanent_type.to_owned()),
                    rule_key_value("increase"),
                    integer_value(generic),
                    integer_value(0),
                    rule_key_value("any"),
                    rule_key_value("any"),
                ],
            )
        }
        Some("activated_ability_cost_modifier") if matches!(head.len(), 8..=10) => {
            let relation = token_word(head.get(2))
                .filter(|value| matches!(*value, "any" | "attached"))
                .ok_or_else(|| {
                    invalid_at(&ability.span, "cost modifier relation is unsupported")
                })?;
            let color = token_word(head.get(3))
                .filter(|value| {
                    matches!(*value, "any" | "white" | "blue" | "black" | "red" | "green")
                })
                .ok_or_else(|| invalid_at(&ability.span, "cost modifier color is unsupported"))?;
            let permanent_type = token_word(head.get(4))
                .filter(|value| matches!(*value, "artifact" | "creature" | "enchantment" | "land"))
                .ok_or_else(|| {
                    invalid_at(&ability.span, "cost modifier card type is unsupported")
                })?;
            let modification = token_word(head.get(5))
                .filter(|value| matches!(*value, "increase" | "reduce"))
                .ok_or_else(|| {
                    invalid_at(&ability.span, "cost modifier operation is unsupported")
                })?;
            let amount = token_integer(head.get(6))
                .filter(|value| *value > 0)
                .ok_or_else(|| {
                    invalid_at(&ability.span, "cost modifier amount must be positive")
                })?;
            let minimum = token_integer(head.get(7))
                .filter(|value| *value >= 0)
                .ok_or_else(|| {
                    invalid_at(&ability.span, "cost modifier minimum must be nonnegative")
                })?;
            let target_relation = token_word(head.get(8)).unwrap_or("any");
            if !matches!(target_relation, "any" | "targets_source") {
                return Err(invalid_at(
                    &ability.span,
                    "cost modifier target relation is unsupported",
                ));
            }
            let ability_filter = token_word(head.get(9)).unwrap_or("any");
            if !matches!(ability_filter, "any" | "equip") {
                return Err(invalid_at(
                    &ability.span,
                    "cost modifier ability filter is unsupported",
                ));
            }
            (
                "static_activated_ability_cost_modifier",
                vec![
                    rule_key_value(relation),
                    rule_key_value(color),
                    super::card_type_value(permanent_type.to_owned()),
                    rule_key_value(modification),
                    integer_value(amount),
                    integer_value(minimum),
                    rule_key_value(target_relation),
                    rule_key_value(ability_filter),
                ],
            )
        }
        Some("spell_cost_increase") => {
            return Err(invalid_at(
                &ability.span,
                "spell cost increase requires a color and positive generic amount",
            ));
        }
        Some("morph_cost_increase") => {
            return Err(invalid_at(
                &ability.span,
                "morph cost increase requires a positive generic amount",
            ));
        }
        Some("activated_ability_cost_increase") => {
            return Err(invalid_at(
                &ability.span,
                "activated-ability cost increase requires a color, card type, and positive generic amount",
            ));
        }
        Some("activated_ability_cost_modifier") => {
            return Err(invalid_at(
                &ability.span,
                "activated-ability cost modifier requires relation, color, card type, operation, positive amount, and nonnegative minimum",
            ));
        }
        _ => unreachable!("cost-increase operation was prefiltered"),
    };
    Ok(ability_definition(
        format!("static_{ordinal}"),
        proto::AbilityKind::Static,
        Vec::new(),
        vec![operation(operation_key, operands)],
    ))
}

fn attached_attack_haste(ability: &Statement, ordinal: usize) -> Option<proto::AbilityDefinition> {
    let head = &ability.head;
    (head.len() == 4
        && token_word(head.get(1)) == Some("attached_can_attack_as_though_haste")
        && token_word(head.get(2)) == Some("card_type")
        && token_word(head.get(3)) == Some("creature"))
    .then(|| {
        ability_definition(
            format!("static_{ordinal}"),
            proto::AbilityKind::Static,
            Vec::new(),
            vec![operation(
                "static_attached_can_attack_as_though_haste",
                vec![super::card_type_value("creature".to_owned())],
            )],
        )
    })
}

fn parse_animate_basic_land(
    ability: &Statement,
    ordinal: usize,
) -> Result<proto::AbilityDefinition, ComplianceError> {
    let head = &ability.head;
    let land_type = token_word(head.get(2))
        .ok_or_else(|| invalid_at(&ability.span, "basic land type is required"))?;
    let power = token_integer(head.get(3))
        .ok_or_else(|| invalid_at(&ability.span, "animated land power must be an integer"))?;
    let toughness = token_integer(head.get(4))
        .ok_or_else(|| invalid_at(&ability.span, "animated land toughness must be an integer"))?;
    let mut operands = vec![
        subtype_value(land_type.to_owned()),
        integer_value(power),
        integer_value(toughness),
    ];
    match head.as_slice() {
        [_, _, _, _, _] => {}
        [_, _, _, _, _, color_token, color_name]
            if token_word(Some(color_token)) == Some("color") =>
        {
            operands.push(color_value(color(token_word(Some(color_name)), ability)?));
        }
        _ => {
            return Err(invalid_at(
                &ability.span,
                "animated basic land requires a type, power, toughness, and optional color",
            ));
        }
    }
    Ok(ability_definition(
        format!("static_{ordinal}"),
        proto::AbilityKind::Static,
        Vec::new(),
        vec![operation("static_animate_basic_land", operands)],
    ))
}

fn parse_basic_land_type(
    ability: &Statement,
    ordinal: usize,
) -> Result<proto::AbilityDefinition, ComplianceError> {
    let head = &ability.head;
    let land_type = token_word(head.get(2))
        .ok_or_else(|| invalid_at(&ability.span, "basic land type is required"))?;
    let mut operands = vec![subtype_value(land_type.to_owned())];
    match head.len() {
        5 if token_word(head.get(4)) == Some("attached_land") => {
            operands.push(rule_key_value("attached_land"));
        }
        6 if token_word(head.get(4)) == Some("land_subtype") => {
            let subtype = token_word(head.get(5))
                .ok_or_else(|| invalid_at(&ability.span, "land subtype is required"))?;
            operands.extend([
                rule_key_value("land_subtype"),
                subtype_value(subtype.to_owned()),
            ]);
        }
        _ => {
            return Err(invalid_at(
                &ability.span,
                "basic land type change requires an attached land or land subtype selector",
            ));
        }
    }
    Ok(ability_definition(
        format!("static_{ordinal}"),
        proto::AbilityKind::Static,
        Vec::new(),
        vec![operation("static_basic_land_type", operands)],
    ))
}

fn parse_protection(
    ability: &Statement,
    ordinal: usize,
) -> Result<proto::AbilityDefinition, ComplianceError> {
    if ability.head.len() == 3 && token_word(ability.head.get(2)) == Some("artifacts") {
        return Ok(ability_definition(
            format!("static_{ordinal}"),
            proto::AbilityKind::Static,
            Vec::new(),
            vec![operation("static_protection_from_artifacts", Vec::new())],
        ));
    }
    if token_word(ability.head.get(2)) != Some("color") {
        return Err(invalid_at(
            &ability.span,
            "static protection requires an explicit color domain and color",
        ));
    }
    let color = color(token_word(ability.head.get(3)), ability)?;
    let (operation_key, operands) = match ability.head.as_slice() {
        [_, _, _, _] => ("static_protection_from_color", vec![color_value(color)]),
        [_, _, _, _, where_token, attached, exemption, value]
            if token_word(Some(where_token)) == Some("where")
                && token_word(Some(attached)) == Some("attached_creature")
                && token_word(Some(exemption)) == Some("source_attachment_exempt") =>
        {
            let source_attachment_exempt = match token_word(Some(value)) {
                Some("true") => true,
                Some("false") => false,
                _ => {
                    return Err(invalid_at(
                        &ability.span,
                        "source attachment exemption must be true or false",
                    ));
                }
            };
            (
                "static_attached_protection_from_color",
                vec![color_value(color), boolean_value(source_attachment_exempt)],
            )
        }
        _ => {
            return Err(invalid_at(
                &ability.span,
                "static protection requires a color or an attached-creature source exemption",
            ));
        }
    };
    Ok(ability_definition(
        format!("static_{ordinal}"),
        proto::AbilityKind::Static,
        Vec::new(),
        vec![operation(operation_key, operands)],
    ))
}
