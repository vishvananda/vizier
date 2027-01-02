use super::query::RulesQuery;
use super::{
    EngineFault,
    evaluator::{ProgramCapture, ProgramCaptureValue, ProgramEffect},
};
use crate::state::{
    AffectedSetPolicy, Color, ContinuousEffect, ContinuousLayer, Duration, EffectId, EffectKind,
    EffectState, LIBRARY_SELECTION_DRAW_REPLACEMENT_CLASS, LayerPart, MagicEventKind,
    NEXT_DRAW_BODY_CLASS, OUTSIDE_GAME_DRAW_REPLACEMENT_CLASS, ObjectReference, ObjectRole,
    ReplacementEffect, RuleQueryEffect, RuleQueryKind, RulesSource, StackAbilityState, TargetRef,
    TypedValue,
};
use vizier_content_magic::{LandType, StaticOperation};
use vizier_core::{CheckedI64, ObjectId, PlayerId};
use vizier_rules::ProposalKind;

#[path = "effect_creation_ability.rs"]
mod ability;
#[path = "effect_creation_attached_object.rs"]
mod attached_object;
#[path = "effect_creation_attached_redirection.rs"]
mod attached_redirection;
#[path = "effect_creation_captures.rs"]
mod captures;
#[path = "effect_creation_chosen_colors.rs"]
mod chosen_colors;
#[path = "effect_creation_chosen_creature_type.rs"]
mod chosen_creature_type;
#[path = "effect_creation_constant.rs"]
mod constant;
#[path = "effect_creation_continuous.rs"]
mod continuous;
#[path = "effect_creation_keyword.rs"]
mod keyword;
#[cfg(test)]
#[path = "effect_part_group_tests.rs"]
mod part_group_tests;
#[path = "effect_creation_protection.rs"]
mod protection;
#[path = "effect_creation_supertype.rs"]
mod supertype;
use ability::{GRANTED_ABILITY_CAPTURES, targeted_grant_ability_program};
#[path = "effect_creation_borrowed.rs"]
pub(in crate::game) mod borrowed;
#[path = "effect_creation_schedule.rs"]
mod scheduled;
#[path = "effect_creation_source_control.rs"]
pub(in crate::game) mod source_control;
#[path = "effect_creation_source_tap.rs"]
mod source_tap;
use captures::{captured_basic_land_type, captured_color, captured_int, captured_player};
use continuous::{
    characteristic_target_capture, continuous_effect_count, creation_marker, mana_marker_active,
    mana_production_marker,
};

#[derive(Clone, Copy)]
pub(super) struct ContinuousEffectContext<'a> {
    pub source_object: &'a ObjectReference,
    /// The color words that the ability captured (rule 113.7a).
    pub color_words: Option<vizier_content_magic::ColorSet>,
    pub duration_source: &'a ObjectReference,
    pub controller: PlayerId,
    pub provenance_program: vizier_content_magic::ProgramId,
}

impl<'a> ContinuousEffectContext<'a> {
    pub(super) fn for_stack_ability(
        catalog: &vizier_content_magic::DefinitionCatalog,
        source_object: &'a ObjectReference,
        ability: &'a StackAbilityState,
    ) -> Self {
        Self {
            source_object,
            color_words: stack_color_words(catalog, ability),
            duration_source: &ability.source,
            controller: ability.controller,
            provenance_program: ability.program,
        }
    }
}

/// The words an activation captured, or a trigger whose source had a text
/// change. A reflexive trigger takes only the numbers of its creator.
fn stack_color_words(
    catalog: &vizier_content_magic::DefinitionCatalog,
    ability: &StackAbilityState,
) -> Option<vizier_content_magic::ColorSet> {
    use crate::state::StackAbilityKind as Kind;
    let words = match ability.kind {
        Kind::Activated => ability.captured.as_slice(),
        Kind::Triggered { .. } => {
            let definition = catalog.ability(ability.definition)?;
            super::activation_announcement::split_color_words(
                catalog,
                definition,
                &ability.captured,
            )
            .1
        }
        Kind::ReflexiveTriggered { .. } => return None,
    };
    super::activation_announcement::captured_color_words(words)
}

#[derive(Clone)]
pub(super) struct ContinuousEffectRequest<'a> {
    pub ability: vizier_content_magic::AbilityDefId,
    pub resolution: Option<vizier_content_magic::ProgramId>,
    pub duration: vizier_rules::DurationKind,
    pub captures: &'a [ProgramCapture],
}

struct ContinuousEffectMutation<'a> {
    source_ability: vizier_content_magic::AbilityDefId,
    contribution: vizier_content_magic::ProgramId,
    program: &'a vizier_rules::Program,
    captures: &'a [ProgramCapture],
    operation: &'a StaticOperation,
    target: Option<ObjectId>,
    prior_mutations: &'a [MagicEventKind],
}

pub(super) fn created_effect_count<'a>(
    engine: impl Into<RulesQuery<'a>>,
    effects: &[ProgramEffect],
) -> Result<usize, EngineFault> {
    let engine = engine.into();
    effects.iter().try_fold(0usize, |count, effect| {
        let created = match effect {
            ProgramEffect::CreateContinuousEffect {
                ability,
                resolution,
                captures,
                ..
            }
            | ProgramEffect::EntryContinuousEffect {
                ability,
                resolution,
                captures,
                ..
            } => continuous_effect_count(engine, *ability, *resolution, captures)?,
            ProgramEffect::AttachmentContinuousEffect { .. } => 1,
            _ => effect.live_effect_count(),
        };
        count
            .checked_add(created)
            .ok_or(EngineFault::EffectIdentity)
    })
}

