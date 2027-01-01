use crate::{
    AbilityDefinition, AbilitySource, AbilityZone, DefinitionCatalog, ManaColor, NumberExpr,
    TargetPredicate, TriggerControllerScope, TriggerEventKind,
};
use vizier_rules::{
    ActionKind, MAXIMUM_BOUNDED_ITEMS, Operation, ProgramKind, ProposalKind, QueryKind, RegionKind,
    ResourceSequenceKind, ValueType,
};

use super::decode::ProgramDecoder;
use super::decode_support::operations_contain_action;
use super::fragments::{
    TokenBuilder, ability_activation_prefix, activation_suffix, append_subtypes,
    counter_indefinite_article, effect_recipient, object_subject, target_phrase,
    target_zone_card_phrase,
};
use super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken, TermCase};
#[path = "misc_attached_object_token_trigger_render.rs"]
mod attached_object_token_trigger;
pub(super) use attached_object_token_trigger::append_damage_prefix as append_combat_damage_token_prefix;
#[path = "misc_token_banding_render.rs"]
mod token_banding;
#[cfg(test)]
#[path = "misc_token_colors_tests.rs"]
pub(crate) mod token_colors_tests;
#[path = "misc_token_render.rs"]
mod token_render;
pub(super) use token_render::append_token_body;

pub(super) fn render_tapped_choice(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one tapped-state target group",
        ));
    };
    ProgramDecoder::new(resolution_program(catalog, ability)?)?.choose_tapped_state()?;
    let mut output = TokenBuilder::default();
    if ability.activation.is_some() {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    output.text("You may tap or untap target ");
    output.extend(target_phrase(catalog, target)?);
    output.text(".");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

pub(super) fn render_card_name_reveal_top_card(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let damage =
        ProgramDecoder::new(resolution_program(catalog, ability)?)?.card_name_reveal_top_card()?;
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one card-name target group",
        ));
    };
    if target.predicate != TargetPredicate::Player {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "card-name player target",
        ));
    }
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Target ");
    output.extend(target_phrase(catalog, target)?);
    output.text(" chooses a card name, then reveals the top card of their library. If that card has the chosen name, that player puts it into their hand.");
    if let Some(damage) = damage {
        output.text(" Otherwise, they put it into their graveyard and ");
        output.extend(object_subject(catalog, face, false));
        output.text(format!(" deals {damage} damage to them."));
    } else {
        output.text(" If it doesn't, the player puts it into their graveyard.");
    }
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

pub(super) fn render_source_color_choice(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    ProgramDecoder::new(resolution_program(catalog, ability)?)?.source_color_choice()?;
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Put a ");
    output.token(RulesTextToken::Counter(crate::CounterKind::Sleight));
    output.text(" on ");
    output.extend(object_subject(catalog, face, false));
    output.text(" and choose a color. X is the number of ");
    output.token(RulesTextToken::Counter(crate::CounterKind::Sleight));
    output.text("s on ");
    output.extend(object_subject(catalog, face, false));
    output.text(".");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

pub(super) fn render_linked_exile_group(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one linked-exile target group",
        ));
    };
    let decoder = ProgramDecoder::new(resolution_program(catalog, ability)?)?;
    let [recipient, mode] = decoder.unique_action(ActionKind::ManageLinkedExile)? else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "linked-exile group operand",
        ));
    };
    if vizier_rules::LinkedExileProcedureKind::from_operand(decoder.integer(*mode)?)
        != Some(
            vizier_rules::LinkedExileProcedureKind::RetainTargetAndAurasUntilSourceLeavesOrUntaps,
        )
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "linked-exile group mode",
        ));
    }
    decoder.require_validated_target(*recipient)?;
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Exile target ");
    output.extend(target_phrase(catalog, target)?);
    output.text(" and all Auras attached to it. Note the number and kind of counters that were on that creature. When ");
    output.extend(object_subject(catalog, face, false));
    output.text(" leaves the battlefield or becomes untapped, return that exiled card to the battlefield under its owner's control tapped with the noted number and kind of counters on it. If you do, return the other exiled cards to the battlefield under their owner's control attached to that permanent.");
    Ok(output.finish())
}

pub(super) fn render_linked_exile_until_source_leaves(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one linked-exile target",
        ));
    };
    let decoder = ProgramDecoder::new(resolution_program(catalog, ability)?)?;
    let [recipient, mode] = decoder.unique_action(ActionKind::ManageLinkedExile)? else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "linked-exile target",
        ));
    };
    if vizier_rules::LinkedExileProcedureKind::from_operand(decoder.integer(*mode)?)
        != Some(vizier_rules::LinkedExileProcedureKind::RetainTarget)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "linked-exile target mode",
        ));
    }
    decoder.require_validated_target(*recipient)?;
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Exile target ");
    output.extend(target_phrase(catalog, target)?);
    output.text(".");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

