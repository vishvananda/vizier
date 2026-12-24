//! Compact render contracts for source-linked and payment-driven triggers.

use vizier_rules::{ActionKind, Operation, ProposalKind, QueryKind, SelectorKind};

use crate::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, PermanentType, ResolutionPaymentCost,
    ResolutionPaymentOutcome, TargetPredicate, TriggerControllerScope, TriggerEventKind,
    TriggerPlayer, TriggerStep,
};

use super::super::decode::ProgramDecoder;
use super::super::fragments::{TokenBuilder, object_subject};
use super::super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken, TermCase};
use super::{decoder, resolution_program, trigger};

pub(super) fn render_any_player_sacrifice_lands_or_damage(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = trigger(ability)?;
    if trigger.event != TriggerEventKind::StepOrPhase
        || trigger.step != Some(TriggerStep::Upkeep)
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.subject != crate::TriggerSubject::Source
        || trigger.source_tap_condition != crate::SourceTapCondition::Any
        || !trigger.additional_events.is_empty()
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.object_filter.is_some()
        || trigger.exclude_source
        || !trigger.captures.is_empty()
        || trigger.observation_condition.is_some()
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
        || ability.resolution_object_choice.is_some()
        || !ability.targets.is_empty()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "each-upkeep any-player sacrifice-or-damage trigger",
        ));
    }
    let decoder = decoder(catalog, ability)?;
    let (count, damage, permanent_type) = if decoder
        .core
        .unique_action(ActionKind::AnyPlayerMaySacrificePermanentsOrTakeDamage)
        .is_ok()
    {
        (
            decoder.action_integer(ActionKind::AnyPlayerMaySacrificePermanentsOrTakeDamage, 2)?,
            decoder.action_integer(ActionKind::AnyPlayerMaySacrificePermanentsOrTakeDamage, 3)?,
            Some(PermanentType::Land),
        )
    } else {
        batch_payment_terms(&decoder, false, false)?
    };
    if count <= 0 || damage <= 0 {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "positive sacrifice-or-damage amounts",
        ));
    }
    let permanent_type = permanent_type.ok_or(RulesTextErrorKind::InvalidProgramShape(
        "permanent sacrifice payment",
    ))?;
    let mut output = TokenBuilder::default();
    output.text("At the beginning of each upkeep, any player may sacrifice ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: crate::NumberExpr::Constant(count),
        style: NumberStyle::Word,
    }));
    output.text(" ");
    output.text(permanent_type.oracle_name().to_ascii_lowercase());
    if count != 1 {
        output.text("s");
    }
    output.text(" of their choice or have ");
    output.extend(object_subject(catalog, face, false));
    output.text(" deal ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: crate::NumberExpr::Constant(damage),
        style: NumberStyle::Digits,
    }));
    output.text(" damage to that player. If a player does either, destroy ");
    output.extend(object_subject(catalog, face, false));
    output.text(".");
    Ok(output.finish())
}

pub(super) fn render_entry_batch_optional_damage(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = trigger(ability)?;
    if trigger.event != TriggerEventKind::ZoneChange
        || trigger.subject != crate::TriggerSubject::Source
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.from_zone.is_some()
        || trigger.to_zone != Some(crate::AbilityZone::Battlefield)
        || trigger.object_filter.is_some()
        || trigger.zone_change_reason != crate::ZoneChangeReasonFilter::Any
        || !trigger.additional_events.is_empty()
        || trigger.step.is_some()
        || trigger.source_tap_condition != crate::SourceTapCondition::Any
        || trigger.activation_cost_filter != crate::TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != crate::TriggerActivationKindFilter::Any
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.exclude_source
        || !trigger.captures.is_empty()
        || trigger.observation_condition.is_some()
        || !ability.targets.is_empty()
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
        || ability.resolution_object_choice.is_some()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source entry optional damage trigger",
        ));
    }
    let (count, damage, _) = batch_payment_terms(&decoder(catalog, ability)?, true, true)?;
    if count != 0 || damage <= 0 {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "optional damage without a permanent payment",
        ));
    }
    let mut output = TokenBuilder::default();
    output.text("When ");
    output.extend(object_subject(catalog, face, false));
    output.text(" enters, any opponent may have it deal ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: crate::NumberExpr::Constant(damage),
        style: NumberStyle::Digits,
    }));
    output.text(" damage to them. If a player does, sacrifice ");
    output.extend(object_subject(catalog, face, false));
    output.text(".");
    Ok(output.finish())
}