pub(super) fn push_continuous_effect<'a>(
    engine: impl Into<RulesQuery<'a>>,
    effect_ids: &mut std::vec::IntoIter<EffectId>,
    context: ContinuousEffectContext<'_>,
    request: &ContinuousEffectRequest<'_>,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let engine = engine.into();
    let ability = engine
        .pack
        .catalog()
        .continuous_program_owner(request.ability)
        .ok_or(EngineFault::Characteristics)?;
    let contributions = continuous::contributions(ability, request.resolution);
    if contributions.is_empty() {
        return Err(EngineFault::Characteristics);
    }
    let Some(duration) = requested_duration(engine, ability, context, request)? else {
        return Ok(());
    };
    let mana_marker_active = mana_marker_active(engine, contributions, request.captures)?;
    let mut grouped: Option<EffectState> = None;
    let mut standalone_effects = Vec::new();
    for contribution in contributions {
        let program = engine
            .pack
            .catalog()
            .program(*contribution)
            .ok_or(EngineFault::Characteristics)?;
        let operation = vizier_content_magic::decode_static_operation(program)
            .map_err(|_| EngineFault::Characteristics)?;
        let standalone = mana_production_marker(&operation);
        if mana_marker_active && standalone.is_none() {
            continue;
        }
        if let Some(creation) = creation_marker(&operation)
            && !request
                .captures
                .iter()
                .any(|capture| capture.tag == creation)
        {
            continue;
        }
        if let Some(marker) = standalone
            && !request.captures.iter().any(|capture| capture.tag == marker)
        {
            continue;
        }
        let target_capture = characteristic_target_capture(program, &operation)?;
        let target = match target_capture {
            Some(target_capture) => {
                let Some(target) = captured_object(engine, request.captures, target_capture)?
                else {
                    continue;
                };
                Some(target)
            }
            None => None,
        };
        let standalone = standalone.is_some() || is_query_operation(&operation);
        let effect_id = match grouped.as_ref() {
            Some(effect) if !standalone => effect.id,
            _ => effect_ids
                .as_slice()
                .first()
                .copied()
                .ok_or(EngineFault::EffectIdentity)?,
        };
        let mutation_context = ContinuousEffectMutation {
            source_ability: request.ability,
            contribution: *contribution,
            program,
            captures: request.captures,
            operation: &operation,
            target,
            prior_mutations: mutations,
        };
        let Some(mutation) =
            continuous_effect_mutation(engine, effect_id, context, &mutation_context)?
        else {
            continue;
        };
        match mutation {
            MagicEventKind::EffectCreated(mut effect) => {
                effect.duration =
                    super::live_rules::window_deadline(engine, &operation, request.captures)?
                        .unwrap_or_else(|| duration.clone());
                if let vizier_rules::DurationKind::WhileConditions(conditions) = &request.duration {
                    if let EffectKind::Continuous(continuous) = &mut effect.kind {
                        continuous.duration_conditions.clone_from(conditions);
                    } else if is_source_control(&request.duration) {
                        effect.duration =
                            Duration::WhileSourceControlled(context.duration_source.clone());
                    } else if !matches!(effect.duration, Duration::WhileSourceRemainsTapped { .. })
                    {
                        // A rule keeps no condition, so it cannot hold this
                        // interval.
                        return Err(EngineFault::InvalidResolutionEffect);
                    }
                }
                if let Some(card) = super::duration_occurrence::exiled_source(
                    engine,
                    &effect.duration,
                    context.duration_source,
                ) {
                    effect.source = RulesSource::Object(card);
                } else if contributions.len() > 1 {
                    effect.source = RulesSource::Object(context.duration_source.clone());
                }
                // Rule-query contributions cannot join characteristic parts,
                // and each mana-production modification has independent
                // query captures, so each receives its own effect identity.
                if standalone {
                    effect_ids.next();
                    standalone_effects.push(*effect);
                } else if let Some(previous) = &mut grouped {
                    append_continuous_parts(previous, *effect)?;
                } else {
                    // A stale recipient or prohibited change creates no effect.
                    // Leave its identity for the next request in this
                    // transaction.
                    effect_ids.next();
                    grouped = Some(*effect);
                }
            }
            MagicEventKind::ObjectDesignationsChanged { .. } => mutations.push(mutation),
            _ => unreachable!("continuous effect creation returns an effect or marker event"),
        }
    }
    if let Some(effect) = grouped {
        mutations.push(MagicEventKind::EffectCreated(Box::new(effect)));
    }
    mutations.extend(
        standalone_effects
            .into_iter()
            .map(|effect| MagicEventKind::EffectCreated(Box::new(effect))),
    );
    Ok(())
}

/// Resolves the deadline of a continuous effect request.
///
/// A `SetBasicLandTypeUntilControllerUntap` contribution ends at the untap step
/// of the affected land's controller, whom `DurationKind` cannot name. Its
/// resolution program carries the placeholder deadline that the compiler and
/// the rules text share, and the affected object supplies the real one.
fn requested_duration<'a>(
    engine: impl Into<RulesQuery<'a>>,
    ability: &vizier_content_magic::AbilityDefinition,
    context: ContinuousEffectContext<'_>,
    request: &ContinuousEffectRequest<'_>,
) -> Result<Option<Duration>, EngineFault> {
    let engine = engine.into();
    let program = engine
        .pack
        .catalog()
        .program(
            *continuous::contributions(ability, request.resolution)
                .first()
                .ok_or(EngineFault::Characteristics)?,
        )
        .ok_or(EngineFault::Characteristics)?;
    // Rule 611.2b. An interval that reads only a counter of the affected
    // object is bound to that object. The source may leave first.
    if let vizier_rules::DurationKind::DuringNextTurn { capture } = request.duration {
        return next_turn_of(engine, request.captures, capture);
    }
    if let vizier_rules::DurationKind::WhileConditions(conditions) = &request.duration
        && reads_only_affected(conditions)
    {
        let operation = vizier_content_magic::decode_static_operation(program)
            .map_err(|_| EngineFault::Characteristics)?;
        let affected = match characteristic_target_capture(program, &operation)? {
            Some(tag) => captured_object(engine, request.captures, tag)?,
            None => None,
        };
        return Ok(affected.and_then(|affected| {
            admitted_duration(
                engine,
                &request.duration,
                &ObjectReference::Live(affected),
                context.controller,
            )
        }));
    }
    // Every other contribution, including one this decoder cannot describe,
    // keeps the deadline its resolution program requested.
    let Ok(StaticOperation::SetCapturedBasicLandType {
        target_capture,
        until_controller_untap: true,
        ..
    }) = vizier_content_magic::decode_static_operation(program)
    else {
        return Ok(admitted_duration(
            engine,
            &request.duration,
            context.duration_source,
            context.controller,
        ));
    };
    let Some(affected) = captured_object(engine, request.captures, target_capture)? else {
        return Ok(None);
    };
    Ok(Some(Duration::UntilControllerUntap(ObjectReference::Live(
        affected,
    ))))
}

pub(super) fn is_query_operation(operation: &StaticOperation) -> bool {
    matches!(
        operation,
        StaticOperation::PlayersCantCastSpells
            | StaticOperation::ProtectionFromCapturedColors { .. }
            | StaticOperation::CantBeBlocked { .. }
            | StaticOperation::CantBeRegenerated { .. }
            | StaticOperation::CantBeBlockedByWallsForTarget { .. }
            | StaticOperation::TimedObjectRule { .. }
            | StaticOperation::TimedBlockRequirement { .. }
            | StaticOperation::CantBeBlockedByObjects { .. }
            | StaticOperation::RuleMatching { .. }
            | StaticOperation::PlayerRule { .. }
            | StaticOperation::CanAttackAsThoughNoDefenderForTarget { .. }
    )
}

fn append_continuous_parts(
    effect: &mut EffectState,
    mut next: EffectState,
) -> Result<(), EngineFault> {
    let (EffectKind::Continuous(current), EffectKind::Continuous(incoming)) =
        (&mut effect.kind, &mut next.kind)
    else {
        return Err(EngineFault::Characteristics);
    };
    if effect.id != next.id
        || effect.game != next.game
        || effect.flow != next.flow
        || effect.source != next.source
        || effect.controller != next.controller
        || effect.created_at != next.created_at
        || effect.duration != next.duration
        || effect.program != next.program
        || current.affected != incoming.affected
        || current.duration_conditions != incoming.duration_conditions
    {
        return Err(EngineFault::Characteristics);
    }
    let offset = u16::try_from(effect.captured.len()).map_err(|_| EngineFault::Characteristics)?;
    let added = u16::try_from(next.captured.len()).map_err(|_| EngineFault::Characteristics)?;
    offset
        .checked_add(added)
        .ok_or(EngineFault::Characteristics)?;
    for part in &mut incoming.parts {
        if part.captures(&next.captured).is_none() {
            return Err(EngineFault::Characteristics);
        }
        part.capture_range = part.capture_range.start + offset..part.capture_range.end + offset;
    }
    current.parts.append(&mut incoming.parts);
    effect.captured.append(&mut next.captured);
    Ok(())
}

/// Rule 611.2a. The effect applies only during the next turn of the captured
/// player. A player who is no longer a value of the effect leaves nothing to
/// apply.
fn next_turn_of(
    engine: RulesQuery<'_>,
    captures: &[ProgramCapture],
    tag: u16,
) -> Result<Option<Duration>, EngineFault> {
    let Some(value) = captures
        .iter()
        .find(|capture| capture.tag == tag)
        .map(|capture| &capture.value)
    else {
        return Ok(None);
    };
    let ProgramCaptureValue::Target(TargetRef::Player(player)) = value else {
        return Err(EngineFault::InvalidResolutionEffect);
    };
    Ok(Some(Duration::DuringNextTurn {
        game: engine.address().game,
        flow: engine.active_flow_id(),
        player: *player,
        created_during: engine.active_flow().turn.turn,
    }))
}