#[path = "misc_token_attached_trigger_render.rs"]
mod attached_token_trigger;
#[path = "misc_token_creation_render.rs"]
mod token_creation;
pub(super) use token_creation::append_creation as append_token_creation_with_entry;
pub(super) use token_creation::{render_entry_or_death_group, render_token_creation};

#[derive(Clone, Copy)]
pub(super) enum TokenQuantity {
    Fixed(i64),
    AnnouncedX,
    Chosen,
    ObjectManaValue,
    SourcePower,
}

pub(super) fn append_token_creation(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    source: AbilitySource<'_>,
    count: TokenQuantity,
    token: &crate::TokenDefinition,
    name_token: bool,
    capitalized: bool,
) -> Result<bool, RulesTextErrorKind> {
    output.text(if capitalized { "Create " } else { "create " });
    token_render::append_token_body(output, catalog, source, count, token, name_token)
}

fn require_sacrificed_creature_cost(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<(), RulesTextErrorKind> {
    let creature = catalog.registries.card_types.id_for("Creature").ok_or(
        RulesTextErrorKind::MissingSemanticToken(super::SemanticTokenKind::CardType),
    )?;
    let [cost] = ability.additional_costs.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one sacrificed creature additional cost",
        ));
    };
    let is_creature = match cost {
        crate::AdditionalCostDefinition::SacrificePermanent(predicate) => match predicate {
            TargetPredicate::PermanentTypes(types) => types == &[creature],
            TargetPredicate::PermanentTypeColors { card_types, .. } => card_types == &[creature],
            _ => false,
        },
        _ => false,
    };
    is_creature
        .then_some(())
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "sacrificed creature additional cost",
        ))
}

pub(super) fn append_token_characteristics(
    output: &mut TokenBuilder,
    token: &crate::TokenDefinition,
) {
    if let (Some(power), Some(toughness)) = (&token.power, &token.toughness) {
        output.token(number(power.clone(), NumberStyle::Digits));
        output.text("/");
        output.token(number(toughness.clone(), NumberStyle::Digits));
        output.text(" ");
    }
    let colors = if token.printed_colors.is_empty() {
        [
            ManaColor::White,
            ManaColor::Blue,
            ManaColor::Black,
            ManaColor::Red,
            ManaColor::Green,
        ]
        .into_iter()
        .filter(|color| token.colors.contains(*color))
        .collect::<Vec<_>>()
    } else {
        token.printed_colors.clone()
    };
    if colors.is_empty() {
        output.text("colorless ");
    } else {
        let color_count = colors.len();
        for (index, color) in colors.into_iter().enumerate() {
            if index > 0 {
                output.text(if index + 1 == color_count {
                    if color_count > 2 { ", and " } else { " and " }
                } else {
                    ", "
                });
            }
            output.token(RulesTextToken::Color(color, TermCase::Lowercase));
        }
        output.text(" ");
    }
    for subtype in &token.type_line.subtypes {
        output.token(RulesTextToken::Subtype(*subtype, TermCase::Canonical));
        output.text(" ");
    }
    for card_type in &token.type_line.card_types {
        output.token(RulesTextToken::CardType(*card_type, TermCase::Lowercase));
        output.text(" ");
    }
}

pub(super) fn render_library_search(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    ProgramDecoder::new(resolution_program(catalog, ability)?)?.search_library_to_hand()?;
    Ok(vec![RulesTextToken::Text(
        "Search your library for a card, put that card into your hand, then shuffle.".to_owned(),
    )])
}