fn batch_payment_terms(
    decoder: &ProgramDecoder<'_>,
    opponents_only: bool,
    sacrifice_source: bool,
) -> Result<(i64, i64, Option<PermanentType>), RulesTextErrorKind> {
    let error = || RulesTextErrorKind::InvalidProgramShape("typed batched optional payment");
    let [source, candidates, count, damage, scope, consequence] = decoder
        .core
        .unique_action(ActionKind::BatchOptionalSacrificeOrDamage)
        .map_err(|_| error())?
    else {
        return Err(error());
    };
    if decoder.program.parameters.as_slice() != [*source]
        || decoder.core.boolean(*scope).ok() != Some(opponents_only)
        || decoder.core.boolean(*consequence).ok() != Some(sacrifice_source)
    {
        return Err(error());
    }
    let count = decoder.core.integer(*count).map_err(|_| error())?;
    let damage = decoder.core.integer(*damage).map_err(|_| error())?;
    if count == 0 {
        let source_set = decoder.program.operations.iter().any(|operation| {
            matches!(operation, Operation::AsObjectSet { out, input }
                if out == candidates && input == source)
        });
        return source_set
            .then_some((count, damage, None))
            .ok_or_else(error);
    }
    let mask = decoder
        .program
        .operations
        .iter()
        .find_map(|operation| match operation {
            Operation::Select {
                out,
                selector: SelectorKind::ObjectsInRegionByCardType,
                inputs,
                ..
            } if out == candidates => match inputs.as_slice() {
                [_, mask] => decoder.core.integer(*mask).ok(),
                _ => None,
            },
            _ => None,
        })
        .ok_or_else(error)?;
    let permanent_type = PermanentType::ALL
        .into_iter()
        .find(|kind| i64::from(kind.runtime_bit()) == mask)
        .ok_or_else(error)?;
    Ok((count, damage, Some(permanent_type)))
}

pub(super) fn render_opponent_upkeep_chosen_color_damage(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = trigger(ability)?;
    let program = resolution_program(catalog, ability)?;
    let chosen_color_count =
        crate::CharacteristicCount::ActivePlayerChosenColorNontokenPermanents.runtime_tag();
    if trigger.event != TriggerEventKind::StepOrPhase
        || trigger.step != Some(TriggerStep::Upkeep)
        || trigger.controller_scope != TriggerControllerScope::OpponentOfSourceController
        || trigger.subject != crate::TriggerSubject::Source
        || !program.operations.iter().any(|operation| {
            matches!(
                operation,
                Operation::ConstInt { value, .. } if *value == chosen_color_count
            )
        })
        || !program.operations.iter().any(|operation| {
            matches!(
                operation,
                Operation::Query {
                    kind: QueryKind::ObjectCharacteristicCount,
                    ..
                }
            )
        })
        || !program.operations.iter().any(|operation| {
            matches!(
                operation,
                Operation::ProposeEvent {
                    kind: ProposalKind::Damage,
                    ..
                }
            )
        })
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "opponent-upkeep chosen-color damage trigger",
        ));
    }
    let mut output = TokenBuilder::default();
    output.text("At the beginning of each opponent's upkeep, ");
    output.extend(object_subject(catalog, face, false));
    output.text(" deals X damage to that player, where X is the number of nontoken permanents of the chosen color they control.");
    Ok(output.finish())
}