fn captured_object<'a>(
    engine: impl Into<RulesQuery<'a>>,
    captures: &[ProgramCapture],
    tag: u16,
) -> Result<Option<ObjectId>, EngineFault> {
    let engine = engine.into();
    let Some(value) = captures
        .iter()
        .find(|capture| capture.tag == tag)
        .map(|capture| &capture.value)
    else {
        return Ok(None);
    };
    let target = match value {
        ProgramCaptureValue::Target(TargetRef::Object(target))
        | ProgramCaptureValue::Object(ObjectReference::Live(target)) => Some(*target),
        // An any-target spell such as Incinerate may capture a player. Its
        // object-scoped rider then has nothing to attach to, exactly as for an
        // object that has already left, so the caller decides whether that is a
        // skipped contribution or a fault.
        ProgramCaptureValue::Target(TargetRef::Player(_))
        | ProgramCaptureValue::Object(ObjectReference::LastKnown(_)) => None,
        ProgramCaptureValue::Target(TargetRef::Team(_)) => {
            return Err(EngineFault::UnsupportedTeamTarget);
        }
        ProgramCaptureValue::Ability(_)
        | ProgramCaptureValue::ObjectSet(_)
        | ProgramCaptureValue::CreatureType(_)
        | ProgramCaptureValue::Color(_)
        | ProgramCaptureValue::CardName(_)
        | ProgramCaptureValue::BasicLandType(_)
        | ProgramCaptureValue::Int(_) => {
            return Err(EngineFault::Characteristics);
        }
    };
    Ok(target.filter(|target| engine.object(*target).is_some()))
}

fn is_simple_continuous_mutation(operation: &StaticOperation) -> bool {
    matches!(
        operation,
        StaticOperation::SwitchPowerToughness { .. }
            | StaticOperation::ModifyConstantPowerToughness { .. }
            | StaticOperation::ModifyCapturedPowerToughness { .. }
            | StaticOperation::SetCapturedBasePowerToughness { .. }
            | StaticOperation::SetCapturedBaseToughness { .. }
            | StaticOperation::GrantCapturedKeyword { .. }
            | StaticOperation::GrantCapturedSupertype { .. }
            | StaticOperation::GrantCapturedLandTypeLandwalk { .. }
            | StaticOperation::GrantCapturedSnowLandTypeLandwalk { .. }
            | StaticOperation::GrantKeyword { .. }
            | StaticOperation::GrantSupertype { .. }
            | StaticOperation::GrantAbility { .. }
    )
}

fn simple_continuous_mutation(
    engine: RulesQuery<'_>,
    effect_id: EffectId,
    context: ContinuousEffectContext<'_>,
    mutation: &ContinuousEffectMutation<'_>,
) -> Result<Option<MagicEventKind>, EngineFault> {
    let source_ability = mutation.source_ability;
    let program = mutation.program;
    let captures = mutation.captures;
    let target = mutation.target;
    match mutation.operation.clone() {
        StaticOperation::SwitchPowerToughness { .. } => {
            Ok(Some(engine.switch_power_toughness_effect(
                effect_id,
                context.source_object,
                context.controller,
                context.provenance_program,
                target.ok_or(EngineFault::Characteristics)?,
            )))
        }
        StaticOperation::ModifyConstantPowerToughness {
            power, toughness, ..
        } => Ok(Some(engine.pump_effect(
            effect_id,
            context.source_object,
            context.controller,
            context.provenance_program,
            target.ok_or(EngineFault::Characteristics)?,
            (power, toughness),
        ))),
        StaticOperation::ModifyCapturedPowerToughness {
            power_capture,
            toughness_capture,
            ..
        } => Ok(Some(engine.pump_effect(
            effect_id,
            context.source_object,
            context.controller,
            context.provenance_program,
            target.ok_or(EngineFault::Characteristics)?,
            (
                captured_int(captures, power_capture)?,
                captured_int(captures, toughness_capture)?,
            ),
        ))),
        StaticOperation::SetCapturedBasePowerToughness {
            power_capture,
            toughness_capture,
            ..
        } => Ok(Some(
            engine.base_power_toughness_effect(
                effect_id,
                context.source_object,
                context.controller,
                context.provenance_program,
                target.ok_or(EngineFault::Characteristics)?,
                (
                    captured_int(captures, power_capture)?,
                    toughness_capture
                        .map(|tag| captured_int(captures, tag))
                        .transpose()?,
                ),
            ),
        )),
        StaticOperation::SetCapturedBaseToughness {
            toughness_capture, ..
        } => Ok(Some(engine.base_toughness_effect(
            effect_id,
            context.source_object,
            context.controller,
            context.provenance_program,
            target.ok_or(EngineFault::Characteristics)?,
            captured_int(captures, toughness_capture)?,
        ))),
        StaticOperation::GrantCapturedKeyword {
            keyword_capture, ..
        } => keyword::captured_keyword_mutation(
            engine,
            effect_id,
            context,
            mutation,
            keyword_capture,
            false,
        ),
        StaticOperation::GrantCapturedSupertype {
            supertype_capture, ..
        } => supertype::captured_supertype_mutation(
            engine,
            effect_id,
            context,
            captures,
            target,
            supertype_capture,
            false,
        ),
        StaticOperation::GrantSupertype { supertype, .. } => {
            Ok(Some(engine.target_supertype_layer_effect(
                effect_id,
                context.source_object,
                context.controller,
                context.provenance_program,
                supertype::TargetSupertypeLayer {
                    target: target.ok_or(EngineFault::Characteristics)?,
                    supertype,
                    remove: false,
                },
            )))
        }
        StaticOperation::GrantKeyword { keyword, .. } => {
            let keyword =
                keyword::printed_keyword(engine, context.duration_source, source_ability, keyword)?;
            Ok(Some(engine.keyword_effect(
                effect_id,
                context.source_object,
                context.controller,
                context.provenance_program,
                target.ok_or(EngineFault::Characteristics)?,
                keyword,
            )))
        }
        StaticOperation::GrantCapturedLandTypeLandwalk {
            land_type_capture, ..
        } => Ok(Some(chosen_landwalk_effect(
            engine,
            effect_id,
            context,
            target.ok_or(EngineFault::Characteristics)?,
            // General land choices already carry a LandType tag. A basic
            // choice carries the type itself, whose mana bit is not a tag.
            if program.captures.iter().any(|capture| {
                capture.tag == land_type_capture
                    && capture.value_type == vizier_rules::ValueType::BasicLandType
            }) {
                let land = captured_basic_land_type(captures, land_type_capture)?;
                i64::from(LandType::from(land).tag())
            } else {
                captured_int(captures, land_type_capture)?
            },
            super::command::LAND_TYPE_LANDWALK_EFFECT,
        )?)),
        StaticOperation::GrantCapturedSnowLandTypeLandwalk {
            land_type_capture, ..
        } => Ok(Some(chosen_landwalk_effect(
            engine,
            effect_id,
            context,
            target.ok_or(EngineFault::Characteristics)?,
            captured_int(captures, land_type_capture)?,
            super::command::SNOW_LAND_TYPE_LANDWALK_EFFECT,
        )?)),
        StaticOperation::GrantAbility {
            ordinal,
            only_if_no_rampage,
            independent,
        } if targeted_grant_ability_program(program) => {
            let target = target.ok_or(EngineFault::Characteristics)?;
            let granted = engine.granted_ability_definition(source_ability, ordinal)?;
            // The independent + guarded encoding checks the specific counter
            // payment trigger. The original guarded, non-independent encoding
            // remains the Rampage test.
            if independent && only_if_no_rampage {
                // Earlier instructions in the same resolution can change the
                // target's abilities, including by placing a counter. Query
                // the staged state after those mutations, not the state from
                // before the resolution began.
                let source = RulesSource::Object(context.source_object.clone());
                let cause = crate::state::CauseRef::Rule(crate::state::RuleTag(608));
                if engine.with_staged_changes(
                    &source,
                    cause,
                    mutation.prior_mutations,
                    |query| query.target_has_equivalent_counter_trigger(target, granted),
                )? {
                    return Ok(None);
                }
            }
            let granting = engine.grant_ability_effect(
                effect_id,
                context,
                target,
                granted,
                only_if_no_rampage && !independent,
                independent,
            )?;
            ability::with_other_events(engine, granted, granting)
        }
        _ => Err(EngineFault::Characteristics),
    }
}

