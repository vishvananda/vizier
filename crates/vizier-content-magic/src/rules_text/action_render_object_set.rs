use super::{
    AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog, NumberExpr, ProgramDecoder,
    RulesTextErrorKind, RulesTextToken, StaticOperation, TermCase, TokenBuilder, ValueType,
    ability_activation_prefix, activation_suffix, append_object_set_pump_subject,
    append_power_toughness_modifier, decode_static_operation, object_set_draw, resolution_program,
};

/// Decode only the controller's complete creature set, with constant changes
/// and no keyword, subtype, color, combat filter or extra resolution operation.
pub(crate) fn decode_controlled_pump(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Option<(i64, i64)> {
    use super::super::decode_numeric::{CombatRoleFilter, ObjectSetControllerFilter};
    let [continuous_id] = ability.programs.continuous.as_slice() else {
        return None;
    };
    if decode_static_operation(catalog.program(*continuous_id)?).ok()?
        != (StaticOperation::ModifyCapturedPowerToughness {
            target_capture: 0,
            power_capture: 1,
            toughness_capture: 2,
        })
    {
        return None;
    }
    let decoder = ProgramDecoder::new(resolution_program(catalog, ability).ok()?).ok()?;
    let (
        NumberExpr::Constant(power),
        NumberExpr::Constant(toughness),
        CombatRoleFilter::All,
        ObjectSetControllerFilter::You,
        None,
        None,
        None,
        false,
    ) = decoder.object_set_pump(0, 1, 2, false, false).ok()?
    else {
        return None;
    };
    controlled_pump_program(decoder.program, power, toughness).then_some((power, toughness))
}

fn controlled_pump_program(program: &vizier_rules::Program, power: i64, toughness: i64) -> bool {
    use vizier_rules::{
        ActionKind, DurationKind, IterationAuthority, MAXIMUM_BOUNDED_ITEMS, Operation,
        ProgramKind, RegionKind, Register, SelectorKind,
    };
    let player = Register::new(0, ValueType::Player);
    let ability = Register::new(1, ValueType::Ability);
    let object = Register::new(2, ValueType::Object);
    let target = Register::new(3, ValueType::Target);
    let region = Register::new(4, ValueType::Region);
    let creatures = Register::new(5, ValueType::ObjectSet);
    let mask = Register::new(6, ValueType::Int);
    let selected = Register::new(7, ValueType::ObjectSet);
    let power_register = Register::new(8, ValueType::Int);
    let toughness_register = Register::new(9, ValueType::Int);
    let duration = Register::new(10, ValueType::Duration);
    program.kind == ProgramKind::Resolution
        && program.parameters == [player, ability]
        && program.operations
            == [
                Operation::ResolveRegion {
                    out: region,
                    kind: RegionKind::Battlefield,
                    owner: None,
                },
                Operation::ConstInt {
                    out: mask,
                    value: i64::from(crate::PermanentType::Creature.runtime_bit()),
                },
                Operation::Select {
                    out: creatures,
                    selector: SelectorKind::ObjectsInRegionByCardType,
                    inputs: vec![region, mask],
                    maximum: MAXIMUM_BOUNDED_ITEMS,
                },
                Operation::Select {
                    out: selected,
                    selector: SelectorKind::ObjectsInSetControlledByPlayer,
                    inputs: vec![creatures, player],
                    maximum: MAXIMUM_BOUNDED_ITEMS,
                },
                Operation::ForEach {
                    collection: selected,
                    item: object,
                    maximum: MAXIMUM_BOUNDED_ITEMS,
                    authority: IterationAuthority::FiniteCollection,
                    operations: vec![
                        Operation::AsTarget {
                            out: target,
                            input: object,
                        },
                        Operation::ConstInt {
                            out: power_register,
                            value: power,
                        },
                        Operation::ConstInt {
                            out: toughness_register,
                            value: toughness,
                        },
                        Operation::Capture {
                            capture_tag: 0,
                            value: target,
                        },
                        Operation::Capture {
                            capture_tag: 1,
                            value: power_register,
                        },
                        Operation::Capture {
                            capture_tag: 2,
                            value: toughness_register,
                        },
                        Operation::ConstDuration {
                            out: duration,
                            value: DurationKind::UntilEndOfTurn,
                        },
                        Operation::ApplyAction {
                            kind: ActionKind::CreateContinuousEffect,
                            inputs: vec![ability, duration],
                            continuation_slot: None,
                            item_bound: 1,
                        },
                    ],
                },
                Operation::Return,
            ]
}

pub(in crate::rules_text) fn render_pump(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    render_program(
        catalog,
        face,
        ability,
        resolution_program(catalog, ability)?,
        false,
    )
}

pub(in crate::rules_text) fn render_complete_pump(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    render_complete(catalog, face, ability, false)
}

pub(in crate::rules_text) fn render_keyword(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    render_complete(catalog, face, ability, true)
}

fn render_complete(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    keyword_only: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    use crate::{
        AbilityZone::{Battlefield, Graveyard},
        TriggerEventKind::{AttackersDeclared, SpellCast, ZoneChange},
    };
    let trigger = match ability.trigger.as_deref() {
        Some(trigger) if trigger.event == SpellCast => {
            let error = RulesTextErrorKind::InvalidProgramShape("spell-cast object-set effect");
            let trigger = super::super::magecraft_render::ordinary_cast_trigger(ability, &error)?;
            if !trigger.additional_events.is_empty() {
                return Err(error);
            }
            Some(trigger)
        }
        trigger => trigger.filter(|trigger| {
            matches!(
                (trigger.event, trigger.from_zone, trigger.to_zone),
                (AttackersDeclared, None, None)
                    | (ZoneChange, None, Some(Battlefield))
                    | (ZoneChange, Some(Battlefield), Some(Graveyard))
            ) && trigger.subject == crate::TriggerSubject::Source
                && trigger.intervening_condition.is_none()
                && trigger.condition_program.is_none()
                && trigger.additional_events.is_empty()
        }),
    };
    render_program_with_trigger(
        catalog,
        face,
        ability,
        resolution_program(catalog, ability)?,
        keyword_only,
        trigger,
    )
}

pub(in crate::rules_text) fn render_program(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    resolution: &vizier_rules::Program,
    keyword_only: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    render_program_with_trigger(catalog, face, ability, resolution, keyword_only, None)
}

fn render_program_with_trigger(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    resolution: &vizier_rules::Program,
    keyword_only: bool,
    plain_source_trigger: Option<&crate::TriggerDefinition>,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let continuous_id =
        *ability
            .programs
            .continuous
            .first()
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "object-set pump continuous contribution",
            ))?;
    let continuous =
        catalog
            .program(continuous_id)
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "registered object-set pump contribution",
            ))?;
    let StaticOperation::ModifyCapturedPowerToughness {
        target_capture,
        power_capture,
        toughness_capture,
    } = decode_static_operation(continuous).map_err(|_| {
        RulesTextErrorKind::InvalidProgramShape("typed object-set pump contribution")
    })?
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "captured object-set power and toughness contribution",
        ));
    };
    if ability.programs.continuous.len() > 2 {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "object-set pump continuous contributions",
        ));
    }
    if ability.programs.continuous.len() == 2 {
        let keyword_program = catalog.program(ability.programs.continuous[1]).ok_or(
            RulesTextErrorKind::InvalidProgramShape("registered object-set keyword contribution"),
        )?;
        if !matches!(
            decode_static_operation(keyword_program),
            Ok(StaticOperation::GrantCapturedKeyword {
                target_capture: keyword_target,
                keyword_capture: 3,
            }) if keyword_target == target_capture
        ) {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "matching object-set keyword contribution",
            ));
        }
    }
    let (mut pump_program, draw_count) = object_set_draw::split(resolution)?;
    let destroy = split_destroy(
        &mut pump_program,
        ability,
        keyword_only,
        draw_count.is_some(),
    )?;
    let resolution = &pump_program;
    let exclude_source = resolution.operations.iter().any(|operation| {
        matches!(
            operation,
            vizier_rules::Operation::Select {
                selector: vizier_rules::SelectorKind::ObjectsInSetOtherThanObject,
                ..
            }
        )
    });
    let decoder = ProgramDecoder::new(resolution)?;
    let (
        power,
        toughness,
        role,
        controlled,
        color,
        keyword,
        required_subtype,
        shared_type_with_attached_object,
    ) = decoder.object_set_pump(
        target_capture,
        power_capture,
        toughness_capture,
        exclude_source,
        false,
    )?;
    let mut output = TokenBuilder::default();
    if let Some(trigger) = plain_source_trigger {
        if trigger.event == crate::TriggerEventKind::SpellCast
            && trigger.controller_scope == crate::TriggerControllerScope::SourceController
            && trigger.object_filter == Some(crate::TargetPredicate::SpellTargetingSource)
        {
            output.text("Whenever you cast a spell that targets ");
            output.extend(super::object_subject(catalog, face, false));
        } else if trigger.event == crate::TriggerEventKind::SpellCast {
            super::super::trigger_render::append_spell_cast_prefix(&mut output, catalog, trigger)?;
        } else {
            super::super::trigger_render::append_simple_trigger_prefix(
                &mut output,
                catalog,
                face,
                ability,
                trigger,
            )?;
        }
        output.text(", ");
    }
    let after_trigger = plain_source_trigger.is_some();
    if let Some(regeneration_allowed) = destroy {
        output.text("Destroy target ");
        output.extend(super::super::fragments::target_phrase(
            catalog,
            &ability.targets[0],
        )?);
        output.text(".");
        if !regeneration_allowed {
            output.text(" It can't be regenerated.");
        }
        output.text("\n");
    }
    if ability.activation.is_some() {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    if shared_type_with_attached_object {
        if exclude_source
            || role != super::super::decode_numeric::CombatRoleFilter::All
            || controlled != super::super::decode_numeric::ObjectSetControllerFilter::Any
            || color.is_some()
            || required_subtype.is_some()
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "attached shared-type object-set pump selection",
            ));
        }
        output.text("Enchanted creature and other creatures that share a creature type with it");
    } else if let Some((subtype, creatures_only)) = required_subtype {
        use super::super::decode_numeric::CombatRoleFilter;
        if role != CombatRoleFilter::All && !after_trigger {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "subtype object-set pump without a combat-role filter",
            ));
        }
        if exclude_source {
            output.text(if after_trigger { "other " } else { "Other " });
        }
        match role {
            CombatRoleFilter::Attacking => output.text("attacking "),
            CombatRoleFilter::Blocking => output.text("blocking "),
            CombatRoleFilter::All => {}
        }
        if let Some((color, negated)) = color {
            if negated {
                output.text(if exclude_source { "non" } else { "Non" });
            }
            output.token(RulesTextToken::Color(
                color,
                if exclude_source || negated {
                    TermCase::Lowercase
                } else {
                    TermCase::Capitalized
                },
            ));
            output.text(" ");
        }
        if creatures_only {
            output.text(&subtype);
            output.text(" creatures");
        } else {
            output.text(super::super::subtype_plural::plural(&subtype));
        }
        match controlled {
            super::super::decode_numeric::ObjectSetControllerFilter::Any => {}
            super::super::decode_numeric::ObjectSetControllerFilter::You => {
                output.text(" you control");
            }
            super::super::decode_numeric::ObjectSetControllerFilter::NotYou => {
                output.text(" you don't control");
            }
            super::super::decode_numeric::ObjectSetControllerFilter::Opponents => {
                output.text(" your opponents control");
            }
        }
    } else {
        let mut subject = TokenBuilder::default();
        append_object_set_pump_subject(&mut subject, role, controlled, color);
        let mut tokens = subject.finish();
        if exclude_source {
            output.text(if after_trigger { "other " } else { "Other " });
        }
        if (after_trigger || exclude_source)
            && let Some(RulesTextToken::Text(text)) = tokens.first_mut()
            && let Some(first) = text.get_mut(..1)
        {
            first.make_ascii_lowercase();
        }
        output.extend(tokens);
    }
    if keyword_only {
        if power != NumberExpr::Constant(0)
            || toughness != NumberExpr::Constant(0)
            || keyword.is_none()
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "keyword-only set contribution",
            ));
        }
    } else {
        output.text(" get ");
        append_power_toughness_modifier(&mut output, power, toughness);
    }
    if let Some(keyword) = keyword {
        output.text(if keyword_only { " gain " } else { " and gain " });
        output.token(RulesTextToken::Keyword(
            super::super::modal_render::keyword_id(catalog, keyword)?,
            TermCase::Lowercase,
        ));
    }
    output.text(" until end of turn.");
    if let Some(count) = draw_count {
        if ability.kind != AbilityKind::Spell || ability.activation.is_some() {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "spell pump followed by draw",
            ));
        }
        object_set_draw::append(&mut output, count);
    }
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

fn split_destroy(
    program: &mut vizier_rules::Program,
    ability: &AbilityDefinition,
    keyword_only: bool,
    has_draw: bool,
) -> Result<Option<bool>, RulesTextErrorKind> {
    use vizier_rules::{ActionKind, Operation};
    if !program.operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::DestroyObject,
                ..
            }
        )
    }) {
        return Ok(None);
    }
    let [
        Operation::ValidateTarget {
            target,
            target_spec: 1,
        },
        Operation::ConstBool {
            out: regeneration,
            value,
        },
        Operation::ApplyAction {
            kind: ActionKind::DestroyObject,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        ..,
    ] = program.operations.as_slice()
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "destruction before object-set pump",
        ));
    };
    if ability.kind != AbilityKind::Spell
        || ability.activation.is_some()
        || ability.targets.len() != 1
        || keyword_only
        || has_draw
        || program.parameters.last() != Some(target)
        || inputs.as_slice() != [*target, *regeneration]
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "destruction before object-set pump",
        ));
    }
    let regeneration_allowed = *value;
    program.parameters.pop();
    program.operations.drain(..3);
    Ok(Some(regeneration_allowed))
}
