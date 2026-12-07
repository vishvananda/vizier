//! Render the capture-free next-upkeep draw family from its typed schedule.

use vizier_rules::{
    ActionKind, DurationKind, Operation, Program, ProgramKind, ProposalKind, Register,
    ScheduleBoundaryKind, ScheduleStep, ValueType,
};

use super::decode::ProgramDecoder;
use super::fragments::{TokenBuilder, ability_activation_prefix, activation_suffix, target_phrase};
use super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, ActivationAuthority, ActivationTiming,
    ActivationTracking, DefinitionCatalog, GrantedKeyword, ManaKind, NumberExpr, StaticOperation,
    TargetChooser, TargetPredicate, decode_static_operation,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(invalid("scheduled draw resolution"))?;
    let schedule = scheduled(program)?;
    validate_delayed_draw(catalog, ability, schedule.boundary)?;
    if matches!(ability.kind, AbilityKind::Spell | AbilityKind::Activated)
        && matches!(
            schedule.immediate,
            [
                Operation::ConstInt { .. },
                Operation::ApplyAction {
                    kind: ActionKind::InspectLibraryTop,
                    ..
                },
            ]
        )
    {
        return render_library(catalog, face, ability, program, schedule.boundary);
    }
    match ability.kind {
        AbilityKind::Activated => match schedule.immediate {
            [
                Operation::ConstBool { value: true, .. },
                Operation::ApplyAction {
                    kind: ActionKind::InspectHand,
                    item_bound: 1,
                    ..
                },
            ] => render_random_hand(catalog, face, ability, &schedule),
            _ => render_paid_mana(catalog, face, ability, &schedule),
        },
        AbilityKind::Spell if ability.programs.continuous.is_empty() => {
            if is_hand_inspection(schedule.immediate) {
                render_hand_inspection_spell(catalog, ability, &schedule)
            } else {
                render_life_gain(catalog, ability, &schedule)
            }
        }
        AbilityKind::Spell => render_haste_and_untap(catalog, face, ability, &schedule),
        AbilityKind::Triggered | AbilityKind::Static => {
            Err(invalid("activated or spell scheduled draw"))
        }
    }
}