fn continuous_effect_mutation<'a>(
    engine: impl Into<RulesQuery<'a>>,
    effect_id: EffectId,
    context: ContinuousEffectContext<'_>,
    mutation: &ContinuousEffectMutation<'_>,
) -> Result<Option<MagicEventKind>, EngineFault> {
    let engine = engine.into();
    let captures = mutation.captures;
    let target = mutation.target;
    if let Some(event) = constant::mutation(engine, effect_id, context, mutation)? {
        return Ok(Some(event));
    }
    if is_simple_continuous_mutation(mutation.operation) {
        return simple_continuous_mutation(engine, effect_id, context, mutation);
    }
    match mutation.operation.clone() {
        StaticOperation::PlayersCantCastSpells => {
            Ok(Some(super::spell_casting_prohibition::event(
                engine,
                effect_id,
                context.duration_source,
                context.controller,
                context.provenance_program,
            )))
        }
        StaticOperation::CantBeBlocked { .. } => Ok(Some(super::unblockable::effect(
            engine,
            effect_id,
            context.source_object,
            context.controller,
            context.provenance_program,
            target.ok_or(EngineFault::Characteristics)?,
        ))),
        // The effect names its contribution, which holds the blockers' filter.
        StaticOperation::CantBeBlockedByObjects { .. } => {
            Ok(Some(super::unblockable::described_blockers_effect(
                engine,
                effect_id,
                context.source_object,
                context.controller,
                mutation.contribution,
                target.ok_or(EngineFault::Characteristics)?,
            )))
        }
        StaticOperation::PlayerRule { creation_capture } => super::player_rule_effect::effect(
            engine,
            effect_id,
            context.source_object,
            context.controller,
            mutation.contribution,
            (creation_capture, captures),
        )
        .map(Some),
        StaticOperation::RuleMatching { value_captures, .. } => super::live_rules::effect(
            engine,
            effect_id,
            context.source_object,
            context.controller,
            mutation.contribution,
            (value_captures.as_slice(), captures),
        )
        .map(Some),
        StaticOperation::TimedBlockRequirement { .. } => {
            Ok(Some(super::unblockable::timed_block_requirement_effect(
                engine,
                effect_id,
                context.source_object,
                context.controller,
                mutation.contribution,
                target.ok_or(EngineFault::Characteristics)?,
            )))
        }
        StaticOperation::TimedObjectRule { .. } => Ok(Some(super::unblockable::timed_rule_effect(
            engine,
            effect_id,
            context.source_object,
            context.controller,
            mutation.contribution,
            target.ok_or(EngineFault::Characteristics)?,
        ))),
        StaticOperation::CantBeBlockedByWallsForTarget { .. } => {
            Ok(Some(super::unblockable::cant_be_blocked_by_walls_effect(
                engine,
                effect_id,
                context.source_object,
                context.controller,
                context.provenance_program,
                target.ok_or(EngineFault::Characteristics)?,
            )))
        }
        StaticOperation::CanAttackAsThoughNoDefenderForTarget { .. } => {
            Ok(Some(super::unblockable::defender_exception_effect(
                engine,
                effect_id,
                context.source_object,
                context.controller,
                context.provenance_program,
                target.ok_or(EngineFault::Characteristics)?,
            )))
        }
        StaticOperation::CantBeRegenerated { .. } => {
            Ok(Some(super::regeneration_prohibition::effect(
                engine,
                effect_id,
                context.source_object,
                context.controller,
                context.provenance_program,
                target.ok_or(EngineFault::Characteristics)?,
            )))
        }
        StaticOperation::SetCapturedBasicLandType {
            land_type_capture, ..
        } => {
            let land_type = captured_basic_land_type(captures, land_type_capture)?;
            let substitutions = super::text_words::ability_substitutions(
                engine,
                context.duration_source,
                mutation.source_ability,
            );
            Ok(Some(engine.basic_land_type_effect(
                effect_id,
                context,
                target.ok_or(EngineFault::Characteristics)?,
                crate::state::substitute_basic_land_type(land_type, &substitutions),
            )))
        }
        StaticOperation::SetCapturedColors { .. }
        | StaticOperation::SetCapturedColor { .. }
        | StaticOperation::SetSourceChosenColor { .. } => {
            chosen_colors::mutation(engine, effect_id, context, mutation)
        }
        StaticOperation::ChooseLandTapColor { marker_capture } => {
            captured_int(captures, marker_capture)?;
            Ok(Some(mana_production_query(
                engine,
                effect_id,
                context,
                super::mana_activation_triggers::CHOOSE_LAND_TAP_COLOR,
                Vec::new(),
            )))
        }
        StaticOperation::ReplaceManaProduction {
            land_type,
            output,
            marker_capture,
        } => Ok(Some(mana_production_modification_mutation(
            engine,
            effect_id,
            context,
            &ManaProductionMutation {
                captures,
                marker_capture,
                land_type,
                output,
                amount: -1,
            },
        )?)),
        StaticOperation::AddManaOnTap {
            land_type,
            output,
            amount,
            marker_capture,
        } => Ok(Some(mana_production_modification_mutation(
            engine,
            effect_id,
            context,
            &ManaProductionMutation {
                captures,
                marker_capture,
                land_type: Some(land_type),
                output,
                amount: i64::from(amount),
            },
        )?)),
        StaticOperation::GrantActivatedAbilitiesFromPermanent {
            donor_capture,
            spend_color,
            ..
        } => borrowed::mutation(
            engine,
            effect_id,
            context,
            mutation,
            donor_capture,
            spend_color,
        ),
        StaticOperation::SetCapturedController {
            controller_capture, ..
        } => captured_controller_mutation(engine, effect_id, context, mutation, controller_capture),
        StaticOperation::SetCapturedCreatureType {
            subtype_capture, ..
        } => chosen_creature_type::mutation(
            engine,
            effect_id,
            context,
            captures,
            target,
            subtype_capture,
        ),
        StaticOperation::AddCapturedSubtype {
            subtype_capture, ..
        } => chosen_creature_type::added(
            engine,
            effect_id,
            context,
            captures,
            target,
            subtype_capture,
        ),
        StaticOperation::ChangeCapturedCardTypes {
            card_types,
            subtype,
            type_change,
            ..
        } => change_card_types_mutation(
            engine,
            effect_id,
            context,
            target.ok_or(EngineFault::Characteristics)?,
            card_types,
            subtype,
            type_change,
        ),
        StaticOperation::SetCapturedBasePowerToughnessToManaValue { .. } => {
            Ok(mana_value_power_toughness_mutation(
                engine,
                effect_id,
                context,
                target.ok_or(EngineFault::Characteristics)?,
            ))
        }
        StaticOperation::RemoveCapturedKeywordFromTarget {
            keyword_capture, ..
        } => keyword::captured_keyword_mutation(
            engine,
            effect_id,
            context,
            mutation,
            keyword_capture,
            true,
        ),
        StaticOperation::RemoveCapturedSupertype {
            supertype_capture, ..
        } => supertype::captured_supertype_mutation(
            engine,
            effect_id,
            context,
            captures,
            target,
            supertype_capture,
            true,
        ),
        StaticOperation::RemoveCapturedKeywordFromSourceAttachment { keyword_capture } => {
            remove_source_attachment_keyword_mutation(
                engine,
                effect_id,
                context,
                captured_int(captures, keyword_capture)?,
            )
        }
        StaticOperation::ProtectionFromCapturedColors { colors_capture, .. } => {
            protection::mutation(engine, effect_id, context, captures, target, colors_capture)
                .map(Some)
        }
        _ => Err(EngineFault::Characteristics),
    }
}