pub(super) fn render_target_library_exile(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [target_group] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one target-player group",
        ));
    };
    if !matches!(
        target_group.predicate,
        TargetPredicate::Player | TargetPredicate::OpponentPlayer
    ) {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "target-player predicate",
        ));
    }
    let program = resolution_program(catalog, ability)?;
    let [target, controller] = program.parameters.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "target-library-exile parameters",
        ));
    };
    let [
        Operation::ValidateTarget {
            target: validated,
            target_spec: 1,
        },
        Operation::Query {
            out: target_player,
            kind: vizier_rules::QueryKind::TargetController,
            inputs: target_query_inputs,
        },
        Operation::ResolveRegion {
            out: library,
            kind: RegionKind::Library,
            owner: Some(library_owner),
        },
        Operation::ResolveRegion {
            out: exile,
            kind: RegionKind::Exile,
            owner: None,
        },
        Operation::ConstInt {
            out: count_register,
            value: count,
        },
        Operation::ApplyAction {
            kind: ActionKind::SearchRegion,
            inputs: action_inputs,
            item_bound,
            continuation_slot: Some(0),
        },
        Operation::ApplyAction {
            kind: ActionKind::ShuffleLibrary,
            inputs: shuffle_inputs,
            continuation_slot: None,
            item_bound: shuffle_bound,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "target-library-exile operations",
        ));
    };
    if target.value_type != ValueType::Target
        || controller.value_type != ValueType::Player
        || validated != target
        || target_query_inputs.as_slice() != [*target]
        || library_owner != target_player
        || action_inputs.as_slice()
            != [
                *target_player,
                *controller,
                *library,
                *exile,
                *count_register,
            ]
        || shuffle_inputs.as_slice() != [*target_player]
        || *item_bound != MAXIMUM_BOUNDED_ITEMS
        || *shuffle_bound != MAXIMUM_BOUNDED_ITEMS
        || *count <= 0
        || *count > i64::from(MAXIMUM_BOUNDED_ITEMS)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "target-library-exile operands",
        ));
    }
    let mut output = TokenBuilder::default();
    if ability.activation.is_some() {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    output.text("Search target ");
    output.extend(target_phrase(catalog, target_group)?);
    output.text("'s library for ");
    output.token(number(NumberExpr::Constant(*count), NumberStyle::Word));
    output.text(" cards and exile them. Then that player shuffles.");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

pub(super) fn render_target_hand_exchange_search(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one target-opponent group",
        ));
    };
    if target.predicate != TargetPredicate::OpponentPlayer {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "target-opponent predicate",
        ));
    }
    ProgramDecoder::new(resolution_program(catalog, ability)?)?.target_hand_exchange_search()?;
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Target opponent puts the cards from their hand on top of their library. Search that player's library for that many cards. That player puts those cards into their hand, then shuffles.");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

pub(super) fn render_library(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if ability.targets.is_empty() {
        render_library_search(catalog, face, ability)
    } else {
        render_target_library_exile(catalog, face, ability)
    }
}

fn render_linked_exile_payment(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = resolution_program(catalog, ability)?;
    if program.parameters.len() != 4
        || program.parameters[0].value_type != ValueType::Object
        || program.parameters[1].value_type != ValueType::Object
        || program.parameters[2].value_type != ValueType::Player
        || program.parameters[3].value_type != ValueType::Int
        || !program.operations.iter().any(|operation| {
            matches!(
                operation,
                Operation::ConstCapturedRule {
                    value: vizier_rules::CapturedRuleKind::RememberLinkedExilePayment,
                    ..
                }
            )
        })
        || !program.operations.iter().any(|operation| {
            matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::CreateRuleEffect,
                    ..
                }
            )
        })
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "linked exile-payment program",
        ));
    }
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("You may exile a nonland card from your hand. You may cast that card for as long as it remains exiled. Put a charge counter on this artifact and note the type and amount of mana spent to pay this activation cost.");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

fn render_linked_mana_restore(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = resolution_program(catalog, ability)?;
    if program.parameters.len() != 2
        || program.parameters[0].value_type != ValueType::Player
        || program.parameters[1].value_type != ValueType::Object
        || !ability
            .activation
            .as_ref()
            .is_some_and(|activation| activation.is_mana_ability)
        || !program.operations.iter().any(|operation| {
            matches!(
                operation,
                Operation::ConstCapturedRule {
                    value: vizier_rules::CapturedRuleKind::RestoreLinkedExilePayment,
                    ..
                }
            )
        })
        || !program.operations.iter().any(|operation| {
            matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::CreateRuleEffect,
                    ..
                }
            )
        })
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "linked mana-restore program",
        ));
    }
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Add this artifact's last noted type and amount of mana. Spend this mana only to cast the last card exiled with this artifact.");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

pub(super) fn render_linked_exile_mana(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = resolution_program(catalog, ability)?;
    if program.operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::ConstCapturedRule {
                value: vizier_rules::CapturedRuleKind::RememberLinkedExilePayment,
                ..
            }
        )
    }) {
        render_linked_exile_payment(catalog, face, ability)
    } else {
        render_linked_mana_restore(catalog, face, ability)
    }
}

