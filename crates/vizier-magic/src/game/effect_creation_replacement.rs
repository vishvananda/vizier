pub(super) struct ReplacementEffectRequest<'a> {
    pub source: &'a ObjectReference,
    pub controller: PlayerId,
    pub program: vizier_content_magic::ProgramId,
    pub definition: vizier_content_magic::AbilityDefId,
    pub duration: &'a vizier_rules::DurationKind,
    pub captures: &'a [ProgramCapture],
    /// The player whose draw is replaced, when it is not the controller.
    pub drawer: Option<PlayerId>,
    /// The announced target that the event body names.
    pub target: Option<&'a TargetRef>,
}

fn replacement_effect_event<'a>(
    engine: impl Into<RulesQuery<'a>>,
    effect_id: EffectId,
    request: &ReplacementEffectRequest<'_>,
) -> Result<MagicEventKind, EngineFault> {
    let engine = engine.into();
    let source = request.source;
    let controller = request.controller;
    let program_id = request.program;
    let definition = request.definition;
    let duration = request.duration;
    let captures = request.captures;
    let program = engine
        .pack
        .catalog()
        .program(program_id)
        .ok_or(EngineFault::AbilityProgram)?;
    let Some(owner) = engine.pack.catalog().ability(definition) else {
        return Err(EngineFault::InvalidResolutionEffect);
    };
    // A next draw of an ability with an event body runs that body.
    let runs_body = owner.programs.event_body.is_some();
    if !runs_body && (request.drawer.is_some() || request.target.is_some()) {
        return Err(EngineFault::InvalidResolutionEffect);
    }
    // A drawer or a target belongs only to a replacement that runs a body.
    if runs_body
        && (request.drawer.is_some()
            || request.target.is_some()
            || vizier_content_magic::is_outside_game_card_draw_replacement(program))
    {
        return Ok(MagicEventKind::EffectCreated(Box::new(EffectState {
            id: effect_id,
            game: engine.address().game,
            flow: Some(engine.active_flow_id()),
            source: RulesSource::Object(source.clone()),
            // The record watches the draws of this player, who also
            // performs the body.
            controller: Some(request.drawer.unwrap_or(controller)),
            created_at: engine.next_timestamp(),
            duration: effect_duration(engine, duration.clone(), source, controller),
            program: program_id,
            kind: EffectKind::Replacement(ReplacementEffect {
                proposal_kind: ProposalKind::Draw,
                predicate: None,
                priority: NEXT_DRAW_BODY_CLASS,
                remaining: Some(CheckedI64::new(1)),
            }),
            captured: std::iter::once(TypedValue::AbilityDefinition(definition))
                .chain(request.target.map(target_record).transpose()?)
                .collect(),
        })));
    }
    match vizier_content_magic::decode_created_replacement(program)
        .ok_or(EngineFault::InvalidResolutionEffect)?
    {
        vizier_content_magic::CreatedReplacement::OutsideGameCardDraw => {
            if !captures.is_empty() {
                return Err(EngineFault::InvalidResolutionEffect);
            }
            Ok(MagicEventKind::EffectCreated(Box::new(EffectState {
                id: effect_id,
                game: engine.address().game,
                flow: Some(engine.active_flow_id()),
                source: RulesSource::Object(source.clone()),
                controller: Some(controller),
                created_at: engine.next_timestamp(),
                duration: effect_duration(engine, duration.clone(), source, controller),
                program: program_id,
                kind: EffectKind::Replacement(ReplacementEffect {
                    proposal_kind: ProposalKind::Draw,
                    predicate: None,
                    priority: OUTSIDE_GAME_DRAW_REPLACEMENT_CLASS,
                    remaining: Some(CheckedI64::new(1)),
                }),
                captured: Vec::new(),
            })))
        }
        vizier_content_magic::CreatedReplacement::LibrarySelectionDraw { count_capture } => {
            let count = captured_int(captures, count_capture)?;
            if count <= 0 {
                return Err(EngineFault::InvalidResolutionEffect);
            }
            Ok(MagicEventKind::EffectCreated(Box::new(EffectState {
                id: effect_id,
                game: engine.address().game,
                flow: Some(engine.active_flow_id()),
                source: RulesSource::Object(source.clone()),
                controller: Some(controller),
                created_at: engine.next_timestamp(),
                duration: effect_duration(engine, duration.clone(), source, controller),
                program: program_id,
                kind: EffectKind::Replacement(ReplacementEffect {
                    proposal_kind: ProposalKind::Draw,
                    predicate: None,
                    priority: LIBRARY_SELECTION_DRAW_REPLACEMENT_CLASS,
                    remaining: Some(CheckedI64::new(1)),
                }),
                captured: vec![TypedValue::Integer(CheckedI64::new(count))],
            })))
        }
        vizier_content_magic::CreatedReplacement::UntapDuringControllersUntapStep {
            target_capture,
        } => {
            use super::untap_step_restriction::UntapDeadline;
            let target = captured_object(engine, captures, target_capture)?
                .ok_or(EngineFault::InvalidResolutionEffect)?;
            let source_capture = program.captures.iter().any(|capture| {
                capture.tag == target_capture
                    && capture.kind == vizier_rules::CaptureKind::SourceAtCreation
            });
            let deadline = if source_capture {
                UntapDeadline::for_effect_controller(duration.clone())
            } else {
                UntapDeadline::for_target(duration.clone())
            };
            Ok(super::untap_step_restriction::effect_event(
                engine, effect_id, source, controller, program_id, target, deadline,
            ))
        }
        vizier_content_magic::CreatedReplacement::UntapDuringControllersUntapStepWhileCounter {
            target_capture,
            counter_capture,
        } => {
            let target = captured_object(engine, captures, target_capture)?
                .ok_or(EngineFault::InvalidResolutionEffect)?;
            let counter = captured_int(captures, counter_capture)?;
            if vizier_content_magic::CounterKind::from_runtime_tag(counter).is_none() {
                return Err(EngineFault::InvalidResolutionEffect);
            }
            Ok(super::untap_step_restriction::effect_event_while_counter(
                engine,
                effect_id,
                super::untap_step_restriction::CounterRestrictionRequest {
                    source,
                    controller,
                    program: program_id,
                    target,
                    counter,
                    duration: duration.clone(),
                },
            ))
        }
        vizier_content_magic::CreatedReplacement::DestructionRemoveDamage { target_capture } => {
            let target = captured_object(engine, captures, target_capture)?
                .ok_or(EngineFault::InvalidResolutionEffect)?;
            Ok(super::destruction_replacement::remove_damage_effect_event(
                engine,
                effect_id,
                source,
                controller,
                program_id,
                target,
                duration.clone(),
            ))
        }
        vizier_content_magic::CreatedReplacement::TargetDamageToSource { target_capture } => {
            let target = captured_object(engine, captures, target_capture)?
                .ok_or(EngineFault::InvalidResolutionEffect)?;
            Ok(MagicEventKind::EffectCreated(Box::new(EffectState {
                id: effect_id,
                game: engine.address().game,
                flow: Some(engine.active_flow_id()),
                source: RulesSource::Object(source.clone()),
                controller: Some(controller),
                created_at: engine.next_timestamp(),
                duration: effect_duration(engine, duration.clone(), source, controller),
                program: program_id,
                kind: EffectKind::Replacement(ReplacementEffect {
                    proposal_kind: ProposalKind::Damage,
                    predicate: Some(crate::state::TARGET_DAMAGE_REDIRECTION_TO_SOURCE_PREDICATE),
                    priority: crate::state::DAMAGE_PREVENTION_REPLACEMENT_CLASS,
                    remaining: None,
                }),
                captured: vec![
                    TypedValue::Player(controller),
                    TypedValue::Object(ObjectReference::Live(target)),
                ],
            })))
        }
        vizier_content_magic::CreatedReplacement::UnblockedCombatDamageToSource => {
            if !captures.is_empty() {
                return Err(EngineFault::InvalidResolutionEffect);
            }
            Ok(MagicEventKind::EffectCreated(Box::new(EffectState {
                id: effect_id,
                game: engine.address().game,
                flow: Some(engine.active_flow_id()),
                source: RulesSource::Object(source.clone()),
                controller: Some(controller),
                created_at: engine.next_timestamp(),
                duration: effect_duration(engine, duration.clone(), source, controller),
                program: program_id,
                kind: EffectKind::Query(RuleQueryEffect {
                    kind: RuleQueryKind::Restriction,
                    query: super::damage_redirection::ACTIVATED_UNBLOCKED_DAMAGE_REDIRECTION,
                    predicate: None,
                    priority: 0,
                }),
                captured: Vec::new(),
            })))
        }
        vizier_content_magic::CreatedReplacement::CreatureDamageToController => {
            if !captures.is_empty() {
                return Err(EngineFault::InvalidResolutionEffect);
            }
            Ok(MagicEventKind::EffectCreated(Box::new(EffectState {
                id: effect_id,
                game: engine.address().game,
                flow: Some(engine.active_flow_id()),
                source: RulesSource::Object(source.clone()),
                controller: Some(controller),
                created_at: engine.next_timestamp(),
                duration: effect_duration(engine, duration.clone(), source, controller),
                program: program_id,
                kind: EffectKind::Replacement(ReplacementEffect {
                    proposal_kind: ProposalKind::Damage,
                    predicate: Some(
                        crate::state::CREATURE_DAMAGE_REDIRECTION_TO_CONTROLLER_PREDICATE,
                    ),
                    priority: crate::state::DAMAGE_PREVENTION_REPLACEMENT_CLASS,
                    remaining: None,
                }),
                captured: vec![TypedValue::Player(controller)],
            })))
        }
    }
}