fn captured_controller_mutation(
    engine: RulesQuery<'_>,
    effect_id: EffectId,
    context: ContinuousEffectContext<'_>,
    mutation: &ContinuousEffectMutation<'_>,
    controller_capture: u16,
) -> Result<Option<MagicEventKind>, EngineFault> {
    let target = mutation.target.ok_or(EngineFault::Characteristics)?;
    let new_controller = captured_player(mutation.captures, controller_capture)?;
    if engine.controller_change_prohibited(target, new_controller)? {
        return Ok(None);
    }
    Ok(Some(engine.controller_effect(
        effect_id,
        context,
        target,
        new_controller,
    )))
}

struct ManaProductionMutation<'a> {
    captures: &'a [ProgramCapture],
    marker_capture: u16,
    land_type: Option<vizier_content_magic::BasicLandType>,
    output: vizier_content_magic::ManaColor,
    amount: i64,
}

fn mana_production_modification_mutation(
    engine: RulesQuery<'_>,
    effect_id: EffectId,
    context: ContinuousEffectContext<'_>,
    mutation: &ManaProductionMutation<'_>,
) -> Result<MagicEventKind, EngineFault> {
    captured_int(mutation.captures, mutation.marker_capture)?;
    let land_type = mutation.land_type.map(|land_type| {
        super::text_words::basic_land_type(engine, context.duration_source, land_type)
    });
    let lands =
        if mutation.marker_capture == vizier_content_magic::NONBASIC_LAND_MANA_MARKER_CAPTURE {
            super::mana_activation_triggers::NONBASIC_LANDS
        } else {
            land_type.map_or(0, |value| i64::from(value.runtime_bit()))
        };
    Ok(mana_production_query(
        engine,
        effect_id,
        context,
        super::mana_activation_triggers::MANA_PRODUCTION_MODIFICATION,
        vec![
            TypedValue::Integer(lands.into()),
            TypedValue::Integer((mutation.output as i64).into()),
            TypedValue::Integer(mutation.amount.into()),
        ],
    ))
}

fn mana_production_query(
    engine: RulesQuery<'_>,
    effect_id: EffectId,
    context: ContinuousEffectContext<'_>,
    query: crate::state::RuleTag,
    captured: Vec<TypedValue>,
) -> MagicEventKind {
    MagicEventKind::EffectCreated(Box::new(EffectState {
        id: effect_id,
        game: engine.address().game,
        flow: Some(engine.active_flow_id()),
        source: RulesSource::Object(context.duration_source.clone()),
        controller: Some(context.controller),
        created_at: engine.next_timestamp(),
        duration: Duration::Permanent,
        program: context.provenance_program,
        kind: EffectKind::Query(RuleQueryEffect {
            kind: RuleQueryKind::Permission,
            query,
            predicate: None,
            priority: 0,
        }),
        captured,
    }))
}

pub(super) fn change_card_types_mutation<'a, const N: usize>(
    engine: impl Into<RulesQuery<'a>>,
    effect_id: EffectId,
    context: ContinuousEffectContext<'_>,
    target: ObjectId,
    card_types: [Option<vizier_content_magic::PermanentType>; N],
    subtype: Option<&str>,
    type_change: vizier_content_magic::CardTypeChangeMode,
) -> Result<Option<MagicEventKind>, EngineFault> {
    let engine = engine.into();
    if !engine
        .object(target)
        .is_some_and(|object| matches!(object.role, ObjectRole::Permanent(_)))
    {
        return Ok(None);
    }
    let card_type_mask = card_types
        .into_iter()
        .flatten()
        .fold(0u8, |mask, card_type| mask | card_type.runtime_bit());
    if card_type_mask == 0
        && subtype.is_none()
        && type_change != vizier_content_magic::CardTypeChangeMode::ClearCreatureSubtypes
        && type_change != vizier_content_magic::CardTypeChangeMode::AllCreatureSubtypes
    {
        return Err(EngineFault::Characteristics);
    }
    let subtype = match subtype {
        Some(subtype) => i64::from(
            engine
                .pack
                .catalog()
                .registries
                .subtypes
                .id_for(subtype)
                .ok_or(EngineFault::Characteristics)?
                .index(),
        ),
        None => -1,
    };
    Ok(Some(MagicEventKind::EffectCreated(Box::new(EffectState {
        id: effect_id,
        game: engine.address().game,
        flow: Some(engine.active_flow_id()),
        source: RulesSource::Object(context.duration_source.clone()),
        controller: Some(context.controller),
        created_at: engine.next_timestamp(),
        duration: Duration::Permanent,
        program: context.provenance_program,
        kind: EffectKind::Continuous(ContinuousEffect {
            affected: locked_affected_set(engine, target),
            duration_conditions: Vec::new(),
            parts: vec![LayerPart {
                layer: ContinuousLayer::Type,
                operation: super::command::CHANGE_CAPTURED_CARD_TYPES_EFFECT,
                capture_range: 0..4,
                timestamp: engine.next_timestamp(),
                depends_on: Vec::new(),
                reads: Vec::new(),
                writes: Vec::new(),
            }],
        }),
        captured: vec![
            TypedValue::Object(ObjectReference::Live(target)),
            TypedValue::Integer(i64::from(card_type_mask).into()),
            TypedValue::Integer(type_change.runtime_tag().into()),
            TypedValue::Integer(subtype.into()),
        ],
    }))))
}

fn mana_value_power_toughness_mutation<'a>(
    engine: impl Into<RulesQuery<'a>>,
    effect_id: EffectId,
    context: ContinuousEffectContext<'_>,
    target: ObjectId,
) -> Option<MagicEventKind> {
    let engine = engine.into();
    if !engine
        .object(target)
        .is_some_and(|object| matches!(object.role, ObjectRole::Permanent(_)))
    {
        return None;
    }
    Some(MagicEventKind::EffectCreated(Box::new(EffectState {
        id: effect_id,
        game: engine.address().game,
        flow: Some(engine.active_flow_id()),
        source: RulesSource::Object(context.duration_source.clone()),
        controller: Some(context.controller),
        created_at: engine.next_timestamp(),
        duration: Duration::Permanent,
        program: context.provenance_program,
        kind: EffectKind::Continuous(ContinuousEffect {
            affected: locked_affected_set(engine, target),
            duration_conditions: Vec::new(),
            parts: vec![LayerPart {
                layer: ContinuousLayer::PowerToughness(crate::state::PowerToughnessLayer::Set),
                operation: super::lingering_static::SET_POWER_TOUGHNESS_TO_MANA_VALUE_EFFECT,
                capture_range: 0..1,
                timestamp: engine.next_timestamp(),
                depends_on: Vec::new(),
                reads: Vec::new(),
                writes: Vec::new(),
            }],
        }),
        captured: vec![TypedValue::Object(ObjectReference::Live(target))],
    })))
}