pub(super) fn render_library_search_to_battlefield(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    ProgramDecoder::new(resolution_program(catalog, ability)?)?.search_library_to_battlefield()?;
    let Some(choice) = ability.resolution_object_choice.as_ref() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "filtered library search choice",
        ));
    };
    let TargetPredicate::ZoneCards {
        zone,
        card_types,
        required_supertypes,
        required_subtypes,
    } = &choice.predicate
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "filtered library search predicate",
        ));
    };
    let [subtype] = required_subtypes.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one searched card subtype",
        ));
    };
    if *zone != AbilityZone::Library
        || choice.minimum != 0
        || choice.maximum != 1
        || !required_supertypes.is_empty()
        || !card_types.is_empty()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "filtered library search bounds",
        ));
    }
    let name = catalog.registries.subtypes.get(*subtype).ok_or(
        RulesTextErrorKind::InvalidProgramShape("registered searched subtype"),
    )?;
    let mut output = TokenBuilder::default();
    output.text("Search your library for ");
    output.text(super::fragments::indefinite_article_for_text(
        &name.external_id,
    ));
    append_subtypes(&mut output, required_subtypes, " or ");
    output.text(" card, put that card onto the battlefield, then shuffle.");
    Ok(output.finish())
}

pub(super) fn render_creature_library_search(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    ProgramDecoder::new(resolution_program(catalog, ability)?)?.search_library_to_hand()?;
    let creature = catalog.registries.card_types.id_for("Creature").ok_or(
        RulesTextErrorKind::InvalidProgramShape("creature card type"),
    )?;
    let Some(choice) = ability.resolution_object_choice.as_ref() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "creature library search choice",
        ));
    };
    if choice.predicate
        != (TargetPredicate::ZoneCards {
            zone: AbilityZone::Library,
            card_types: vec![creature],
            required_supertypes: Vec::new(),
            required_subtypes: Vec::new(),
        })
        || choice.minimum != 0
        || choice.maximum != 1
        || !choice.reveal
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "creature library search choice",
        ));
    }
    Ok(vec![RulesTextToken::Text(
        "Search your library for a creature card, reveal it, put it into your hand, then shuffle."
            .to_owned(),
    )])
}

pub(super) fn render_creature_library_search_with_sacrifice(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let creature = catalog.registries.card_types.id_for("Creature").ok_or(
        RulesTextErrorKind::InvalidProgramShape("creature card type"),
    )?;
    if ability.additional_costs.as_slice()
        != [crate::AdditionalCostDefinition::SacrificePermanent(
            TargetPredicate::PermanentTypes(vec![creature]),
        )]
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "creature sacrifice additional cost",
        ));
    }
    let mut output = TokenBuilder::default();
    output.text("As an additional cost to cast this spell, sacrifice a creature.\n");
    output.extend(render_creature_library_search(catalog, face, ability)?);
    Ok(output.finish())
}

pub(super) fn render_hand_reset(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = resolution_program(catalog, ability)?;
    if let Some(vizier_rules::HandRestockPlan::DiscardControllerHand { bonus_draws }) =
        vizier_rules::hand_restock_plan(program)
    {
        if !matches!(
            (ability.kind, &ability.activation),
            (crate::AbilityKind::Spell, None) | (crate::AbilityKind::Activated, Some(_))
        ) || ability.trigger.is_some()
            || !ability.targets.is_empty()
            || ability.mode_choice.is_some()
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "controller discard restock ability",
            ));
        }
        let mut output = TokenBuilder::default();
        if ability.activation.is_some() {
            output.extend(ability_activation_prefix(catalog, face, ability)?);
        }
        output.text("Discard all the cards in your hand, then draw that many cards");
        if bonus_draws != 0 {
            output.text(" plus ");
            output.token(number(
                NumberExpr::Constant(i64::from(bonus_draws)),
                NumberStyle::Word,
            ));
        }
        output.text(".");
        if let Some(activation) = &ability.activation {
            output.extend(activation_suffix(catalog, face, activation));
        }
        return Ok(output.finish());
    }
    let (shuffled, amount) = ProgramDecoder::new(program)?.hand_reset()?;
    let mut output = TokenBuilder::default();
    output.text("Each player ");
    output.text(if shuffled {
        "shuffles their hand and graveyard into their library, then draws "
    } else {
        "discards their hand, then draws "
    });
    output.token(number(NumberExpr::Constant(amount), NumberStyle::Word));
    output.text(" cards.");
    Ok(output.finish())
}

pub(super) fn render_optional_draw_trigger(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "optional draw trigger",
        ))?;
    let Some(TargetPredicate::SpellTypes(types)) = &trigger.object_filter else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "spell-type trigger filter",
        ));
    };
    let [card_type] = types.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one spell trigger card type",
        ));
    };
    if trigger.event != TriggerEventKind::SpellCast
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || ProgramDecoder::new(resolution_program(catalog, ability)?)?.optional_draw()? != 1
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "controller optional single-card draw trigger",
        ));
    }
    let mut output = TokenBuilder::default();
    output.text("Whenever you cast an ");
    output.token(RulesTextToken::CardType(*card_type, TermCase::Lowercase));
    output.text(" spell, you may draw a card.");
    Ok(output.finish())
}