pub(super) fn render_step_copy_entered_this_turn(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("end-step copy entered token");
    let trigger = trigger(ability)?;
    let creature = catalog
        .registries
        .card_types
        .id_for("Creature")
        .ok_or_else(invalid)?;
    let [target] = ability.targets.as_slice() else {
        return Err(invalid());
    };
    if trigger.event != TriggerEventKind::StepOrPhase
        || trigger.step != Some(TriggerStep::End)
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.subject != crate::TriggerSubject::Any
        || trigger.source_tap_condition != crate::SourceTapCondition::Any
        || !trigger.additional_events.is_empty()
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.object_filter.is_some()
        || trigger.exclude_source
        || !trigger.captures.is_empty()
        || trigger.observation_condition.is_some()
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
        || ability.resolution_object_choice.is_some()
        || ability.resolution_number_choice.is_some()
        || ability.mode_choice.is_some()
        || target.minimum != 1
        || target.maximum != 1
        || !target.distinct
        || target.chooser != crate::TargetChooser::AbilityController
        || target.predicate
            != (TargetPredicate::PermanentEnteredThisTurn {
                card_types: vec![creature],
                tokens_only: true,
            })
    {
        return Err(invalid());
    }
    let program = resolution_program(catalog, ability)?;
    let [target_reg, definition, controller] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    if !matches!(program.operations.as_slice(),
        [Operation::ValidateTarget { target, target_spec: 1 },
         Operation::ProposeEvent { kind: ProposalKind::CreateTokenCopy, inputs }, Operation::Return]
        if target == target_reg && inputs.as_slice() == [*target_reg, *definition, *controller])
    {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    output.text("At the beginning of each end step, create a token that's a copy of target creature token that entered the battlefield this turn.");
    Ok(output.finish())
}

pub(super) fn render_source_entry_copy_token(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = trigger(ability)?;
    let creature = catalog.registries.card_types.id_for("Creature").ok_or(
        RulesTextErrorKind::InvalidProgramShape("creature card type"),
    )?;
    let enchantment = catalog.registries.card_types.id_for("Enchantment").ok_or(
        RulesTextErrorKind::InvalidProgramShape("enchantment card type"),
    )?;
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one nontoken creature target",
        ));
    };
    if trigger.event != TriggerEventKind::ZoneChange
        || trigger.from_zone.is_some()
        || trigger.to_zone != Some(crate::AbilityZone::Battlefield)
        || trigger.object_filter != Some(TargetPredicate::PermanentTypes(vec![enchantment]))
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.subject != crate::TriggerSubject::Source
        || trigger.exclude_source
        || target.minimum != 1
        || target.maximum != 1
        || !target.distinct
        || target.chooser != crate::TargetChooser::AbilityController
        || !matches!(
            &target.predicate,
            TargetPredicate::PermanentCharacteristics {
                required_types,
                required_supertypes: _,
                required_subtypes,
                required_keywords,
                required_colors,
                excluded_types,
                excluded_colors,
                excluded_supertypes,
                excluded_subtypes,
                excluded_keywords,
                controller: crate::TargetControllerRelation::Any,
                owner: crate::TargetOwnerRelation::Any,
                nontoken: true,
                attacking: None,
                exclude_source: false,
                comparisons,
                ..
            } if required_types.as_slice() == [creature]
                && required_subtypes.is_empty()
                && required_keywords.is_empty()
                && required_colors.is_empty()
                && excluded_types.is_empty()
                && excluded_colors.is_empty()
                && excluded_supertypes.is_empty()
                && excluded_subtypes.is_empty()
                && excluded_keywords.is_empty()
                && comparisons.is_empty()
        )
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source entry copy-token trigger",
        ));
    }
    let program = resolution_program(catalog, ability)?;
    if !program.operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::ProposeEvent {
                kind: ProposalKind::CreateTokenCopy,
                ..
            }
        )
    }) {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "copy-token proposal",
        ));
    }
    let mut output = TokenBuilder::default();
    output.text("When ");
    output.extend(object_subject(catalog, face, false));
    output.text(" enters, create a token that's a copy of target nontoken creature.");
    Ok(output.finish())
}

pub(super) fn render_exile_created_token_on_source_leave(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = trigger(ability)?;
    let program = resolution_program(catalog, ability)?;
    if trigger.event != TriggerEventKind::ZoneChange
        || trigger.from_zone != Some(crate::AbilityZone::Battlefield)
        || trigger.to_zone.is_some()
        || trigger.subject != crate::TriggerSubject::Source
        || !program
            .operations
            .iter()
            .any(|operation| matches!(operation, Operation::ForEach { .. }))
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source-leaves created-token exile trigger",
        ));
    }
    let mut output = TokenBuilder::default();
    output.text("When ");
    output.extend(object_subject(catalog, face, false));
    output.text(" leaves the battlefield, exile the token.");
    Ok(output.finish())
}

pub(super) fn render_sacrifice_source_on_created_token_leave(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = trigger(ability)?;
    if trigger.event != TriggerEventKind::ZoneChange
        || trigger.from_zone != Some(crate::AbilityZone::Battlefield)
        || trigger.to_zone.is_some()
        || trigger.subject != crate::TriggerSubject::TokenCreatedBySource
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "created-token leaves source-sacrifice trigger",
        ));
    }
    decoder(catalog, ability)?.require_action(ActionKind::SacrificeObject)?;
    let mut output = TokenBuilder::default();
    output.text("When the token leaves the battlefield, sacrifice ");
    output.extend(object_subject(catalog, face, false));
    output.text(".");
    Ok(output.finish())
}