fn remove_source_attachment_keyword_mutation<'a>(
    engine: impl Into<RulesQuery<'a>>,
    effect_id: EffectId,
    context: ContinuousEffectContext<'_>,
    keyword_tag: i64,
) -> Result<Option<MagicEventKind>, EngineFault> {
    let engine = engine.into();
    if !matches!(context.duration_source, ObjectReference::Live(source)
        if engine.object(*source).is_some_and(|object| matches!(object.role, ObjectRole::Permanent(_))))
    {
        return Ok(None);
    }
    let keyword = vizier_content_magic::GrantedKeyword::from_runtime_tag(keyword_tag)
        .and_then(|keyword| {
            engine
                .pack
                .catalog()
                .registries
                .keywords
                .id_for(keyword.oracle_name())
        })
        .ok_or(EngineFault::Characteristics)?;
    Ok(Some(MagicEventKind::EffectCreated(Box::new(EffectState {
        id: effect_id,
        game: engine.address().game,
        flow: Some(engine.active_flow_id()),
        source: RulesSource::Object(context.duration_source.clone()),
        controller: Some(context.controller),
        created_at: engine.next_timestamp(),
        duration: Duration::WhileSource(context.duration_source.clone()),
        program: context.provenance_program,
        kind: EffectKind::Continuous(ContinuousEffect {
            affected: AffectedSetPolicy::Dynamic(crate::state::SOURCE_ATTACHMENT_SELECTOR),
            duration_conditions: Vec::new(),
            parts: vec![LayerPart {
                layer: ContinuousLayer::Ability,
                operation: super::command::REMOVE_KEYWORD_EFFECT,
                capture_range: 0..1,
                timestamp: engine.next_timestamp(),
                depends_on: Vec::new(),
                reads: Vec::new(),
                writes: Vec::new(),
            }],
        }),
        captured: vec![TypedValue::KeywordAbility(keyword)],
    }))))
}

include!("effect_creation_duration.rs");
/// Locks a continuous effect to one object and follows the rules-defined
/// spell-to-permanent successor when the affected object is a spell.
pub(super) fn locked_affected_set<'a>(
    engine: impl Into<RulesQuery<'a>>,
    target: ObjectId,
) -> AffectedSetPolicy {
    let engine = engine.into();
    let follows_into_permanent = engine
        .object(target)
        .is_some_and(|object| matches!(object.role, ObjectRole::Spell(_)));
    let target = ObjectReference::Live(target);
    if follows_into_permanent {
        AffectedSetPolicy::LockedSpellToPermanent(vec![target])
    } else {
        AffectedSetPolicy::Locked(vec![target])
    }
}

fn chosen_landwalk_effect(
    engine: RulesQuery<'_>,
    effect_id: EffectId,
    context: ContinuousEffectContext<'_>,
    target: ObjectId,
    land_type: i64,
    operation: crate::state::EffectKindId,
) -> Result<MagicEventKind, EngineFault> {
    LandType::from_runtime_tag(land_type).ok_or(EngineFault::Characteristics)?;
    Ok(MagicEventKind::EffectCreated(Box::new(EffectState {
        id: effect_id,
        game: engine.address().game,
        flow: Some(engine.active_flow_id()),
        source: RulesSource::Object(context.source_object.clone()),
        controller: Some(context.controller),
        created_at: engine.next_timestamp(),
        duration: Duration::Permanent,
        program: context.provenance_program,
        kind: EffectKind::Continuous(ContinuousEffect {
            affected: locked_affected_set(engine, target),
            duration_conditions: Vec::new(),
            parts: vec![LayerPart {
                layer: ContinuousLayer::Ability,
                operation,
                capture_range: 0..2,
                timestamp: engine.next_timestamp(),
                depends_on: Vec::new(),
                reads: Vec::new(),
                writes: Vec::new(),
            }],
        }),
        captured: vec![
            TypedValue::Object(ObjectReference::Live(target)),
            TypedValue::Integer(land_type.into()),
        ],
    })))
}