pub(super) fn render_look_at_hand_and_choose_discard(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let decoder = ProgramDecoder::new(resolution_program(catalog, ability)?)?;
    let [player, chooser, count] = decoder.action(ActionKind::TargetHandDiscardByChooser)? else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "counted chosen-discard action",
        ));
    };
    decoder.require_validated_target(*player)?;
    decoder.require_player_parameter(*chooser)?;
    let mut output = TokenBuilder::default();
    output.text("Look at target player's hand and choose ");
    output.token(number(decoder.number(*count)?, NumberStyle::Digits));
    output.text(" cards from it. That player discards those cards.");
    Ok(output.finish())
}

pub(super) fn render_draw_then_put_chosen_on_library(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let decoder = ProgramDecoder::new(resolution_program(catalog, ability)?)?;
    let [player, draw, put] = decoder.action(ActionKind::LibraryTopChoiceAfterDraw)? else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "draw-then-put-on-library action",
        ));
    };
    decoder.require_player_parameter(*player)?;
    let activation = ability.activation.as_ref();
    let mut output = TokenBuilder::default();
    if ability.activation.is_some() {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    output.text("Draw ");
    append_card_count(&mut output, decoder.integer(*draw)?);
    output.text(", then put ");
    let put_count = decoder.integer(*put)?;
    append_card_count(&mut output, put_count);
    output.text(" from your hand on top of your library");
    if put_count != 1 {
        output.text(" in any order");
    }
    output.text(".");
    if let Some(activation) = activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

include!("misc_render_card_flow.rs");

pub(super) fn render_each_player_fractional_resources(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = resolution_program(catalog, ability)?;
    let decoder = ProgramDecoder::new(program)?;
    let [players, mode, divisor, controller] =
        decoder.action(ActionKind::EachPlayerResourceSequence)?
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "fractional player resource action",
        ));
    };
    let selects_every_player = program.operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::Select {
                out,
                selector: vizier_rules::SelectorKind::PlayersInTurnOrder,
                inputs,
                ..
            } if *out == *players && inputs.is_empty()
        )
    });
    let fraction = fraction_word(decoder.integer(*divisor)?);
    let (Some(fraction), true, true, true) = (
        fraction,
        selects_every_player,
        matches!(
            ResourceSequenceKind::from_operands(
                decoder.integer(*mode)?,
                decoder.integer(*divisor)?
            ),
            Some(ResourceSequenceKind::FractionalLoss { .. })
        ),
        controller.value_type == ValueType::Player,
    ) else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "each-player fraction-and-round-up sequence",
        ));
    };
    let mut output = TokenBuilder::default();
    output.text("Each player loses ");
    output.text(fraction);
    output.text(" of their life, then discards ");
    output.text(fraction);
    output.text(" of the cards in their hand, then sacrifices ");
    output.text(fraction);
    output.text(" of the creatures they control of their choice, then sacrifices ");
    output.text(fraction);
    output.text(" of the lands they control of their choice. Round up each time.");
    Ok(output.finish())
}

pub(super) fn render_each_player_may_discard_up_to_damage(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = resolution_program(catalog, ability)?;
    let decoder = ProgramDecoder::new(program)?;
    let [players, mode, maximum, controller] =
        decoder.action(ActionKind::EachPlayerResourceSequence)?
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "optional each-player discard-and-damage action",
        ));
    };
    let selects_every_player = program.operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::Select {
                out,
                selector: vizier_rules::SelectorKind::PlayersInTurnOrder,
                inputs,
                ..
            } if *out == *players && inputs.is_empty()
        )
    });
    if !selects_every_player
        || ResourceSequenceKind::from_operands(decoder.integer(*mode)?, decoder.integer(*maximum)?)
            != Some(ResourceSequenceKind::OptionalDiscardThenDamage { maximum: 3 })
        || controller.value_type != ValueType::Player
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "three-card each-player discard-and-damage operands",
        ));
    }
    let mut output = TokenBuilder::default();
    output.text("Each player may discard up to three cards. ");
    output.token(RulesTextToken::CardName(face.card_name));
    output.text(
        " deals damage to each player equal to 3 minus the number of cards they discarded this way.",
    );
    Ok(output.finish())
}