fn render_library(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    program: &Program,
    boundary: ScheduleBoundaryKind,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let decoder = ProgramDecoder::new(program)?;
    let mut output = TokenBuilder::default();
    if ability.activation.is_some() {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    super::private_inspection_render::append_library(&mut output, "Look", ability, &decoder)?;
    append_draw(
        &mut output,
        boundary,
        ability.kind == AbilityKind::Spell,
        false,
    );
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

fn is_hand_inspection(immediate: &[Operation]) -> bool {
    matches!(
        immediate,
        [
            Operation::ConstBool {
                value: false, ..
            },
            Operation::ApplyAction {
                kind: ActionKind::InspectHand,
                inputs,
                continuation_slot: None,
                item_bound: 1,
            }
        ] if inputs.len() == 3
    )
}

pub(super) fn append_to_rendered(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    tokens: &mut Vec<RulesTextToken>,
) -> Result<(), RulesTextErrorKind> {
    if matches!(
        catalog
            .registries
            .mechanics
            .get(ability.mechanic)
            .map(|entry| entry.external_id.as_str()),
        Some("turn.schedule_typed_effect" | "turn.schedule_cancellable_effect" | "effects.ordered")
    ) {
        return Ok(());
    }
    let Some(program) = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
    else {
        return Ok(());
    };
    if !program.operations.iter().any(|operation| {
        matches!(operation,
            Operation::ConstScheduleBoundary { value, .. }
                if *value == ScheduleBoundaryKind::any(ScheduleStep::Upkeep)
        )
    }) {
        return Ok(());
    }
    let schedule = scheduled(program)?;
    if schedule.immediate.is_empty() {
        return Ok(());
    }
    validate_delayed_draw(catalog, ability, schedule.boundary)?;
    let mut output = TokenBuilder::default();
    append_draw(&mut output, schedule.boundary, true, false);
    tokens.extend(output.finish());
    Ok(())
}

struct Scheduled<'a> {
    immediate: &'a [Operation],
    parameters: &'a [Register],
    ability: Register,
    boundary: ScheduleBoundaryKind,
}

fn scheduled(program: &Program) -> Result<Scheduled<'_>, RulesTextErrorKind> {
    ProgramDecoder::new(program)?;
    if !matches!(
        program.kind,
        ProgramKind::Resolution | ProgramKind::ActivatedCost
    ) {
        return Err(invalid("capture-free scheduled draw program"));
    }
    if program.operations.len() < 3 {
        return Err(invalid("scheduled draw registration tail"));
    }
    let Some((immediate, tail)) = program
        .operations
        .split_at_checked(program.operations.len() - 3)
    else {
        return Err(invalid("scheduled draw registration tail"));
    };
    let [
        Operation::ConstScheduleBoundary {
            out: boundary,
            value,
        },
        Operation::ApplyAction {
            kind: ActionKind::ScheduleProgram,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = tail
    else {
        return Err(invalid("scheduled draw registration tail"));
    };
    let [ability, scheduled_boundary] = inputs.as_slice() else {
        return Err(invalid("scheduled draw ability input"));
    };
    if boundary.value_type != ValueType::ScheduleBoundary
        || ability.value_type != ValueType::Ability
        || !program.parameters.contains(ability)
        || *value != ScheduleBoundaryKind::any(ScheduleStep::Upkeep)
        || inputs.as_slice() != [*ability, *scheduled_boundary]
        || *scheduled_boundary != *boundary
    {
        return Err(invalid("controller upkeep scheduled draw"));
    }
    Ok(Scheduled {
        immediate,
        parameters: &program.parameters,
        ability: *ability,
        boundary: *value,
    })
}

fn validate_delayed_draw(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    boundary: ScheduleBoundaryKind,
) -> Result<(), RulesTextErrorKind> {
    let (linked, _) = super::schedule_payload::linked_companion(catalog, ability, Some(boundary))
        .ok_or(invalid("linked upkeep draw ability"))?;
    if linked.kind != AbilityKind::Triggered
        || linked.activation.is_some()
        || !linked.targets.is_empty()
        || !linked.programs.continuous.is_empty()
        || linked
            .programs
            .resolution
            .is_none_or(|id| catalog.program(id).is_none())
    {
        return Err(invalid("linked upkeep draw ability shape"));
    }
    let program = linked
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(invalid("linked upkeep draw resolution"))?;
    let decoder = ProgramDecoder::new(program)?;
    if program.kind != ProgramKind::TriggerResolution || !program.captures.is_empty() {
        return Err(invalid("linked upkeep draw resolution shape"));
    }
    let [player, count] = decoder.unique_proposal(ProposalKind::Draw)? else {
        return Err(invalid("linked upkeep draw proposal"));
    };
    let [parameter] = program.parameters.as_slice() else {
        return Err(invalid("linked upkeep draw player parameter"));
    };
    if parameter.value_type != ValueType::Player
        || *player != *parameter
        || decoder.integer(*count)? != 1
    {
        return Err(invalid("one controller upkeep draw"));
    }
    Ok(())
}

fn render_random_hand(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    schedule: &Scheduled<'_>,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let target = single_target(ability, &TargetPredicate::Player)?;
    let [subject, viewer, _linked_ability] = schedule_parameters(schedule)? else {
        return Err(invalid("random hand schedule parameters"));
    };
    let [
        Operation::ConstBool {
            out: random,
            value: true,
        },
        Operation::ApplyAction {
            kind: ActionKind::InspectHand,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
    ] = schedule.immediate
    else {
        return Err(invalid("random hand inspection action"));
    };
    if subject.value_type != ValueType::Player
        || viewer.value_type != ValueType::Player
        || inputs.as_slice() != [*viewer, *subject, *random]
        || *subject != schedule.parameters[0]
    {
        return Err(invalid("random hand inspection operands"));
    }
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Look at a card at random in target ");
    output.extend(target_phrase(catalog, target)?);
    output.text("'s hand.");
    append_draw(&mut output, schedule.boundary, false, true);
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

fn render_hand_inspection_spell(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    schedule: &Scheduled<'_>,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let target = single_target(ability, &TargetPredicate::Player)?;
    let [subject, viewer, _linked_ability] = schedule_parameters(schedule)? else {
        return Err(invalid("spell hand inspection schedule parameters"));
    };
    let [
        Operation::ConstBool {
            out: random,
            value: false,
        },
        Operation::ApplyAction {
            kind: ActionKind::InspectHand,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
    ] = schedule.immediate
    else {
        return Err(invalid("spell hand inspection action"));
    };
    if subject.value_type != ValueType::Player
        || viewer.value_type != ValueType::Player
        || inputs.as_slice() != [*viewer, *subject, *random]
    {
        return Err(invalid("spell hand inspection operands"));
    }
    let mut output = TokenBuilder::default();
    output.text("Look at ");
    output.extend(target_phrase(catalog, target)?);
    output.text("'s hand.");
    append_draw(&mut output, schedule.boundary, true, false);
    Ok(output.finish())
}

fn render_paid_mana(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    schedule: &Scheduled<'_>,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if !ability.targets.is_empty() {
        return Err(invalid("paid mana scheduled draw targets"));
    }
    let activation = ability
        .activation
        .as_ref()
        .ok_or(invalid("paid mana activation"))?;
    let expected = [
        ManaKind::White,
        ManaKind::Blue,
        ManaKind::Black,
        ManaKind::Red,
        ManaKind::Green,
    ];
    if activation.mana_kind_choices.as_slice() != expected {
        return Err(invalid("any-color paid mana choices"));
    }
    let [player, resource, _linked_ability] = schedule_parameters(schedule)? else {
        return Err(invalid("paid mana schedule parameters"));
    };
    let [
        Operation::ConstInt {
            out: amount,
            value: count,
        },
        Operation::ConstInt {
            out: validation,
            value: vizier_rules::RESOURCE_VALIDATION_NONE,
        },
        Operation::ApplyAction {
            kind: ActionKind::AddValidatedResource,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
    ] = schedule.immediate
    else {
        return Err(invalid("paid any-color mana action"));
    };
    if player.value_type != ValueType::Player
        || resource.value_type != ValueType::Int
        || !(1..=i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)).contains(count)
        || inputs.as_slice() != [*player, *resource, *amount, *validation]
    {
        return Err(invalid("paid any-color mana operands"));
    }
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Add ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: NumberExpr::Constant(*count),
        style: NumberStyle::Word,
    }));
    output.text(if *count == 1 {
        " mana of any color."
    } else {
        " mana of any one color."
    });
    append_draw(&mut output, schedule.boundary, false, false);
    output.extend(activation_suffix(catalog, face, activation));
    Ok(output.finish())
}

fn render_life_gain(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    schedule: &Scheduled<'_>,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if !ability.targets.is_empty() || ability.activation.is_some() {
        return Err(invalid("spell life gain scheduled draw shape"));
    }
    let [player, _linked_ability] = schedule_parameters(schedule)? else {
        return Err(invalid("life gain schedule parameters"));
    };
    let [
        Operation::ConstInt {
            out: amount,
            value: 1,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::LifeChange,
            inputs,
        },
    ] = schedule.immediate
    else {
        return Err(invalid("spell life gain proposal"));
    };
    if player.value_type != ValueType::Player || inputs.as_slice() != [*player, *amount] {
        return Err(invalid("spell life gain operands"));
    }
    let mut output = TokenBuilder::default();
    output.text("You gain ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: NumberExpr::Constant(1),
        style: NumberStyle::Digits,
    }));
    output.text(" life.");
    append_draw(&mut output, schedule.boundary, true, false);
    let _ = catalog;
    Ok(output.finish())
}