impl RulesQuery<'_> {
    pub(in crate::game) fn controller_effect(
        &self,
        effect_id: EffectId,
        context: ContinuousEffectContext<'_>,
        target: ObjectId,
        controller: PlayerId,
    ) -> MagicEventKind {
        MagicEventKind::EffectCreated(Box::new(EffectState {
            id: effect_id,
            game: self.address().game,
            flow: Some(self.active_flow_id()),
            source: RulesSource::Object(context.source_object.clone()),
            controller: Some(context.controller),
            created_at: self.next_timestamp(),
            duration: Duration::Permanent,
            program: context.provenance_program,
            kind: EffectKind::Continuous(ContinuousEffect {
                affected: locked_affected_set(self, target),
                duration_conditions: Vec::new(),
                parts: vec![LayerPart {
                    layer: ContinuousLayer::Control,
                    operation: super::command::SET_CONTROLLER_EFFECT,
                    capture_range: 0..2,
                    timestamp: self.next_timestamp(),
                    depends_on: Vec::new(),
                    reads: Vec::new(),
                    writes: Vec::new(),
                }],
            }),
            captured: vec![
                TypedValue::Object(ObjectReference::Live(target)),
                TypedValue::Player(controller),
            ],
        }))
    }

    fn color_effect(
        &self,
        effect_id: EffectId,
        context: ContinuousEffectContext<'_>,
        target: ObjectId,
        color: Color,
    ) -> MagicEventKind {
        self.color_captures_effect(
            effect_id,
            context,
            target,
            (super::command::SET_COLOR_EFFECT, 0..2),
            vec![color],
        )
    }

    /// The target's new colors are those of `mask`, which can be none
    /// (rule 105.3). The effect captures the object, then one value for each
    /// color in the order white, blue, black, red, green.
    fn color_set_effect(
        &self,
        effect_id: EffectId,
        context: ContinuousEffectContext<'_>,
        target: ObjectId,
        mask: u8,
    ) -> Result<MagicEventKind, EngineFault> {
        let colors = super::activation_announcement::resolved_colors(mask).collect::<Vec<_>>();
        let part = match colors.len() {
            0 => (super::command::SET_COLORLESS_EFFECT, 0..1),
            1 => (super::command::SET_COLOR_EFFECT, 0..2),
            2 => (super::command::SET_TWO_COLORS_EFFECT, 0..3),
            3 => (super::command::SET_THREE_COLORS_EFFECT, 0..4),
            4 => (super::command::SET_FOUR_COLORS_EFFECT, 0..5),
            5 => (super::command::SET_COLORS_EFFECT, 0..6),
            _ => return Err(EngineFault::Characteristics),
        };
        Ok(self.color_captures_effect(effect_id, context, target, part, colors))
    }

    fn color_addition_effect(
        &self,
        effect_id: EffectId,
        context: ContinuousEffectContext<'_>,
        target: ObjectId,
        mask: u8,
    ) -> Result<MagicEventKind, EngineFault> {
        let mut colors = super::activation_announcement::resolved_colors(mask).collect::<Vec<_>>();
        let last = *colors.last().ok_or(EngineFault::Characteristics)?;
        colors.resize(5, last);
        let part = (super::command::ADD_COLORS_EFFECT, 0..6);
        Ok(self.color_captures_effect(effect_id, context, target, part, colors))
    }

    fn color_captures_effect(
        &self,
        effect_id: EffectId,
        context: ContinuousEffectContext<'_>,
        target: ObjectId,
        (operation, capture_range): (crate::state::EffectKindId, std::ops::Range<u16>),
        colors: Vec<Color>,
    ) -> MagicEventKind {
        let mut captured = vec![TypedValue::Object(ObjectReference::Live(target))];
        captured.extend(colors.into_iter().map(TypedValue::Color));
        MagicEventKind::EffectCreated(Box::new(EffectState {
            id: effect_id,
            game: self.address().game,
            flow: Some(self.active_flow_id()),
            source: RulesSource::Object(context.source_object.clone()),
            controller: Some(context.controller),
            created_at: self.next_timestamp(),
            duration: Duration::Permanent,
            program: context.provenance_program,
            kind: EffectKind::Continuous(ContinuousEffect {
                affected: locked_affected_set(self, target),
                duration_conditions: Vec::new(),
                parts: vec![LayerPart {
                    layer: ContinuousLayer::Color,
                    operation,
                    capture_range,
                    timestamp: self.next_timestamp(),
                    depends_on: Vec::new(),
                    reads: Vec::new(),
                    writes: Vec::new(),
                }],
            }),
            captured,
        }))
    }

    pub(super) fn basic_land_type_effect(
        &self,
        effect_id: EffectId,
        context: ContinuousEffectContext<'_>,
        target: ObjectId,
        land_type: vizier_content_magic::BasicLandType,
    ) -> MagicEventKind {
        let duration = match context.duration_source {
            ObjectReference::Live(_) => Duration::WhileSource(context.duration_source.clone()),
            ObjectReference::LastKnown(_) => Duration::Permanent,
        };
        MagicEventKind::EffectCreated(Box::new(EffectState {
            id: effect_id,
            game: self.address().game,
            flow: Some(self.active_flow_id()),
            source: RulesSource::Object(context.duration_source.clone()),
            controller: Some(context.controller),
            created_at: self.next_timestamp(),
            duration,
            program: context.provenance_program,
            kind: EffectKind::Continuous(ContinuousEffect {
                affected: locked_affected_set(self, target),
                duration_conditions: Vec::new(),
                parts: vec![LayerPart {
                    layer: ContinuousLayer::Type,
                    operation: super::command::basic_land_type_effect_operation(land_type),
                    capture_range: 0..1,
                    timestamp: self.next_timestamp(),
                    depends_on: Vec::new(),
                    reads: Vec::new(),
                    writes: Vec::new(),
                }],
            }),
            captured: vec![TypedValue::Object(ObjectReference::Live(target))],
        }))
    }

    pub(super) fn keyword_effect(
        &self,
        effect_id: EffectId,
        source_object: &ObjectReference,
        controller: PlayerId,
        program: vizier_content_magic::ProgramId,
        target: ObjectId,
        keyword: vizier_content_magic::KeywordAbilityId,
    ) -> MagicEventKind {
        self.target_keyword_layer_effect(
            effect_id,
            source_object,
            controller,
            program,
            keyword::TargetKeywordLayer {
                target,
                keyword,
                remove: false,
            },
        )
    }

    /// One locked-target keyword layer part. The grant operation reads the
    /// target and the keyword; the removal operation reads only the keyword.
    fn target_keyword_layer_effect(
        &self,
        effect_id: EffectId,
        source_object: &ObjectReference,
        controller: PlayerId,
        program: vizier_content_magic::ProgramId,
        layer: keyword::TargetKeywordLayer,
    ) -> MagicEventKind {
        let keyword::TargetKeywordLayer {
            target,
            keyword,
            remove,
        } = layer;
        let (operation, capture_range) = if remove {
            (super::command::REMOVE_KEYWORD_EFFECT, 1..2)
        } else {
            (super::command::GRANT_KEYWORD_EFFECT, 0..2)
        };
        MagicEventKind::EffectCreated(Box::new(EffectState {
            id: effect_id,
            game: self.address().game,
            flow: Some(self.active_flow_id()),
            source: RulesSource::Object(source_object.clone()),
            controller: Some(controller),
            created_at: self.next_timestamp(),
            duration: Duration::UntilEndOfTurn(crate::state::TurnIdRef {
                game: self.address().game,
                flow: self.active_flow_id(),
                turn: self.active_flow().turn.turn,
            }),
            program,
            kind: EffectKind::Continuous(ContinuousEffect {
                affected: locked_affected_set(self, target),
                duration_conditions: Vec::new(),
                parts: vec![LayerPart {
                    layer: ContinuousLayer::Ability,
                    operation,
                    capture_range,
                    timestamp: self.next_timestamp(),
                    depends_on: Vec::new(),
                    reads: Vec::new(),
                    writes: Vec::new(),
                }],
            }),
            captured: vec![
                TypedValue::Object(ObjectReference::Live(target)),
                TypedValue::KeywordAbility(keyword),
            ],
        }))
    }

    fn target_has_rampage(&self, target: ObjectId) -> Result<bool, EngineFault> {
        let current = self
            .current_characteristics(target)
            .map_err(|_| EngineFault::Characteristics)?;
        Ok(current.abilities.iter().any(|ability| {
            self.pack
                .catalog()
                .ability(*ability)
                .is_some_and(|ability| {
                    ability
                        .traits
                        .contains(&vizier_content_magic::AbilityTrait::Rampage)
                })
        }))
    }

    fn target_has_equivalent_counter_trigger(
        &self,
        target: ObjectId,
        granted: vizier_content_magic::AbilityDefId,
    ) -> Result<bool, EngineFault> {
        let catalog = self.pack.catalog();
        let granted = catalog
            .ability(granted)
            .ok_or(EngineFault::Characteristics)?;
        let current = self
            .current_characteristics(target)
            .map_err(|_| EngineFault::Characteristics)?;
        Ok(current.abilities.iter().any(|id| {
            catalog.ability(*id).is_some_and(|candidate| {
                vizier_content_magic::equivalent_counter_payment_trigger(
                    catalog, candidate, granted,
                )
            })
        }))
    }

    /// Grants one ability printed on the source to a target until end of turn.
    ///
    /// The contribution explicitly records whether existing rampage prevents
    /// this grant; unconditional grants may add another instance.
    /// The canonical ability-layer operation owns the grant and its captures.
    fn granted_ability_definition(
        &self,
        source: vizier_content_magic::AbilityDefId,
        ordinal: u32,
    ) -> Result<vizier_content_magic::AbilityDefId, EngineFault> {
        self.pack
            .catalog()
            .ability(source)
            .and_then(|source| self.pack.catalog().ability_on_owner(source.owner, ordinal))
            .ok_or(EngineFault::Characteristics)
    }

    pub(super) fn grant_ability_effect(
        &self,
        effect_id: EffectId,
        context: ContinuousEffectContext<'_>,
        target: ObjectId,
        granted: vizier_content_magic::AbilityDefId,
        only_if_no_rampage: bool,
        independent: bool,
    ) -> Result<Option<MagicEventKind>, EngineFault> {
        self.pack
            .catalog()
            .ability(granted)
            .ok_or(EngineFault::Characteristics)?;
        if only_if_no_rampage && self.target_has_rampage(target)? {
            return Ok(None);
        }
        Ok(Some(MagicEventKind::EffectCreated(Box::new(EffectState {
            id: effect_id,
            game: self.address().game,
            flow: Some(self.active_flow_id()),
            source: RulesSource::Object(context.source_object.clone()),
            controller: Some(context.controller),
            created_at: self.next_timestamp(),
            duration: Duration::UntilEndOfTurn(crate::state::TurnIdRef {
                game: self.address().game,
                flow: self.active_flow_id(),
                turn: self.active_flow().turn.turn,
            }),
            program: context.provenance_program,
            kind: EffectKind::Continuous(ContinuousEffect {
                affected: locked_affected_set(self, target),
                duration_conditions: Vec::new(),
                parts: vec![LayerPart {
                    layer: ContinuousLayer::Ability,
                    operation: if independent {
                        super::command::GRANTED_ABILITY_INSTANCE_EFFECT
                    } else {
                        super::command::GRANTED_ABILITY_EFFECT
                    },
                    capture_range: 0..GRANTED_ABILITY_CAPTURES,
                    timestamp: self.next_timestamp(),
                    depends_on: Vec::new(),
                    reads: Vec::new(),
                    writes: Vec::new(),
                }],
            }),
            captured: vec![
                TypedValue::Object(ObjectReference::Live(target)),
                TypedValue::AbilityDefinition(granted),
            ],
        }))))
    }
}

pub(super) fn push_created_effect<'a>(
    engine: impl Into<RulesQuery<'a>>,
    effect_ids: &mut std::vec::IntoIter<EffectId>,
    object: &ObjectReference,
    ability: &StackAbilityState,
    effect: ProgramEffect,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    source_tap::push(
        engine.into(),
        effect_ids,
        object,
        ability,
        effect,
        mutations,
    )
}