/// The Oracle wording for `1/divisor` of a quantity.
const fn fraction_word(divisor: i64) -> Option<&'static str> {
    match divisor {
        2 => Some("half"),
        3 => Some("a third"),
        4 => Some("a fourth"),
        _ => None,
    }
}

pub(super) fn render_defending_player_optional_draw(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "defending-player draw trigger",
        ))?;
    let count = ProgramDecoder::new(resolution_program(catalog, ability)?)?.optional_draw()?;
    if trigger.event != TriggerEventKind::AttackersDeclared
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.subject != crate::TriggerSubject::Source
        || trigger.source_tap_condition != crate::SourceTapCondition::Any
        || trigger.captures != [crate::TriggerCapture::DefendingPlayer]
        || count < 1
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source attack defending-player optional draw",
        ));
    }
    let mut output = TokenBuilder::default();
    output.text("Whenever ");
    output.extend(super::fragments::object_subject(catalog, face, false));
    output.text(" attacks, defending player may draw ");
    if count == 1 {
        output.text("a card.");
    } else {
        output.token(number(NumberExpr::Constant(count), NumberStyle::Word));
        output.text(" cards.");
    }
    Ok(output.finish())
}

pub(super) fn render_rule_loss_trigger(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape("rule-loss trigger"))?;
    if trigger.event != TriggerEventKind::ZoneChange
        || trigger.from_zone != Some(crate::AbilityZone::Battlefield)
        || trigger.to_zone != Some(crate::AbilityZone::Graveyard)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source battlefield-to-graveyard trigger",
        ));
    }
    ProgramDecoder::new(resolution_program(catalog, ability)?)?.loses_game()?;
    let mut output = TokenBuilder::default();
    output.text("When ");
    output.extend(object_subject(catalog, face, false));
    output.text(" is put into a graveyard from the battlefield, you lose the game.");
    Ok(output.finish())
}

pub(super) fn render_entry_life_loss(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = ability
        .programs
        .replacement
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "entry life-loss replacement",
        ))?;
    let has_life_query = program.operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::Query {
                kind: QueryKind::PlayerLifeTotal,
                ..
            }
        )
    });
    let has_negation = program
        .operations
        .iter()
        .any(|operation| matches!(operation, Operation::CheckedNegate { .. }));
    let has_life_change = program.operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                ..
            }
        )
    });
    if program.kind != ProgramKind::Replacement
        || !(has_life_query && has_negation && has_life_change)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "life-total entry loss program",
        ));
    }
    let mut output = TokenBuilder::default();
    output.text("As ");
    output.extend(object_subject(catalog, face, false));
    output.text(" enters, you lose life equal to your life total.");
    Ok(output.finish())
}

pub(super) fn render_damage_sacrifice_or_loss(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "damage sacrifice trigger",
        ))?;
    let program = resolution_program(catalog, ability)?;
    if trigger.event != TriggerEventKind::Damage || !is_damage_sacrifice_program(program) {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "damage-count nontoken sacrifice-or-loss action",
        ));
    }
    Ok(vec![RulesTextToken::Text(
        "Whenever you're dealt damage, sacrifice that many nontoken permanents. If you can't, you lose the game."
            .to_owned(),
    )])
}

fn is_damage_sacrifice_program(program: &vizier_rules::Program) -> bool {
    use vizier_rules::{IntegerComparison, PERFORMED_SACRIFICES_CAPTURE, SelectorKind};
    let [player, damage] = program.parameters.as_slice() else {
        return false;
    };
    let [
        prefix @ ..,
        filter,
        choose,
        selected,
        sacrifice,
        receipt,
        comparison,
        branch,
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return false;
    };
    let [
        Operation::ResolveRegion {
            out: battlefield,
            kind: RegionKind::Battlefield,
            owner: None,
        },
        Operation::Select {
            out: permanents,
            selector: SelectorKind::ObjectsInRegion,
            inputs: region,
            ..
        },
        Operation::Select {
            out: controlled,
            selector: SelectorKind::ObjectsInSetControlledByPlayer,
            inputs: owner,
            ..
        },
    ] = prefix
    else {
        return false;
    };
    let Operation::Select {
        out: candidates,
        selector: SelectorKind::ObjectsInSetWithoutTokens,
        inputs: input,
        ..
    } = filter
    else {
        return false;
    };
    region.as_slice() == [*battlefield]
        && owner.as_slice() == [*permanents, *player]
        && input.as_slice() == [*controlled]
        && crate::selected_sacrifice::observes_batch(program)
        && crate::selected_sacrifice::operands(&[
            choose.clone(),
            selected.clone(),
            sacrifice.clone(),
        ]) == Some([*player, *candidates, *damage])
        && matches!((receipt, comparison, branch), (
            Operation::LoadCapture { out: performed, capture_tag: PERFORMED_SACRIFICES_CAPTURE },
            Operation::CompareInt { out: shortfall, left, right, comparison: IntegerComparison::LessThan },
            Operation::If { condition, then_operations, else_operations }
        ) if left == performed && right == damage && condition == shortfall && else_operations.is_empty()
            && matches!(then_operations.as_slice(), [Operation::ApplyAction { kind: ActionKind::LoseGame, inputs, continuation_slot: None, item_bound: 1 }] if inputs.as_slice() == [*player]))
}

