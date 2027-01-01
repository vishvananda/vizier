//! Compose immediate characteristics/rules with a separately decoded schedule.

use vizier_rules::{
    ActionKind, CaptureKind, CapturedRuleKind, DurationKind, ObjectRelationKind, Operation,
    Program, ProgramKind, ScheduleBoundaryKind, ValueType,
};

use super::decode::ProgramDecoder;
use super::decode::append_duration_words;
use super::fragments::{
    TokenBuilder, ability_activation_prefix, activation_suffix, append_power_toughness_modifier,
    object_subject, target_phrase,
};
use super::schedule_decode::{CapturedSchedule, Immediate, captured_schedule, spell_cast_schedule};
use super::schedule_payload::{Payload, PayloadAction, linked_payload};
use super::token::{
    NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken, SemanticTokenKind, TermCase,
};
use crate::{
    AbilityDefinition, AbilitySource, AbilityZone, DefinitionCatalog, GrantedKeyword, NumberExpr,
    PermanentType, StaticOperation, TargetChooser, TargetPredicate, decode_static_operation,
};

pub(super) fn render_related_combat_destroy(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [target] = ability.targets.as_slice() else {
        return Err(invalid("one related-combat target"));
    };
    let creature = catalog
        .registries
        .card_types
        .id_for(PermanentType::Creature.oracle_name())
        .ok_or(RulesTextErrorKind::MissingSemanticToken(
            super::SemanticTokenKind::CardType,
        ))?;
    if target.minimum != 1
        || target.maximum != 1
        || !target.distinct
        || target.chooser != TargetChooser::AbilityController
        || target.predicate != TargetPredicate::PermanentTypes(vec![creature])
    {
        return Err(invalid("target creature related-combat schedule"));
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(invalid("related-combat schedule resolution"))?;
    let boundary = related_combat_schedule(program)?;
    if boundary != ScheduleBoundaryKind::any(vizier_rules::ScheduleStep::ThisTurnEndOfCombat) {
        return Err(invalid("next end-of-combat boundary"));
    }
    let (linked, _) = super::schedule_payload::linked_companion(catalog, ability, Some(boundary))
        .ok_or(invalid("related-combat linked trigger"))?;
    let linked_program = linked
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(invalid("related-combat linked resolution"))?;
    let linked_decoder = ProgramDecoder::new(linked_program)?;
    if !linked_decoder.destroy_related_objects(ObjectRelationKind::CombatOpponentThisTurn)? {
        return Err(invalid("regenerable related-combat destruction"));
    }
    let mut output = TokenBuilder::default();
    output.text("Choose target ");
    output.extend(target_phrase(catalog, target)?);
    output.text(
        ". At this turn's next end of combat, destroy all creatures that blocked or were blocked by it this turn.",
    );
    Ok(output.finish())
}

fn related_combat_schedule(program: &Program) -> Result<ScheduleBoundaryKind, RulesTextErrorKind> {
    let [target, ability] = program.parameters.as_slice() else {
        return Err(invalid("related-combat target and ability parameters"));
    };
    let [capture] = program.captures.as_slice() else {
        return Err(invalid("related-combat target capture"));
    };
    let [
        Operation::ValidateTarget {
            target: validated,
            target_spec: 1,
        },
        Operation::Capture {
            capture_tag,
            value: capture_value,
        },
        Operation::ConstScheduleBoundary {
            out: boundary,
            value: schedule_boundary,
        },
        Operation::ApplyAction {
            kind: ActionKind::ScheduleProgram,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid("related-combat schedule operations"));
    };
    if program.kind != ProgramKind::Resolution
        || target.value_type != ValueType::Target
        || ability.value_type != ValueType::Ability
        || capture.tag != *capture_tag
        || capture.kind != CaptureKind::LockedTarget
        || capture.value_type != ValueType::Target
        || *validated != *target
        || *capture_value != *target
        || boundary.value_type != ValueType::ScheduleBoundary
        || inputs.as_slice() != [*ability, *boundary]
    {
        return Err(invalid("related-combat schedule operands"));
    }
    Ok(*schedule_boundary)
}

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if let Some(duration) = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .and_then(spell_cast_schedule)
    {
        return render_spell_cast_schedule(catalog, face, ability, &duration);
    }
    let schedule = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .and_then(captured_schedule)
        .ok_or(invalid("complete captured schedule"))?;
    let target = schedule.subject.kind == CaptureKind::LockedTarget;
    if !schedule_targets_are_valid(ability, target) {
        return Err(invalid("captured scheduling targets"));
    }
    if schedule.threshold.is_some()
        && !ability.activation.as_ref().is_some_and(|activation| {
            activation.tracking == crate::ActivationTracking::ThisAbilityThisTurn
        })
    {
        return Err(invalid("tracked scheduled activation threshold"));
    }
    let (payload, trigger) = linked_payload(catalog, ability, schedule.boundary)
        .ok_or(invalid("complete linked scheduling payload and trigger"))?;
    let mut output = TokenBuilder::default();
    if ability.activation.is_some() {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    let choose_target = matches!(schedule.immediate, Immediate::Rule(_));
    let direct_spell_rule = ability.kind == crate::AbilityKind::Spell
        && matches!(
            schedule.immediate,
            Immediate::Rule(CapturedRuleKind::CantBlock)
        );
    if choose_target && !direct_spell_rule {
        output.text("Choose target ");
    } else if target {
        output.text("Target ");
    }
    if target {
        output.extend(target_phrase(catalog, &ability.targets[0])?);
    } else if !matches!(schedule.immediate, Immediate::Mana { .. }) {
        output.extend(object_subject(catalog, face, true));
    }
    if append_immediate(&mut output, catalog, ability, &schedule, &payload, trigger)? {
        if let Some(activation) = &ability.activation {
            output.extend(activation_suffix(catalog, face, activation));
        }
        return Ok(output.finish());
    }
    output.text(if matches!(payload.action, PayloadAction::Draw) {
        "\n"
    } else {
        " "
    });
    append_scheduled_payload(
        &mut output,
        catalog,
        face,
        ability,
        &schedule,
        &payload,
        trigger,
    )?;
    if let Immediate::ContinuousAndRules { rules } = schedule.immediate {
        append_damage_history_rules(&mut output, rules)?;
    }
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

fn append_immediate(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    schedule: &CapturedSchedule,
    payload: &Payload,
    trigger: &crate::TriggerDefinition,
) -> Result<bool, RulesTextErrorKind> {
    match schedule.immediate {
        Immediate::Mana { kind, amount } => {
            if amount != 1 {
                return Err(invalid("single-mana scheduled addition"));
            }
            output.text("Add ");
            output.token(crate::RulesTextToken::ManaSymbol(crate::ManaSymbol::Kind(
                kind,
            )));
            output.text(".");
        }
        Immediate::Continuous { target_power } => {
            append_contributions(output, catalog, ability, schedule, target_power)?;
        }
        Immediate::ContinuousAndRules { .. } => {
            append_contributions(output, catalog, ability, schedule, false)?;
        }
        Immediate::ContinuousAndRule { rule } => {
            append_protection_immediate(
                output, catalog, ability, schedule, payload, trigger, rule,
            )?;
            return Ok(true);
        }
        Immediate::Rule(rule) => append_rule_immediate(output, catalog, ability, schedule, rule)?,
    }
    Ok(false)
}

fn append_protection_immediate(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    schedule: &CapturedSchedule,
    payload: &Payload,
    trigger: &crate::TriggerDefinition,
    rule: CapturedRuleKind,
) -> Result<(), RulesTextErrorKind> {
    let [continuous_id] = ability.programs.continuous.as_slice() else {
        return Err(invalid("one regeneration-prohibition contribution"));
    };
    let continuous = catalog
        .program(*continuous_id)
        .ok_or(invalid("registered regeneration-prohibition contribution"))?;
    if rule != CapturedRuleKind::CantPreventOrRedirectDamageToObject
        || schedule.duration != DurationKind::UntilEndOfTurn
        || !matches!(payload.action, PayloadAction::Exile)
        || trigger.from_zone != Some(AbilityZone::Battlefield)
        || trigger.to_zone != Some(AbilityZone::Graveyard)
        || !target_is_creature(catalog, ability)
        || !matches!(
            decode_static_operation(continuous),
            Ok(StaticOperation::CantBeRegenerated { target_capture })
                if target_capture == schedule.subject.tag
        )
    {
        return Err(invalid("target protection and delayed exile schedule"));
    }
    output.text(" can't be regenerated this turn. Damage that would be dealt to that creature this turn can't be prevented or dealt instead to another permanent or player. When the creature dies this turn, exile the creature.");
    Ok(())
}

fn append_rule_immediate(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    schedule: &CapturedSchedule,
    rule: CapturedRuleKind,
) -> Result<(), RulesTextErrorKind> {
    if !ability.programs.continuous.is_empty() {
        return Err(invalid("rule-only schedule"));
    }
    let direct_spell_rule =
        ability.kind == crate::AbilityKind::Spell && rule == CapturedRuleKind::CantBlock;
    if direct_spell_rule {
        output.text(" ");
    } else {
        output.text(if target_is_creature(catalog, ability) {
            ". That creature "
        } else {
            ". That permanent "
        });
    }
    match rule {
        CapturedRuleKind::AttackIfAble if schedule.duration == DurationKind::UntilEndOfTurn => {
            output.text("attacks this turn if able.");
        }
        CapturedRuleKind::AttackIfAble => {
            output.text("attacks if able ");
            append_duration_words(output, &schedule.duration, false)?;
            output.text(".");
        }
        CapturedRuleKind::CantBlock => {
            output.text("can't block ");
            if direct_spell_rule && schedule.duration == DurationKind::UntilEndOfTurn {
                output.text("this turn");
            } else {
                append_duration_words(output, &schedule.duration, false)?;
            }
            output.text(".");
        }
        CapturedRuleKind::AssignsNoCombatDamage => {
            output.text("assigns no combat damage ");
            append_duration_words(output, &schedule.duration, false)?;
            output.text(".");
        }
        CapturedRuleKind::CantBlockSource
        | CapturedRuleKind::CantRegenerate
        | CapturedRuleKind::CantRegenerateDamagedBySource
        | CapturedRuleKind::CantPreventOrRedirectDamageToObject
        | CapturedRuleKind::ExileDamagedBySourceInsteadOfDying
        | CapturedRuleKind::RememberLinkedExilePayment
        | CapturedRuleKind::RestoreLinkedExilePayment
        | CapturedRuleKind::CantAttack
        | CapturedRuleKind::CastSpellsAsThoughFlash
        | CapturedRuleKind::PlayerLifeTotalLocked
        | CapturedRuleKind::PlayerProtectionFromEverything
        | CapturedRuleKind::Goad
        | CapturedRuleKind::Detain
        | CapturedRuleKind::MustBeBlockedIfAble
        | CapturedRuleKind::MustBeBlockedByAllAble
        | CapturedRuleKind::BlockIfAble
        | CapturedRuleKind::ExileControlledPermanentsUntilEndStep
        | CapturedRuleKind::ExileDyingCreatures
        | CapturedRuleKind::ExileDyingOpposingCreatures
        | CapturedRuleKind::ExilePermanentsDamagedBySourceInsteadOfDying
        | CapturedRuleKind::ExileOwnedCardsInsteadOfGraveyard
        | CapturedRuleKind::LastingGoad
        | CapturedRuleKind::PlaneswalkByDieIsChaos
        | CapturedRuleKind::BlankPlanarRollsAreChaos => {
            return Err(invalid("unsupported captured rule rendering"));
        }
        CapturedRuleKind::ControlBlockers | CapturedRuleKind::ControlOpposingBlockers => {
            return Err(invalid("schedule.captured_rule"));
        }
    }
    Ok(())
}

fn append_scheduled_payload(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    schedule: &CapturedSchedule,
    payload: &Payload,
    trigger: &crate::TriggerDefinition,
) -> Result<(), RulesTextErrorKind> {
    let choose_target = matches!(schedule.immediate, Immediate::Rule(_));
    if let Some(boundary) = schedule.boundary {
        if append_scheduled_boundary_payload(
            output, catalog, face, schedule, payload, ability, boundary,
        )? && (payload.attacked.is_none() || choose_target)
        {
            super::schedule_render::append_boundary_words(output, boundary);
            if let Some(attacked) = payload.attacked {
                output.text(if attacked {
                    " if it attacked this turn"
                } else {
                    " if it didn't attack this turn"
                });
            }
            output.text(".");
        }
    } else if matches!(payload.action, PayloadAction::SacrificeBoth) {
        append_mutual_sacrifice_payload(output, catalog, face, schedule, ability, trigger)?;
    } else {
        append_zone_change_payload(output, catalog, face, ability, schedule, payload, trigger)?;
    }
    Ok(())
}

fn append_zone_change_payload(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    schedule: &CapturedSchedule,
    payload: &Payload,
    trigger: &crate::TriggerDefinition,
) -> Result<(), RulesTextErrorKind> {
    if payload.attacked.is_some() {
        return Err(invalid("unconditional zone-change payload"));
    }
    if schedule.duration == DurationKind::UntilEndOfTurn {
        output.text("When ");
    } else {
        append_duration_words(output, &schedule.duration, true)?;
        output.text(", when ");
    }
    if schedule.source_release {
        output.extend(object_subject(catalog, face, false));
    } else {
        output.text(target_reference(catalog, ability));
    }
    if !schedule.source_release
        && trigger.from_zone == Some(AbilityZone::Battlefield)
        && trigger.to_zone == Some(AbilityZone::Graveyard)
        && target_is_creature(catalog, ability)
    {
        output.text(" dies");
    } else if trigger.from_zone == Some(AbilityZone::Battlefield)
        && trigger.to_zone == Some(AbilityZone::Any)
    {
        output.text(" leaves the battlefield");
    } else {
        output.text(" is put into ");
        output.token(RulesTextToken::Zone(
            trigger.to_zone.ok_or(invalid("delayed destination"))?,
        ));
        output.text(" from ");
        output.token(RulesTextToken::Zone(
            trigger.from_zone.ok_or(invalid("delayed origin"))?,
        ));
    }
    if schedule.duration == DurationKind::UntilEndOfTurn {
        output.text(" this turn");
    }
    output.text(", ");
    append_payload_verb(output, payload.action, false)?;
    if schedule.source_release {
        output.text(target_reference(catalog, ability));
    } else {
        output.extend(object_subject(catalog, face, false));
    }
    append_payload_destination(output, payload.action);
    output.text(".");
    if matches!(
        payload.action,
        PayloadAction::Destroy {
            regeneration_allowed: false
        }
    ) {
        output.text(" A creature destroyed this way can't be regenerated.");
    }
    Ok(())
}

fn schedule_targets_are_valid(ability: &AbilityDefinition, target: bool) -> bool {
    if !target {
        return ability.targets.is_empty();
    }
    matches!(ability.targets.as_slice(), [target] if target.minimum == 1
        && target.maximum == 1
        && target.chooser == crate::TargetChooser::AbilityController)
}

fn append_scheduled_boundary_payload(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    schedule: &CapturedSchedule,
    payload: &Payload,
    ability: &AbilityDefinition,
    boundary: ScheduleBoundaryKind,
) -> Result<bool, RulesTextErrorKind> {
    if matches!(payload.action, PayloadAction::RandomSacrifice) {
        append_random_sacrifice_payload(output, catalog, schedule, ability, boundary)?;
        Ok(false)
    } else {
        append_boundary_payload(output, catalog, face, schedule, payload, ability)?;
        Ok(true)
    }
}

fn append_random_sacrifice_payload(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    schedule: &CapturedSchedule,
    ability: &AbilityDefinition,
    boundary: ScheduleBoundaryKind,
) -> Result<(), RulesTextErrorKind> {
    if schedule.subject.kind != CaptureKind::LockedTarget || !target_is_creature(catalog, ability) {
        return Err(invalid("random target-sacrifice schedule"));
    }
    output.text("Flip a coin");
    super::schedule_render::append_boundary_words(output, boundary);
    output.text(". If you lose the flip, sacrifice ");
    output.text(target_reference(catalog, ability));
    output.text(".");
    Ok(())
}

fn append_damage_history_rules(
    output: &mut TokenBuilder,
    rules: [CapturedRuleKind; 2],
) -> Result<(), RulesTextErrorKind> {
    if rules
        != [
            CapturedRuleKind::CantRegenerateDamagedBySource,
            CapturedRuleKind::ExileDamagedBySourceInsteadOfDying,
        ]
    {
        return Err(invalid("target pump damage-history rules"));
    }
    output.text(" If the creature deals damage to a creature this turn, the creature dealt damage can't be regenerated this turn. If a creature dealt damage by the targeted creature would die this turn, exile that creature instead.");
    Ok(())
}

fn append_mutual_sacrifice_payload(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    schedule: &CapturedSchedule,
    ability: &AbilityDefinition,
    trigger: &crate::TriggerDefinition,
) -> Result<(), RulesTextErrorKind> {
    if schedule.duration != DurationKind::UntilEndOfTurn
        || trigger.from_zone != Some(AbilityZone::Battlefield)
        || trigger.to_zone != Some(AbilityZone::Any)
        || !target_is_creature(catalog, ability)
    {
        return Err(invalid("mutual zone-change sacrifice payload"));
    }
    output.text("When ");
    output.extend(object_subject(catalog, face, false));
    output.text(" leaves the battlefield this turn, sacrifice ");
    output.text(target_reference(catalog, ability));
    output.text(". When the creature leaves the battlefield this turn, sacrifice ");
    output.extend(object_subject(catalog, face, false));
    output.text(".");
    Ok(())
}

fn render_spell_cast_schedule(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    duration: &DurationKind,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if ability.kind != crate::AbilityKind::Activated
        || ability.activation.is_none()
        || ability.trigger.is_some()
        || !ability.targets.is_empty()
        || !ability.programs.continuous.is_empty()
        || *duration != DurationKind::UntilEndOfTurn
    {
        return Err(invalid("spell-cast delayed counter activation"));
    }
    let linked = catalog
        .linked_ability_pair(ability.id)
        .and_then(|id| catalog.ability(id))
        .ok_or(invalid("linked spell-cast counter trigger"))?;
    let trigger = linked
        .trigger
        .as_ref()
        .ok_or(invalid("linked spell-cast trigger metadata"))?;
    if trigger.event != crate::TriggerEventKind::SpellCast
        || trigger.step.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.controller_scope != crate::TriggerControllerScope::SourceController
        || trigger.subject != crate::TriggerSubject::Any
        || trigger.exclude_source
        || trigger.object_filter.is_none()
    {
        return Err(invalid("linked spell-cast trigger shape"));
    }
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Until end of turn, ");
    output.extend(
        super::trigger_dynamic_render::render_counter_trigger_lowercase(catalog, face, linked)?,
    );
    output.extend(activation_suffix(
        catalog,
        face,
        ability
            .activation
            .as_ref()
            .ok_or(invalid("spell-cast activation"))?,
    ));
    Ok(output.finish())
}

fn append_contributions(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    schedule: &CapturedSchedule,
    target_power: bool,
) -> Result<(), RulesTextErrorKind> {
    let mut modifier = None;
    let mut keywords = Vec::new();
    let mut restriction = None;
    // Oracle writes a constant stat change before the granted keywords, and a
    // power-derived one after them so its trailing "where X" clause reads on
    // the whole sentence.
    let modifier_first = !target_power;
    for id in &ability.programs.continuous {
        let program = catalog
            .program(*id)
            .ok_or(invalid("scheduled contribution"))?;
        if program.captures.first() != Some(&schedule.subject) {
            return Err(invalid("scheduled contribution subject"));
        }
        match decode_static_operation(program)
            .map_err(|_| invalid("complete scheduled contribution"))?
        {
            StaticOperation::GrantKeyword {
                target_capture,
                keyword,
            } if target_capture == schedule.subject.tag => keywords.push(keyword),
            StaticOperation::ModifyConstantPowerToughness {
                target_capture,
                power,
                toughness,
            } if target_capture == schedule.subject.tag && !target_power && modifier.is_none() => {
                modifier = Some((power, toughness));
            }
            StaticOperation::ModifyCapturedPowerToughness {
                target_capture,
                power_capture,
                toughness_capture,
            } if target_power
                && modifier.is_none()
                && target_capture == schedule.subject.tag
                && power_capture == target_capture + 1
                && toughness_capture == target_capture + 2 =>
            {
                modifier = Some((0, 0));
            }
            StaticOperation::CantBeBlocked { target_capture }
                if target_capture == schedule.subject.tag && restriction.is_none() =>
            {
                restriction = Some(" can't block this turn.");
            }
            StaticOperation::CantBeRegenerated { target_capture }
                if target_capture == schedule.subject.tag && restriction.is_none() =>
            {
                restriction = Some(" can't be regenerated this turn.");
            }
            _ => return Err(invalid("independent scheduled stat and keyword parts")),
        }
    }
    if let Some(restriction) = restriction {
        if modifier.is_some() || !keywords.is_empty() {
            return Err(invalid("independent scheduled restriction parts"));
        }
        output.text(restriction);
        return Ok(());
    }
    if ability.programs.continuous.is_empty() || (target_power && modifier.is_none()) {
        return Err(invalid("nonempty scheduled contribution group"));
    }
    let source_pump_keyword = schedule.subject.kind == CaptureKind::SourceAtCreation
        && modifier.is_some()
        && !keywords.is_empty();
    if modifier_first {
        if let Some((power, toughness)) = modifier {
            output.text(" gets ");
            if target_power {
                output.text("+X/+0");
            } else {
                append_power_toughness_modifier(
                    output,
                    NumberExpr::Constant(power),
                    NumberExpr::Constant(toughness),
                );
            }
        }
        for (index, keyword) in keywords.iter().enumerate() {
            output.text(if index == 0 && modifier.is_some() {
                " and gains "
            } else if index == 0 {
                " gains "
            } else {
                " and "
            });
            append_keyword(output, catalog, *keyword)?;
        }
    } else {
        for (index, keyword) in keywords.iter().enumerate() {
            output.text(if index == 0 { " gains " } else { " and " });
            append_keyword(output, catalog, *keyword)?;
        }
        if let Some((power, toughness)) = modifier {
            output.text(if keywords.is_empty() {
                " gets "
            } else {
                " and gets "
            });
            if target_power {
                output.text("+X/+0");
            } else {
                append_power_toughness_modifier(
                    output,
                    NumberExpr::Constant(power),
                    NumberExpr::Constant(toughness),
                );
            }
        }
    }
    if !source_pump_keyword {
        output.text(" ");
        append_duration_words(output, &schedule.duration, false)?;
    }
    if target_power {
        output.text(", where X is its power");
    }
    output.text(".");
    Ok(())
}

fn append_boundary_payload(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    schedule: &CapturedSchedule,
    payload: &Payload,
    ability: &AbilityDefinition,
) -> Result<(), RulesTextErrorKind> {
    let rule = matches!(schedule.immediate, Immediate::Rule(_));
    if let Some(threshold) = schedule.threshold {
        output.text("If this ability has been activated ");
        output.token(number(i64::from(threshold), NumberStyle::Word));
        output.text(" or more times this turn, ");
    }
    if payload.attacked.is_some() && !rule {
        output.text(if schedule.threshold.is_some() {
            "at the beginning of "
        } else {
            "At the beginning of "
        });
        super::schedule_render::append_boundary_subject(
            output,
            schedule
                .boundary
                .ok_or(invalid("conditional schedule boundary"))?,
            "your",
        );
        output.text(", ");
    }
    let capitalized = schedule.threshold.is_none() && (payload.attacked.is_none() || rule);
    let mechanic = catalog
        .registries
        .mechanics
        .get(ability.mechanic)
        .map(|entry| entry.external_id.as_str())
        .ok_or(RulesTextErrorKind::MissingMechanic)?;
    let target_sacrifice = matches!(payload.action, PayloadAction::Sacrifice)
        && schedule.subject.kind == CaptureKind::LockedTarget
        && !rule
        && mechanic == "continuous.target_pump_and_delayed_sacrifice";
    let source_pump_keyword_sacrifice = matches!(payload.action, PayloadAction::Sacrifice)
        && schedule.subject.kind == CaptureKind::SourceAtCreation
        && ability.programs.continuous.len() == 2;
    if matches!(payload.action, PayloadAction::Draw) {
        output.text(if capitalized {
            "Draw a card"
        } else {
            "draw a card"
        });
    } else if target_sacrifice || source_pump_keyword_sacrifice {
        output.text(if capitalized {
            "Its controller sacrifices it"
        } else {
            "its controller sacrifices it"
        });
    } else {
        append_payload_verb(output, payload.action, capitalized)?;
        if schedule.subject.kind == CaptureKind::SourceAtCreation {
            output.extend(object_subject(catalog, face, false));
        } else if matches!(payload.action, PayloadAction::Sacrifice) {
            output.text("it");
        } else {
            output.text(if rule {
                "it"
            } else {
                target_reference(catalog, ability)
            });
        }
    }
    append_payload_destination(output, payload.action);
    if let Some(attacked) = payload.attacked
        && !rule
    {
        output.text(if attacked {
            " if it attacked this turn."
        } else {
            " if it didn't attack this turn."
        });
    }
    Ok(())
}

fn target_reference(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> &'static str {
    if target_is_creature(catalog, ability) {
        "that creature"
    } else {
        "that permanent"
    }
}

fn target_is_creature(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    let creature = catalog
        .registries
        .card_types
        .id_for(crate::PermanentType::Creature.oracle_name());
    match &ability.targets[0].predicate {
        TargetPredicate::CreatureToughnessAtMost { .. }
        | TargetPredicate::ActivePlayerContinuousCreatureWithoutSubtypes(_) => true,
        TargetPredicate::PermanentTypes(types)
            if creature.is_some_and(|id| types.as_slice() == [id]) =>
        {
            true
        }
        TargetPredicate::PermanentCharacteristics { required_types, .. }
            if creature.is_some_and(|id| required_types.contains(&id)) =>
        {
            true
        }
        _ => false,
    }
}

/// A paired sacrifice names both subjects, so it has no single verb here and a
/// decoded artifact that claims one is rejected instead of rendered.
fn append_payload_verb(
    output: &mut TokenBuilder,
    action: PayloadAction,
    capitalized: bool,
) -> Result<(), RulesTextErrorKind> {
    output.text(match (action, capitalized) {
        (PayloadAction::Destroy { .. }, true) => "Destroy ",
        (PayloadAction::Destroy { .. }, false) => "destroy ",
        (PayloadAction::Sacrifice, true) => "Sacrifice ",
        (PayloadAction::Sacrifice, false) => "sacrifice ",
        (PayloadAction::RandomSacrifice, _) => {
            return Err(invalid("random payload needs its own renderer"));
        }
        (PayloadAction::SacrificeBoth, _) => return Err(invalid("single payload subject")),
        (PayloadAction::OwnerHand, true) => "Return ",
        (PayloadAction::OwnerHand, false) => "return ",
        (PayloadAction::Exile, true) => "Exile ",
        (PayloadAction::Exile, false) => "exile ",
        (PayloadAction::Draw, _) => return Err(invalid("single payload verb")),
    });
    Ok(())
}

fn append_payload_destination(output: &mut TokenBuilder, action: PayloadAction) {
    if matches!(action, PayloadAction::OwnerHand) {
        output.text(" to its owner's hand");
    }
}

fn append_keyword(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    keyword: GrantedKeyword,
) -> Result<(), RulesTextErrorKind> {
    let id = catalog
        .registries
        .keywords
        .id_for(keyword.oracle_name())
        .ok_or(RulesTextErrorKind::MissingSemanticToken(
            SemanticTokenKind::Keyword,
        ))?;
    output.token(RulesTextToken::Keyword(id, TermCase::Lowercase));
    Ok(())
}

fn number(value: i64, style: NumberStyle) -> RulesTextToken {
    RulesTextToken::Number(NumberToken {
        expression: NumberExpr::Constant(value),
        style,
    })
}

fn invalid(contract: &'static str) -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape(contract)
}