fn push_ordinary_created_effect(
    engine: RulesQuery<'_>,
    effect_ids: &mut std::vec::IntoIter<EffectId>,
    object: &ObjectReference,
    ability: &StackAbilityState,
    effect: ProgramEffect,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    match effect {
        ProgramEffect::CombatShield => {
            push_combat_damage_prevention(engine, effect_ids, ability, mutations)?;
        }
        // A shield of zero damage creates nothing.
        ProgramEffect::CreatePreventionShield { amount: 0, .. } => {}
        ProgramEffect::CreateDepartureExileReplacement { objects } => {
            mutations.extend(super::zone_move_followups::departure_exile_events(
                engine,
                effect_ids,
                &ability.source,
                ability.controller,
                ability.program,
                &objects,
            )?);
        }
        ProgramEffect::CreatePreventionShield { target, amount } => {
            mutations.push(super::prevention::trigger_shield_event(
                engine, effect_ids, object, ability, &target, amount,
            )?);
        }
        ProgramEffect::PreventControllerDamageFromFlyingCreatures => {
            push_flying_creature_prevention(engine, effect_ids, object, ability, mutations)?;
        }
        ProgramEffect::PreventPlayerDamageFromAttackingCreaturesWithoutFlying { player } => {
            push_attacking_creatures_without_flying_prevention(
                engine, effect_ids, object, ability, player, mutations,
            )?;
        }
        ProgramEffect::CreateSourceDamagePreventionShield => {
            push_source_damage_prevention(engine, effect_ids, ability, mutations)?;
        }
        ProgramEffect::PreventionShieldWithCounterRider {
            target,
            amount,
            counter_kind,
            ability: definition,
        } => {
            mutations.extend(super::prevention::trigger_shield_event_with_counter_rider(
                engine,
                effect_ids,
                object,
                ability,
                &target,
                amount,
                super::prevention::CounterRiderRequest {
                    counter_kind,
                    definition,
                },
            )?);
        }
        ProgramEffect::CreateDamageRedirectionToPlayer {
            target,
            player,
            amount,
        } => {
            let effect_id = effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
            mutations.push(super::prevention::damage_redirection_to_player_event(
                engine, effect_id, ability, &target, player, amount,
            )?);
        }
        ProgramEffect::RedirectAttachedDamageToTarget { target } => {
            return attached_redirection::push(engine, effect_ids, ability, &target, mutations);
        }
        ProgramEffect::CreateObjectCombatDamagePrevention { target } => {
            return push_object_combat_damage_prevention(
                engine, effect_ids, ability, &target, mutations,
            );
        }
        ProgramEffect::CreateDamageEffect(request) => {
            mutations.extend(super::prevention::described::creation_event(
                engine,
                effect_ids,
                &ability.source,
                ability.controller,
                (ability.program, Some(ability.definition)),
                &request,
            )?);
        }
        ProgramEffect::CreateObjectDamagePrevention { target } => {
            return push_object_damage_prevention(engine, effect_ids, ability, &target, mutations);
        }
        ProgramEffect::ScheduleProgram {
            ability: definition,
            second,
            boundary,
            captures,
        } => {
            let effect_id = effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
            mutations.push(super::schedule::program_event(
                engine,
                effect_id,
                super::schedule::ScheduledProgramContext {
                    source: ability.source.clone(),
                    controller: ability.controller,
                    provenance_program: ability.program,
                },
                super::schedule::Payload {
                    creator: definition,
                    second,
                },
                boundary,
                &captures,
            )?);
        }
        ProgramEffect::CreateSourceCombatDamagePrevention { target } => {
            return push_source_combat_damage_prevention(
                engine, effect_ids, ability, &target, mutations,
            );
        }
        effect @ ProgramEffect::CreatePreventionPaymentPermission {
            source_only: true, ..
        } => {
            return push_source_combat_damage_payment_permission(
                engine, effect_ids, ability, effect, mutations,
            );
        }
        ProgramEffect::CreateDelayedTriggeredAbility {
            ability: definition,
            second,
            subject,
            duration,
            captures,
        } => {
            // An interval that cannot begin creates nothing (rule 611.2b).
            if admitted_duration(engine, &duration, &ability.source, ability.controller).is_none() {
                return Ok(());
            }
            let effect_id = effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
            mutations.push(super::schedule::triggered_program_event(
                engine,
                effect_id,
                super::schedule::ScheduledProgramContext {
                    source: ability.source.clone(),
                    controller: ability.controller,
                    provenance_program: ability.program,
                },
                super::schedule::Payload {
                    creator: definition,
                    second,
                },
                &subject,
                duration,
                &captures,
            )?);
        }
        ProgramEffect::CreateContinuousEffect {
            resolution,
            ability: definition,
            duration,
            captures,
        } => push_continuous_effect(
            engine,
            effect_ids,
            ContinuousEffectContext::for_stack_ability(engine.pack.catalog(), object, ability),
            &ContinuousEffectRequest {
                resolution,
                ability: definition,
                duration,
                captures: &captures,
            },
            mutations,
        )?,
        ProgramEffect::AttachmentContinuousEffect {
            resolution,
            ability: definition,
            duration,
            captures,
        } => attached_object::push(
            engine,
            effect_ids,
            object,
            ability,
            attached_object::Request {
                definition,
                resolution,
                duration,
                captures,
            },
            mutations,
        )?,
        ProgramEffect::ReplaceNextGameLoss {
            ability: definition,
            duration,
        } => {
            if definition != ability.definition {
                return Err(EngineFault::InvalidResolutionEffect);
            }
            let id = effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
            mutations.push(super::loss_replacement::create(
                engine,
                id,
                ability.source.clone(),
                ability.controller,
                ability.program,
                definition,
                &duration,
            )?);
        }
        ProgramEffect::CreateReplacementEffect {
            ability: definition,
            duration,
            captures,
            drawer,
            target,
        } => push_replacement_effect_for_ability(
            engine,
            effect_ids,
            ability.definition,
            &ReplacementEffectRequest {
                source: &ability.source,
                controller: ability.controller,
                program: ability.program,
                definition,
                duration: &duration,
                captures: &captures,
                drawer,
                target: target.as_ref(),
            },
            mutations,
        )?,
        ProgramEffect::RestrictObjectUntap { target, duration } => {
            let TargetRef::Object(target) = target else {
                return Err(EngineFault::InvalidResolutionEffect);
            };
            let effect_id = effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
            mutations.push(super::untap_step_restriction::effect_event(
                engine,
                effect_id,
                &ability.source,
                ability.controller,
                ability.program,
                target,
                super::untap_step_restriction::UntapDeadline::for_target(duration),
            ));
        }
        ProgramEffect::GrantPlay(requested) => super::play_grant::create(
            engine,
            effect_ids,
            &ability.source,
            ability.controller,
            ability.program,
            &requested,
            mutations,
        )?,
        ProgramEffect::ForbidDamagePrevention { own_damage: false } => {
            let effect_id = effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
            mutations.push(super::damage_prevention_prohibition::event(
                engine,
                effect_id,
                &ability.source,
                ability.controller,
                ability.program,
            ));
        }
        ProgramEffect::CreateRuleEffect {
            rule,
            subject,
            duration,
        } => {
            let effect_id = effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
            mutations.extend(super::rule_query_effect::create(
                engine,
                super::rule_query_effect::QueryEffectRequest {
                    id: effect_id,
                    source: &ability.source,
                    controller: ability.controller,
                    program: ability.program,
                    subject,
                    duration,
                    rule,
                },
            )?);
        }
        _ => unreachable!("created-effect helper received another effect"),
    }
    Ok(())
}

include!("effect_creation_prevention.rs");
include!("effect_creation_replacement.rs");