pub(super) fn render_exile_and_gain_life(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one exile target group",
        ));
    };
    let program = resolution_program(catalog, ability)?;
    let has_controller = program.operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::Query {
                kind: QueryKind::TargetController,
                ..
            }
        )
    });
    let has_power = program.operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::Query {
                kind: QueryKind::TargetPower,
                ..
            }
        )
    });
    let has_exile = program.operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::ResolveRegion {
                kind: RegionKind::Exile,
                ..
            }
        )
    });
    let proposals = program
        .operations
        .iter()
        .filter_map(|operation| {
            if let Operation::ProposeEvent { kind, .. } = operation {
                Some(*kind)
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    if !(has_controller
        && has_power
        && has_exile
        && proposals == [ProposalKind::ZoneMove, ProposalKind::LifeChange])
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "exile followed by controller life gain equal to power",
        ));
    }
    let mut output = TokenBuilder::default();
    output.text("Exile target ");
    output.extend(target_phrase(catalog, target)?);
    output.text(". Its controller gains life equal to its power.");
    Ok(output.finish())
}

pub(super) fn render_exile_target_gain_life_fixed(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one fixed-life exile target group",
        ));
    };
    let program = resolution_program(catalog, ability)?;
    let Some(amount_register) = program.operations.iter().find_map(|operation| {
        let Operation::ProposeEvent {
            kind: ProposalKind::LifeChange,
            inputs,
        } = operation
        else {
            return None;
        };
        let [_recipient, amount] = inputs.as_slice() else {
            return None;
        };
        Some(*amount)
    }) else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "fixed-life proposal",
        ));
    };
    let amount = program.operations.iter().find_map(|operation| {
        let Operation::ConstInt { out, value } = operation else {
            return None;
        };
        (*out == amount_register).then_some(*value)
    });
    let Some(amount) = amount.filter(|amount| *amount > 0) else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "positive fixed-life amount",
        ));
    };
    let proposals = program
        .operations
        .iter()
        .filter_map(|operation| {
            if let Operation::ProposeEvent { kind, .. } = operation {
                Some(*kind)
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    if proposals != [ProposalKind::LifeChange]
        || !operations_contain_region(&program.operations, RegionKind::Exile)
        || !operations_contain_action(&program.operations, ActionKind::RelocateObject)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "fixed-life exile program",
        ));
    }
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Exile target ");
    output.extend(target_zone_card_phrase(catalog, target, "from")?);
    output.text(". You gain ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: NumberExpr::Constant(amount),
        style: NumberStyle::Digits,
    }));
    output.text(" life.");
    Ok(output.finish())
}

pub(super) fn render_tapped_exile_and_untap(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one tapped conditional exile target group",
        ));
    };
    let program = resolution_program(catalog, ability)?;
    let has_tapped_query = program.operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::Query {
                kind: QueryKind::ObjectIsTapped,
                ..
            }
        )
    });
    if !has_tapped_query
        || !operations_contain_action(&program.operations, ActionKind::RelocateObject)
        || !operations_contain_action(&program.operations, ActionKind::SetObjectTapped)
        || !operations_contain_region(&program.operations, RegionKind::Exile)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "tapped conditional exile and untap program",
        ));
    }
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("If ");
    output.extend(object_subject(catalog, face, false));
    output.text(" is tapped, exile target ");
    output.extend(target_zone_card_phrase(catalog, target, "from")?);
    output.text(" and untap ");
    output.extend(object_subject(catalog, face, false));
    output.text(".");
    Ok(output.finish())
}