fn render_haste_and_untap(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    schedule: &Scheduled<'_>,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let creature = catalog
        .registries
        .card_types
        .id_for("Creature")
        .ok_or(invalid("creature card type"))?;
    let target_spec = single_target(ability, &TargetPredicate::PermanentTypes(vec![creature]))?;
    let [target, linked_ability] = schedule_parameters(schedule)? else {
        return Err(invalid("haste schedule parameters"));
    };
    let [
        Operation::ValidateTarget {
            target: validated,
            target_spec: 1,
        },
        Operation::ConstInt {
            out: keyword,
            value: keyword_value,
        },
        Operation::ConstInt {
            out: ordinal,
            value: ordinal_value,
        },
        Operation::Capture {
            capture_tag: target_capture,
            value: captured_target,
        },
        Operation::Capture {
            capture_tag: keyword_capture,
            value: captured_keyword,
        },
        Operation::ConstDuration {
            out: duration,
            value: duration_value,
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
    ] = schedule.immediate
    else {
        return Err(invalid("haste and untap immediate effect"));
    };
    if *validated != *target
        || *keyword_value != GrantedKeyword::Haste.runtime_tag()
        || *ordinal_value != i64::from(u32::MAX)
        || ordinal.value_type != ValueType::Int
        || *target_capture != 0
        || *captured_target != *target
        || *keyword_capture != 1
        || *captured_keyword != *keyword
        || *duration_value != DurationKind::UntilEndOfTurn
        || inputs.as_slice() != [*linked_ability, *duration]
    {
        return Err(invalid("haste and untap immediate operands"));
    }
    let [haste_id, untap_id] = ability.programs.continuous.as_slice() else {
        return Err(invalid("haste and untap continuous contributions"));
    };
    let haste = catalog
        .program(*haste_id)
        .ok_or(invalid("haste continuous contribution"))?;
    let untap = catalog
        .program(*untap_id)
        .ok_or(invalid("untap continuous contribution"))?;
    match decode_static_operation(haste)
        .map_err(|_| invalid("typed haste continuous contribution"))?
    {
        StaticOperation::GrantKeyword {
            target_capture: 0,
            keyword: GrantedKeyword::Haste,
        } => {}
        _ => return Err(invalid("haste continuous contribution")),
    }
    let StaticOperation::GrantAbility {
        independent: false,
        ordinal: granted_ordinal,
        only_if_no_rampage: false,
    } = decode_static_operation(untap)
        .map_err(|_| invalid("typed untap continuous contribution"))?
    else {
        return Err(invalid("untap continuous contribution"));
    };
    if untap.captures.as_slice()
        != [vizier_rules::CaptureSpec {
            tag: 0,
            kind: vizier_rules::CaptureKind::LockedTarget,
            value_type: ValueType::Target,
        }]
    {
        return Err(invalid("untap continuous contribution captures"));
    }
    let granted = catalog
        .ability_on_owner(ability.owner, granted_ordinal)
        .and_then(|id| catalog.ability(id))
        .ok_or(invalid("registered granted untap ability"))?;
    let mut output = TokenBuilder::default();
    output.text("Until end of turn, target ");
    output.extend(target_phrase(catalog, target_spec)?);
    output.text(" gains haste and \"");
    output.extend(render_granted_untap(catalog, face, granted)?);
    output.text("\"");
    append_draw(&mut output, schedule.boundary, true, false);
    Ok(output.finish())
}

pub(super) fn render_granted_untap(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    granted: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if granted.kind != AbilityKind::Activated
        || !granted.targets.is_empty()
        || !granted.additional_costs.is_empty()
    {
        return Err(invalid("granted untap ability definition"));
    }
    let activation = granted
        .activation
        .as_ref()
        .ok_or(invalid("granted untap activation"))?;
    if activation.mana_cost.is_none()
        || activation.taps_source
        || activation.source_disposition != crate::ActivationSourceDisposition::None
        || activation.source_counter_cost.is_some()
        || activation.is_mana_ability
        || !activation.mana_kind_choices.is_empty()
        || !activation.conditions.is_empty()
        || !activation.mana_spend_restrictions.is_empty()
        || activation.timing != ActivationTiming::Any
        || activation.tracking != ActivationTracking::OnceEachTurn
        || activation.authority != ActivationAuthority::Controller
    {
        return Err(invalid("granted untap activation restrictions"));
    }
    let program = granted
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(invalid("granted untap resolution"))?;
    let [target] = program.parameters.as_slice() else {
        return Err(invalid("granted untap target parameter"));
    };
    let [
        Operation::ValidateTarget {
            target: validated,
            target_spec,
        },
        Operation::ConstBool {
            out: tapped,
            value: false,
        },
        Operation::ApplyAction {
            kind: ActionKind::SetObjectTapped,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid("granted untap resolution"));
    };
    if program.kind != ProgramKind::Resolution
        || !program.captures.is_empty()
        || target.value_type != ValueType::Target
        || *validated != *target
        || !matches!(
            *target_spec,
            1 | vizier_rules::LIVE_SOURCE_OBJECT_TARGET_SPEC
                | vizier_rules::CONTROLLED_SOURCE_OBJECT_TARGET_SPEC
        )
        || inputs.as_slice() != [*target, *tapped]
    {
        return Err(invalid("granted untap resolution operands"));
    }
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, granted)?);
    output.text("Untap this creature.");
    // The Ice Age wording predates the current "each turn" wording, while
    // the typed tracking still records the once-per-turn restriction.
    output.text(" Activate only once.");
    Ok(output.finish())
}