pub(super) fn push_replacement_effect<'a>(
    engine: impl Into<RulesQuery<'a>>,
    effect_ids: &mut std::vec::IntoIter<EffectId>,
    request: &ReplacementEffectRequest<'_>,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let engine = engine.into();
    let effect_id = *effect_ids
        .as_slice()
        .first()
        .ok_or(EngineFault::EffectIdentity)?;
    let mutation = replacement_effect_event(engine, effect_id, request)?;
    if admitted_duration(engine, request.duration, request.source, request.controller).is_some() {
        effect_ids.next();
        mutations.push(mutation);
    }
    Ok(())
}

/// The kept value of the target that an event body names.
fn target_record(target: &TargetRef) -> Result<TypedValue, EngineFault> {
    Ok(match target {
        TargetRef::Player(player) => TypedValue::Player(*player),
        TargetRef::Object(object) => TypedValue::Object(ObjectReference::Live(*object)),
        TargetRef::Team(_) => return Err(EngineFault::UnsupportedTeamTarget),
    })
}

pub(super) fn push_replacement_effect_for_ability<'a>(
    engine: impl Into<RulesQuery<'a>>,
    effect_ids: &mut std::vec::IntoIter<EffectId>,
    ability: &StackAbilityState,
    definition: vizier_content_magic::AbilityDefId,
    duration: &vizier_rules::DurationKind,
    captures: &[ProgramCapture],
    (drawer, target): (Option<PlayerId>, Option<&TargetRef>),
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    if definition != ability.definition {
        return Err(EngineFault::InvalidResolutionEffect);
    }
    push_replacement_effect(
        engine,
        effect_ids,
        &ReplacementEffectRequest {
            source: &ability.source,
            controller: ability.controller,
            program: ability.program,
            definition,
            duration,
            captures,
            drawer,
            target,
        },
        mutations,
    )
}

pub(super) fn life_change_mutation<'a>(
    engine: impl Into<RulesQuery<'a>>,
    player: PlayerId,
    amount: i64,
) -> Result<Option<MagicEventKind>, EngineFault> {
    life_change_after(engine, player, amount, std::iter::empty())
}

pub(super) fn life_change_after<'a, 'b>(
    engine: impl Into<RulesQuery<'a>>,
    player: PlayerId,
    amount: i64,
    prior: impl DoubleEndedIterator<Item = &'b MagicEventKind>,
) -> Result<Option<MagicEventKind>, EngineFault> {
    let engine = engine.into();
    if engine.player(player).is_none() {
        return Ok(None);
    }
    super::trigger_life::change_after(engine, prior, player, amount)
}