pub(crate) fn render_entry_unless_creatures_sacrificed(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = trigger(ability)?;
    let payment =
        ability
            .resolution_payment
            .as_ref()
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "entry creature sacrifice payment",
            ))?;
    let ResolutionPaymentCost::MoveSelectedPermanents {
        mandatory: false,
        destination,
        selection,
        minimum,
        maximum,
        quantity_variable: 0,
        exact_source_counter: None,
    } = &payment.cost
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "entry creature sacrifice payment cost",
        ));
    };
    if trigger.event != TriggerEventKind::ZoneChange
        || trigger.from_zone.is_some()
        || trigger.to_zone != Some(crate::AbilityZone::Battlefield)
        || trigger.object_filter.is_some()
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.subject != crate::TriggerSubject::Source
        || trigger.exclude_source
        || payment.payer != TriggerPlayer::AbilityController
        || payment.effect_on != ResolutionPaymentOutcome::Paid
        || payment.preparation_program.is_some()
        || payment.alternate_program.is_none()
        || *destination != crate::AbilityZone::Graveyard
        || selection.card_types
            != vec![catalog.registries.card_types.id_for("Creature").ok_or(
                RulesTextErrorKind::InvalidProgramShape("creature card type"),
            )?]
        || selection.color.is_some()
        || selection.tapped.is_some()
        || !selection.required_subtypes.is_empty()
        || !selection.excluded_keywords.is_empty()
        || selection.controller != Some(TriggerPlayer::AbilityController)
        || selection.creator.is_some()
        || selection.object.is_some()
        || *minimum == 0
        || minimum != maximum
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "entry creature sacrifice payment contract",
        ));
    }
    let alternate = catalog
        .program(
            payment
                .alternate_program
                .ok_or(RulesTextErrorKind::InvalidProgramShape(
                    "sacrifice alternate program",
                ))?,
        )
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "sacrifice alternate program",
        ))?;
    ProgramDecoder::new(alternate)?.require_action(ActionKind::SacrificeObject)?;
    let mut output = TokenBuilder::default();
    output.text("When ");
    output.extend(object_subject(catalog, face, false));
    output.text(" enters, sacrifice ");
    output.extend(object_subject(catalog, face, false));
    output.text(" unless you sacrifice ");
    if *minimum == 1 {
        output.text("a creature.");
    } else {
        output.token(RulesTextToken::Number(NumberToken {
            expression: crate::NumberExpr::Constant(i64::from(*minimum)),
            style: NumberStyle::Word,
        }));
        output.text(" creatures.");
    }
    Ok(output.finish())
}

pub(crate) fn render_upkeep_destroy_unless_sacrifices(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = trigger(ability)?;
    let payment =
        ability
            .resolution_payment
            .as_ref()
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "upkeep basic-land sacrifice payment",
            ))?;
    let ResolutionPaymentCost::MoveSelectedPermanents {
        mandatory,
        destination,
        selection,
        minimum,
        maximum,
        quantity_variable: 0,
        exact_source_counter: None,
    } = &payment.cost
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "upkeep basic-land sacrifice payment cost",
        ));
    };
    let land = catalog
        .registries
        .card_types
        .id_for(PermanentType::Land.oracle_name())
        .ok_or(RulesTextErrorKind::InvalidProgramShape("land card type"))?;
    let [subtype] = selection.required_subtypes.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "basic-land subtype",
        ));
    };
    let subtype_name = catalog.registries.subtypes.get(*subtype).ok_or(
        RulesTextErrorKind::InvalidProgramShape("basic-land subtype"),
    )?;
    if trigger.event != TriggerEventKind::StepOrPhase
        || trigger.step != Some(TriggerStep::Upkeep)
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.subject != crate::TriggerSubject::Any
        || payment.payer != TriggerPlayer::AbilityController
        || payment.effect_on != ResolutionPaymentOutcome::Paid
        || payment.preparation_program.is_some()
        || payment.alternate_program.is_none()
        || *destination != crate::AbilityZone::Graveyard
        || selection.card_types != vec![land]
        || !crate::BasicLandType::ALL
            .iter()
            .any(|kind| kind.oracle_name() == subtype_name.external_id)
        || selection.color.is_some()
        || selection.tapped.is_some()
        || !selection.excluded_keywords.is_empty()
        || selection.controller != Some(TriggerPlayer::AbilityController)
        || selection.creator.is_some()
        || selection.object.is_some()
        || *minimum == 0
        || minimum != maximum
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "upkeep basic-land sacrifice payment contract",
        ));
    }
    let alternate = catalog
        .program(
            payment
                .alternate_program
                .ok_or(RulesTextErrorKind::InvalidProgramShape(
                    "upkeep destruction alternate program",
                ))?,
        )
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "upkeep destruction alternate program",
        ))?;
    ProgramDecoder::new(alternate)?.require_action(ActionKind::DestroyObject)?;
    let mut output = TokenBuilder::default();
    output.extend(super::super::trigger_render::trigger_prefix(
        catalog, face, ability, trigger,
    )?);
    if *mandatory {
        output.text(", sacrifice ");
    } else {
        output.text(", destroy ");
        output.extend(object_subject(catalog, face, false));
        output.text(" unless you sacrifice ");
    }
    output.token(RulesTextToken::Number(NumberToken {
        expression: crate::NumberExpr::Constant(i64::from(*minimum)),
        style: NumberStyle::Word,
    }));
    output.text(" ");
    output.token(RulesTextToken::Subtype(*subtype, TermCase::Canonical));
    output.text(if *minimum == 1 || subtype_name.external_id == "Plains" {
        "."
    } else {
        "s."
    });
    if *mandatory {
        output.text(" If you can't, destroy ");
        output.extend(object_subject(catalog, face, false));
        output.text(".");
    }
    Ok(output.finish())
}