fn schedule_parameters<'a>(
    schedule: &'a Scheduled<'_>,
) -> Result<&'a [Register], RulesTextErrorKind> {
    // The source program's ability register is the final parameter in all
    // capture-free schedules; the preceding registers retain the immediate
    // effect's typed operands.
    if schedule.parameters.last().copied() != Some(schedule.ability) {
        return Err(invalid("scheduled draw ability parameter"));
    }
    Ok(schedule.parameters)
}

fn single_target<'a>(
    ability: &'a AbilityDefinition,
    predicate: &TargetPredicate,
) -> Result<&'a crate::TargetGroupDefinition, RulesTextErrorKind> {
    let [target] = ability.targets.as_slice() else {
        return Err(invalid("one scheduled draw target"));
    };
    if target.minimum != 1
        || target.maximum != 1
        || !target.distinct
        || target.chooser != TargetChooser::AbilityController
        || target.predicate != *predicate
    {
        return Err(invalid("scheduled draw target definition"));
    }
    Ok(target)
}

fn append_draw(
    output: &mut TokenBuilder,
    boundary: ScheduleBoundaryKind,
    new_line: bool,
    controller_pronoun: bool,
) {
    debug_assert_eq!(boundary, ScheduleBoundaryKind::any(ScheduleStep::Upkeep));
    output.text(if new_line { "\n" } else { " " });
    output.text(if controller_pronoun {
        "You draw"
    } else {
        "Draw"
    });
    output.text(" a card at the beginning of the next turn's upkeep.");
}

fn invalid(detail: &'static str) -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape(detail)
}