pub(super) fn render_counter_change(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let change = ProgramDecoder::new(resolution_program(catalog, ability)?)?.counter_change()?;
    let declared_bounded_choice = ability
        .resolution_number_choice
        .as_ref()
        .is_some_and(|choice| {
            choice.minimum == crate::ResolutionNumberExpression::Constant(0)
                && choice.maximum
                    == crate::ResolutionNumberExpression::ActivationVariable { variable: 0 }
        });
    if change.maximum_total.is_some() != declared_bounded_choice
        || (ability.resolution_number_choice.is_some() && !declared_bounded_choice)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "declared bounded counter choice",
        ));
    }
    let mut output = TokenBuilder::default();
    if ability.activation.is_some() {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    if change.target_mana_value {
        if change.counter != crate::CounterKind::PlusZeroPlusOne
            || change.amount.is_some()
            || change.maximum_total.is_some()
            || change.history_count
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "target mana-value counter change",
            ));
        }
        output.text("Put X ");
        output.token(RulesTextToken::Counter(change.counter));
        output.text("s on ");
        output.extend(effect_recipient(catalog, face, ability, false)?);
        output.text(", where X is that creature's mana value");
    } else if let Some(maximum) = change.maximum_total {
        output.text("Put ");
        output.text("up to X ");
        output.token(RulesTextToken::Counter(change.counter));
        output.text("s on ");
        output.extend(effect_recipient(catalog, face, ability, false)?);
        output.text(". This ability can't cause the total number of ");
        output.token(RulesTextToken::Counter(change.counter));
        output.text("s on ");
        output.extend(effect_recipient(catalog, face, ability, false)?);
        output.text(" to be greater than ");
        output.token(number(NumberExpr::Constant(maximum), NumberStyle::Word));
    } else {
        let amount = change
            .amount
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "counter change amount",
            ))?;
        let (verb, preposition, amount) = match amount {
            NumberExpr::Constant(value) if value < 0 => (
                "Remove ",
                " from ",
                NumberExpr::Constant(value.checked_abs().ok_or(
                    RulesTextErrorKind::InvalidProgramShape("bounded counter removal"),
                )?),
            ),
            amount => ("Put ", " on ", amount),
        };
        output.text(verb);
        let singular = amount == NumberExpr::Constant(1);
        if singular {
            output.text(counter_indefinite_article(change.counter));
        } else {
            output.token(number(amount, NumberStyle::Word));
            output.text(" ");
        }
        output.token(RulesTextToken::Counter(change.counter));
        if !singular {
            output.text("s");
        }
        output.text(preposition);
        output.extend(effect_recipient(catalog, face, ability, false)?);
    }
    output.text(".");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

fn operations_contain_region(operations: &[Operation], region: RegionKind) -> bool {
    operations.iter().any(|operation| match operation {
        Operation::ResolveRegion { kind, .. } => *kind == region,
        Operation::If {
            then_operations,
            else_operations,
            ..
        } => {
            operations_contain_region(then_operations, region)
                || operations_contain_region(else_operations, region)
        }
        Operation::ForEach { operations, .. }
        | Operation::Simultaneous { operations, .. }
        | Operation::ProposeZoneMoveThen { operations, .. } => {
            operations_contain_region(operations, region)
        }
        _ => false,
    })
}

pub(super) fn render_counter_change_by_exiled_mana_value(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = resolution_program(catalog, ability)?;
    let decoder = ProgramDecoder::new(program)?;
    let [source, object] = program.parameters.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source and exiled object parameters",
        ));
    };
    if source.value_type != ValueType::Target || object.value_type != ValueType::Object {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source and exiled object parameter types",
        ));
    }
    let amount = program
        .operations
        .iter()
        .find_map(|operation| {
            let Operation::Query {
                out,
                kind: QueryKind::ObjectManaValue,
                inputs,
            } = operation
            else {
                return None;
            };
            let [query_object] = inputs.as_slice() else {
                return None;
            };
            (*query_object == *object).then_some(*out)
        })
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "exiled object mana-value query",
        ))?;
    let [target, counter, proposed_amount] =
        decoder.unique_proposal(ProposalKind::CounterChange)?
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "exiled object counter proposal",
        ));
    };
    if *target != *source || *proposed_amount != amount {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "exiled object counter proposal operands",
        ));
    }
    let counter = crate::CounterKind::from_runtime_tag(decoder.integer(*counter)?).ok_or(
        RulesTextErrorKind::InvalidProgramShape("exiled object counter kind"),
    )?;
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Put X ");
    output.token(RulesTextToken::Counter(counter));
    output.text("s on ");
    output.extend(object_subject(catalog, face, false));
    output.text(", where X is the exiled card's mana value.");
    Ok(output.finish())
}

pub(super) fn resolution_program<'a>(
    catalog: &'a DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<&'a vizier_rules::Program, RulesTextErrorKind> {
    ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "registered utility resolution program",
        ))
}

pub(super) fn number(expression: NumberExpr, style: NumberStyle) -> RulesTextToken {
    RulesTextToken::Number(NumberToken { expression, style })
}
