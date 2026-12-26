//! Bind named, numerical and mode answers to offered decisions.
use super::{
    AbilityDefId, AbilityOwner, ActionStep, BasicLandType, CardPack, Choice, ChoiceCommand, Color,
    ComplianceError, DamageInterceptionKind, DecisionValue, GameInt, MagicCommand, MagicView,
    ObjectGroupChoiceKind, ObjectSpec, PlayerId, PlayerView, ReminderPolicy, Result,
    RulesTextRenderer, Scenario, ScriptStep, ScriptVerb, TextWordDomain, TextWordSubstitution,
    VisibleTarget, ZoneKind, pick, places_hand_cards_on_top, post_action, reply, select_target,
    target_choice,
};

pub(crate) fn try_text_edit(
    scenario: &mut Scenario,
    actor: PlayerId,
    first: &ActionStep,
    next: &[ScriptStep],
) -> Result<Option<usize>> {
    let decision = scenario.read(actor, |view| view.text_word.clone())?;
    let Some(decision) = decision else {
        return Ok(None);
    };
    let from = first
        .positional()
        .next()
        .filter(|_| first.positional().count() == 1)
        .ok_or_else(|| ComplianceError::invalid("text edit needs one original word"))?;
    let first_is_valid = match (decision.domain, first.verb) {
        (TextWordDomain::Color | TextWordDomain::ColorOrBasicLandType, ScriptVerb::Colors) => {
            text_edit_color(from).is_some()
        }
        (
            TextWordDomain::BasicLandType | TextWordDomain::ColorOrBasicLandType,
            ScriptVerb::Modes,
        ) => land_type(from).is_some(),
        _ => false,
    };
    if !first_is_valid {
        return Err(ComplianceError::invalid(
            "original word is outside the offered domain",
        ));
    }
    let matching = |step: &ActionStep| step.bot == first.bot && step.verb == first.verb;
    for (index, step) in next.iter().enumerate() {
        let (second, refused) = match step {
            ScriptStep::Check { expectation, .. }
                if crate::client::check_text_edit_replacement(scenario, expectation, actor)? =>
            {
                continue;
            }
            ScriptStep::Action(step) if matching(step) => (step, false),
            ScriptStep::Refused { action, .. } if matching(action) => (action, true),
            _ => break,
        };
        let substitution = second
            .positional()
            .next()
            .filter(|_| second.positional().count() == 1)
            .and_then(|to| text_word_substitution(decision.domain, first.verb, from, to))
            .filter(|substitution| substitution.has_distinct_words());
        if refused {
            if substitution.is_some() {
                return Err(ComplianceError::invalid(format!(
                    "replacement word was offered: {}",
                    second.text
                )));
            }
            continue;
        }
        let substitution = substitution.ok_or_else(|| {
            ComplianceError::invalid("replacement word is outside the offered domain")
        })?;
        reply(
            scenario,
            actor,
            (
                decision.subject,
                ChoiceCommand::Direct(MagicCommand::ChooseTextWordSubstitution {
                    decision_id: decision.id,
                    decision_revision: decision.revision,
                    substitution,
                }),
            ),
        )?;
        return Ok(Some(index + 1));
    }
    Err(ComplianceError::unsupported(
        "text edit needs its consecutive replacement choice",
    ))
}

fn text_edit_color(word: &str) -> Option<Color> {
    Color::ALL
        .into_iter()
        .find(|color| format!("{color:?}").eq_ignore_ascii_case(word))
}

fn text_word_substitution(
    domain: TextWordDomain,
    verb: ScriptVerb,
    from: &str,
    to: &str,
) -> Option<TextWordSubstitution> {
    match domain {
        TextWordDomain::Color | TextWordDomain::ColorOrBasicLandType
            if verb == ScriptVerb::Colors =>
        {
            Some(TextWordSubstitution::Color {
                from: text_edit_color(from)?,
                to: text_edit_color(to)?,
            })
        }
        TextWordDomain::BasicLandType | TextWordDomain::ColorOrBasicLandType
            if verb == ScriptVerb::Modes =>
        {
            Some(TextWordSubstitution::BasicLandType {
                from: land_type(from)?,
                to: land_type(to)?,
            })
        }
        _ => None,
    }
}

pub(super) fn mana_combination_answer(
    recipient: &PlayerView,
    pack: &CardPack,
    step: Option<&ActionStep>,
) -> Option<Result<Choice>> {
    use vizier_magic::{SemanticPendingSubject, VariableSelection};
    let view = recipient.view();
    let decision = view.variable.as_ref()?;
    let pending = recipient.recipient().graph().pending_variables.as_ref()?;
    let SemanticPendingSubject::ResolutionSpell(spell) = pending.subject else {
        return None;
    };
    let [variable] = decision.variables.as_slice() else {
        return None;
    };
    if variable.minimum.get() != 0 || variable.maximum.get() <= 0 {
        return None;
    }
    let row = view
        .stack
        .iter()
        .find(|row| row.handle == spell.0 && row.split_face_index.is_none())?;
    let (first, second) = pack
        .abilities(row.definition?)
        .into_iter()
        .filter_map(|ability| ability.programs.resolution)
        .filter_map(|program| pack.catalog().program(program))
        .find_map(vizier_content_magic::decode_mana_value_combination)?;
    let total = variable.maximum.get();
    let first_kind = crate::mana_kind(&format!("{first:?}"))?;
    let second_kind = crate::mana_kind(&format!("{second:?}"))?;
    let first_amount = if let Some(step) = step {
        let mut colors = step.positional().map(crate::mana_kind);
        let count = i64::try_from(step.positional().count()).ok()?;
        if count != total
            || !colors.all(|color| color == Some(first_kind) || color == Some(second_kind))
        {
            return Some(Err(ComplianceError::invalid(
                "scripted colors do not form the offered mana combination",
            )));
        }
        i64::try_from(
            step.positional()
                .filter(|color| crate::mana_kind(color) == Some(first_kind))
                .count(),
        )
        .ok()?
    } else {
        // With no answer the Cantrip runner takes the first color in WUBRG order.
        let first_offered = crate::MANA_KINDS
            .iter()
            .find(|(kind, _, _)| *kind == first_kind || *kind == second_kind)?;
        if first_offered.0 == first_kind {
            total
        } else {
            0
        }
    };
    Some(Ok((
        decision.subject,
        ChoiceCommand::Direct(MagicCommand::ChooseVariables {
            decision_id: decision.id,
            decision_revision: decision.revision,
            variables: vec![VariableSelection {
                variable: variable.id,
                value: GameInt::new(first_amount),
            }],
        }),
    )))
}

pub(crate) fn mana_combination_answer_offered(
    recipient: &PlayerView,
    pack: &CardPack,
    step: &ActionStep,
) -> Option<bool> {
    if step.arguments.is_empty() && !step.text.contains('(') {
        return mana_combination_answer(recipient, pack, None).map(|answer| answer.is_ok());
    }
    mana_combination_answer(recipient, pack, Some(step)).map(|answer| answer.is_ok())
}

pub(crate) fn color_answer_offered(
    recipient: &PlayerView,
    pack: &CardPack,
    step: &ActionStep,
) -> Result<bool> {
    let view = recipient.view();
    if let Some(mode) = &view.mode
        && mode.prompt == "Choose a color"
    {
        let labels = mode_labels(view, pack);
        if labels.len() != mode.modes.len() {
            return Err(ComplianceError::unsupported(
                "color refusal requires the offered labels",
            ));
        }
        let count = step.positional().count();
        let mut selected = std::collections::BTreeSet::new();
        return Ok(
            (mode.minimum as usize..=mode.maximum as usize).contains(&count)
                && step.positional().all(|name| {
                    labels
                        .iter()
                        .find_map(|(&id, label)| label.eq_ignore_ascii_case(name).then_some(id))
                        .is_some_and(|id| mode.allow_repetition || selected.insert(id))
                }),
        );
    }
    scalar_choice(recipient, step).map(|answer| answer.is_some())
}

fn land_type(word: &str) -> Option<BasicLandType> {
    BasicLandType::ALL
        .into_iter()
        .find(|land| format!("{land:?}").eq_ignore_ascii_case(word))
}

pub(crate) fn try_component(
    scenario: &mut Scenario,
    actor: PlayerId,
    step: &ActionStep,
) -> Result<bool> {
    let definition = scenario
        .clients
        .read(&scenario.engine, actor, |recipient| {
            let Some(choice) = recipient.view().component.as_ref() else {
                return Ok(None);
            };
            component_answer(choice, scenario.engine.card_pack(), step)
                .map(Some)
                .ok_or_else(|| ComplianceError::invalid("private component is not offered"))
        })??;
    let Some(definition) = definition else {
        return Ok(false);
    };
    let outcome =
        scenario
            .clients
            .answer_component_offer(&mut scenario.engine, actor, definition)?;
    post_action(outcome)?;
    Ok(true)
}

fn component_answer(
    choice: &vizier_magic::VisibleComponentDecision,
    pack: &CardPack,
    step: &ActionStep,
) -> Option<vizier_content_magic::CardDefId> {
    let mut names = step.positional();
    let spec = ObjectSpec::parse(names.next()?);
    if names.next().is_some()
        || spec.copy.is_some()
        || spec.holder.is_some_and(|holder| holder != choice.subject)
        || spec.zone.is_some_and(|zone| zone != ZoneKind::Sideboard)
    {
        return None;
    }
    choice.candidates.iter().find_map(|candidate| {
        pack.name_for_definition(candidate.definition)
            .is_some_and(|name| name.eq_ignore_ascii_case(spec.name))
            .then_some(candidate.definition)
    })
}

pub(crate) fn object_answer_offered(
    recipient: &PlayerView,
    pack: &CardPack,
    step: &ActionStep,
) -> Result<Option<bool>> {
    let view = recipient.view();
    if let Some(choice) = &view.component
        && step.verb == ScriptVerb::Choose
    {
        let offered = if step.positional().next().is_none() {
            choice.cancelable
        } else {
            component_answer(choice, pack, step).is_some()
        };
        return Ok(Some(offered));
    }
    let graph = recipient.recipient().graph();
    if let Some(group) = &view.object_group {
        let count = step.positional().count();
        if !(group.minimum as usize..=group.maximum as usize).contains(&count) {
            return Ok(Some(false));
        }
    } else if let Some(pending) = &graph.pending_object_choice
        && step.positional().count() != 1
    {
        if step.positional().next().is_none()
            && (step.verb == ScriptVerb::Search
                || crate::payment::is_resolution(Some(pending.subject)))
        {
            let offered = view
                .object_choice
                .as_ref()
                .is_some_and(|choice| choice.cancelable);
            return Ok(Some(offered));
        }
        return Err(ComplianceError::unsupported(
            "refusal spans sequential object choices",
        ));
    }
    match named_objects(recipient, pack, step) {
        Ok(choice) => Ok(choice.map(|_| true)),
        Err(error) if error.kind() == vizier_compliance::ComplianceErrorKind::Invalid => {
            Ok(Some(false))
        }
        Err(error) => Err(error),
    }
}

pub(super) fn named_objects(
    player_view: &PlayerView,
    pack: &CardPack,
    step: &ActionStep,
) -> Result<Option<Choice>> {
    let view = player_view.view();
    let graph = player_view.recipient().graph();
    let names = step.positional().collect::<Vec<_>>();
    let search = step.verb == ScriptVerb::Search;
    let pending = graph.pending_object_choice.as_ref();
    if let Some(choice) = &view.object_choice
        && (pending.is_some() || graph.pending_constrained_untap.is_some())
        && (!search || pending.is_some_and(|pending| !pending.inspected.is_empty()))
    {
        if names.is_empty()
            && pending.is_some_and(|pending| crate::payment::is_resolution(Some(pending.subject)))
        {
            if !choice.cancelable {
                return Err(ComplianceError::invalid(
                    "the resolving single-object choice requires a selection",
                ));
            }
            return Ok(Some((
                choice.subject,
                ChoiceCommand::Direct(MagicCommand::DecisionCancellation {
                    decision_id: choice.id,
                    decision_revision: choice.revision,
                }),
            )));
        }
        let [name] = names.as_slice() else {
            return Err(ComplianceError::unsupported(
                "single-object prompt requires one name",
            ));
        };
        let inspected = pending.map_or(&[][..], |pending| pending.inspected.as_slice());
        let handle = choose_object(player_view, pack, &choice.candidates, inspected, name)?;
        return Ok(Some((
            choice.subject,
            ChoiceCommand::Object {
                id: choice.id,
                revision: choice.revision,
                handle,
            },
        )));
    }
    if let Some(group) = &view.object_group
        && (!search || group.kind == ObjectGroupChoiceKind::LibrarySelection)
    {
        let pending = graph.pending_object_group.as_ref();
        let inspected = pending.map_or(&[][..], |pending| pending.inspected.as_slice());
        let keep = group.kind == ObjectGroupChoiceKind::SacrificePermanents
            && matches!(pending.map(|pending| pending.subject),
                Some(vizier_magic::SemanticPendingSubject::ResolutionSpell(spell))
                    if view.stack.iter().any(|row| row.handle == spell.0
                        && row.definition.and_then(|card| pack.name_for_definition(card)) == Some("Balance")));
        let count = if keep {
            group.candidates.len().checked_sub(names.len())
        } else {
            Some(names.len())
        };
        if !count
            .is_some_and(|count| (group.minimum as usize..=group.maximum as usize).contains(&count))
        {
            return Err(ComplianceError::unsupported(
                "scripted object count differs from the offer",
            ));
        }
        let mut remaining = group.candidates.clone();
        let mut handles = Vec::new();
        for name in names {
            let handle = choose_object(player_view, pack, &remaining, inspected, name)?;
            handles.push(handle);
            remaining.retain(|candidate| *candidate != handle);
        }
        if keep {
            // Cantrip names the permanents to keep. The native prompt asks
            // for the complement, which must still be in its candidate set.
            handles = remaining;
        }
        if places_hand_cards_on_top(group) {
            // Cantrip chooses in placement order, so the last card ends on
            // top. Vizier's prompt takes the final top-to-bottom order.
            handles.reverse();
        }
        return Ok(Some((
            group.subject,
            ChoiceCommand::ObjectGroup {
                id: group.id,
                revision: group.revision,
                handles,
            },
        )));
    }
    Ok(None)
}

pub(super) fn choose_object(
    player_view: &PlayerView,
    pack: &CardPack,
    candidates: &[u64],
    inspected: &[vizier_magic::SemanticInspectedCard],
    name: &str,
) -> Result<u64> {
    let offered = candidates
        .iter()
        .copied()
        .map(VisibleTarget::Handle)
        .collect::<Vec<_>>();
    if let Some(VisibleTarget::Handle(handle)) =
        select_target(player_view, pack, Some(name), &offered)?
    {
        return Ok(handle);
    }
    let spec = ObjectSpec::parse(name);
    if spec.zone.is_none_or(|zone| zone == ZoneKind::Library) {
        let matches = inspected
            .iter()
            .filter(|row| {
                candidates.contains(&row.handle.0)
                    && spec.holder.is_none_or(|holder| holder == row.owner)
                    && pack
                        .name_for_definition(row.definition)
                        .is_some_and(|actual| actual.eq_ignore_ascii_case(spec.name))
            })
            .collect::<Vec<_>>();
        if (spec.copy.is_none() || inspected.len() == matches.len())
            && let Some(row) = pick(&matches, spec.copy)
        {
            return Ok(row.handle.0);
        }
    }
    if let Some(handle) =
        crate::objects::retained_source_choice(player_view, pack, spec, candidates)?
    {
        return Ok(handle);
    }
    Err(ComplianceError::invalid(format!(
        "object {name:?} is not offered"
    )))
}

pub(super) fn option_choice(
    recipient: &PlayerView,
    pack: &CardPack,
    step: &ActionStep,
) -> Result<Option<Choice>> {
    let view = recipient.view();
    let graph = recipient.recipient().graph();
    let name = step.positional().next().expect("validated option");
    match step.verb {
        ScriptVerb::Number => {
            let Some(variable) = &view.variable else {
                return Ok(None);
            };
            let [pending] = variable.variables.as_slice() else {
                return Err(ComplianceError::unsupported(
                    "number prompt has several variables",
                ));
            };
            let value = GameInt::new(
                name.parse()
                    .map_err(|_| ComplianceError::invalid("invalid number"))?,
            );
            if !(pending.minimum..=pending.maximum).contains(&value) {
                return Err(ComplianceError::invalid("number outside the offered range"));
            }
            Ok(Some((
                variable.subject,
                ChoiceCommand::Direct(MagicCommand::ChooseVariables {
                    decision_id: variable.id,
                    decision_revision: variable.revision,
                    variables: vec![vizier_magic::VariableSelection {
                        variable: pending.id,
                        value,
                    }],
                }),
            )))
        }
        ScriptVerb::ChoosePlayer => {
            if graph.pending_entry_values.is_none()
                && graph.pending_targets.as_ref().is_none_or(|target| {
                    matches!(
                        target.purpose,
                        vizier_magic::SemanticTargetChoicePurpose::Targets
                    )
                })
            {
                return Ok(None);
            }
            target_choice(recipient, pack, &[name])
        }
        ScriptVerb::Replace => {
            if let Some(decision) = &view.damage_order {
                let option = if let Ok(number) = name.parse::<usize>() {
                    pick(&decision.options, Some(number))
                } else {
                    let kind = if name.eq_ignore_ascii_case("prevents the damage") {
                        Some(DamageInterceptionKind::Prevention)
                    } else if name.eq_ignore_ascii_case("redirects the damage") {
                        Some(DamageInterceptionKind::Redirection)
                    } else {
                        None
                    };
                    let capacity = name
                        .to_ascii_lowercase()
                        .strip_prefix("prevents up to ")
                        .and_then(|name| name.strip_suffix(" damage"))
                        .and_then(|amount| amount.parse::<i64>().ok());
                    use vizier_magic::DamageInterceptionBasis as Basis;
                    // Cantrip's granted prevention hint is "prevents the damage".
                    // A counter-backed prevention from the same permanent has its
                    // own hint for removing the counter.
                    let created_prevention = kind == Some(DamageInterceptionKind::Prevention)
                        && decision.options.iter().any(|option| {
                            option.kind == DamageInterceptionKind::Prevention
                                && option.basis == Some(Basis::CreatedEffect)
                        })
                        && decision
                            .options
                            .iter()
                            .filter(|option| option.kind == DamageInterceptionKind::Prevention)
                            .all(|option| {
                                matches!(
                                    option.basis,
                                    Some(Basis::CreatedEffect | Basis::CounterBacked)
                                )
                            });
                    // A named Cantrip replacement picks the first offered match.
                    decision.options.iter().find(|option| {
                        (kind == Some(option.kind)
                            && (!created_prevention || option.basis == Some(Basis::CreatedEffect)))
                            || capacity.is_some_and(|capacity| {
                                option.prevention_capacity == Some(capacity)
                            })
                            || option
                                .source_definition
                                .and_then(|definition| pack.name_for_definition(definition))
                                .is_some_and(|source| source.eq_ignore_ascii_case(name))
                            || option.source.is_some_and(|handle| {
                                matches!(
                                    select_target(
                                        recipient,
                                        pack,
                                        Some(name),
                                        &[VisibleTarget::Handle(handle)]
                                    ),
                                    Ok(Some(_))
                                )
                            })
                    })
                };
                return option
                    .map(|option| Some(damage_choice(decision, option.id)))
                    .ok_or_else(|| {
                        ComplianceError::unsupported("damage replacement has no visible match")
                    });
            }
            let Some(decision) = &view.replacement else {
                return Ok(None);
            };
            let option = if let Ok(number) = name.parse::<usize>() {
                pick(&decision.options, Some(number))
            } else {
                let offers = decision
                    .options
                    .iter()
                    .filter_map(|option| option.source.map(VisibleTarget::Handle))
                    .collect::<Vec<_>>();
                match select_target(recipient, pack, Some(name), &offers)? {
                    Some(VisibleTarget::Handle(handle)) => decision
                        .options
                        .iter()
                        .find(|option| option.source == Some(handle)),
                    _ => None,
                }
            }
            .ok_or_else(|| {
                ComplianceError::unsupported("replacement is not visible by name or ordinal")
            })?;
            Ok(Some((
                decision.subject,
                ChoiceCommand::Direct(MagicCommand::ChooseReplacement {
                    decision_id: decision.id,
                    decision_revision: decision.revision,
                    option: option.id,
                }),
            )))
        }
        _ => unreachable!("validated typed option"),
    }
}

fn damage_choice(decision: &vizier_magic::VisibleDamageOrderDecision, option: u32) -> Choice {
    (
        decision.subject,
        ChoiceCommand::Direct(MagicCommand::ChooseDamageInterception {
            decision_id: decision.id,
            decision_revision: decision.revision,
            option,
        }),
    )
}

pub(super) fn default_damage_choice(
    decision: &vizier_magic::VisibleDamageOrderDecision,
) -> Option<Choice> {
    let (first, rest) = decision.options.split_first()?;
    // Cantrip answers an omitted replacement order with the first offer.
    // Accept that default for finite prevention shields and equivalent offers.
    let finite_prevention = |option: &vizier_magic::VisibleDamageInterceptionOption| {
        option.kind == DamageInterceptionKind::Prevention
            && option.basis == Some(vizier_magic::DamageInterceptionBasis::CreatedEffect)
            && option.prevention_capacity.is_some()
    };
    let equivalent = first.kind != DamageInterceptionKind::Decline
        && rest.iter().all(|option| {
            option.kind == first.kind
                && option.basis == first.basis
                && option.source == first.source
                && option.source_definition == first.source_definition
                && option.prevention_capacity == first.prevention_capacity
        });
    (equivalent || finite_prevention(first) && rest.iter().all(finite_prevention))
        .then(|| damage_choice(decision, first.id))
}

pub(super) fn optional_damage(
    decision: &vizier_magic::VisibleDamageOrderDecision,
    accept: bool,
) -> Option<Choice> {
    let [first, second] = decision.options.as_slice() else {
        return None;
    };
    let (apply, decline) = match (first.kind, second.kind) {
        (
            DamageInterceptionKind::Decline,
            DamageInterceptionKind::Prevention | DamageInterceptionKind::Redirection,
        ) => (second, first),
        (
            DamageInterceptionKind::Prevention | DamageInterceptionKind::Redirection,
            DamageInterceptionKind::Decline,
        ) => (first, second),
        _ => return None,
    };
    Some(damage_choice(
        decision,
        if accept { apply.id } else { decline.id },
    ))
}

pub(super) fn coin_flip_choice(recipient: &PlayerView, again: bool) -> Option<Choice> {
    let pending = recipient.recipient().graph().pending_coin_flip.as_ref()?;
    let decision = recipient.view().value_choice.as_ref()?;
    let value = DecisionValue::Bool(again);
    (decision.subject == pending.decision_player && decision.candidates.contains(&value)).then_some(
        (
            decision.subject,
            ChoiceCommand::Direct(MagicCommand::ChooseValue {
                decision_id: decision.id,
                decision_revision: decision.revision,
                value,
            }),
        ),
    )
}

pub(super) fn scalar_choice(player_view: &PlayerView, step: &ActionStep) -> Result<Option<Choice>> {
    let view = player_view.view();
    let Some(choice) = &view.value_choice else {
        return Ok(None);
    };
    let value = match step.verb {
        ScriptVerb::Accept | ScriptVerb::Decline
            if player_view.recipient().graph().pending_coin_flip.is_none() =>
        {
            let value = DecisionValue::Bool(step.verb == ScriptVerb::Accept);
            choice.candidates.contains(&value).then_some(value)
        }
        ScriptVerb::Name | ScriptVerb::Colors | ScriptVerb::Modes => {
            let mut names = step.positional();
            let Some(name) = names.next().filter(|_| names.next().is_none()) else {
                return Ok(None);
            };
            choice
                .candidates
                .iter()
                .copied()
                .zip(&choice.labels)
                .find_map(|(candidate, label)| match (step.verb, candidate) {
                    (ScriptVerb::Name, DecisionValue::CardName(_))
                    | (ScriptVerb::Colors, DecisionValue::Color(_))
                    | (
                        ScriptVerb::Modes,
                        DecisionValue::BasicLandType(_)
                        | DecisionValue::LandType(_)
                        | DecisionValue::CreatureType(_)
                        | DecisionValue::Color(_),
                    ) if label.eq_ignore_ascii_case(name) => Some(candidate),
                    _ => None,
                })
        }
        _ => None,
    };
    Ok(value.map(|value| {
        (
            choice.subject,
            ChoiceCommand::Direct(MagicCommand::ChooseValue {
                decision_id: choice.id,
                decision_revision: choice.revision,
                value,
            }),
        )
    }))
}

pub(crate) fn ability_text(pack: &CardPack, ability: AbilityDefId) -> Option<String> {
    let catalog = pack.catalog();
    let owner = match catalog.ability(ability)?.owner {
        AbilityOwner::Face(face) => catalog.face(face)?.name,
        AbilityOwner::Token(token) => catalog.token(token)?.name,
    };
    let report = RulesTextRenderer::new(catalog, ReminderPolicy::None).render_current(
        owner,
        &[ability],
        &[],
        &[],
    );
    report
        .is_complete()
        .then(|| report.plain_text(catalog).ok())
        .flatten()
}

/// Resolve text only when one catalog ability matches the recipient's complete
/// set of offered mode IDs and the renderer has one bullet per offered mode.
pub(crate) fn mode_labels(
    view: &MagicView,
    pack: &CardPack,
) -> std::collections::BTreeMap<u32, String> {
    let Some(decision) = &view.mode else {
        return Default::default();
    };
    if !decision.labels.is_empty() {
        return decision.labels.clone();
    }
    let Some(source) = &view.decision_source else {
        return Default::default();
    };
    if let Some(labels) = entry_characteristic_labels(view, pack, source.definition) {
        return labels;
    }
    let candidates = pack.abilities(source.definition);
    let mut matching = candidates.iter().filter_map(|ability| {
        let spec = ability.mode_choice.as_ref()?;
        spec.modes
            .iter()
            .map(|mode| mode.ordinal)
            .eq(decision.modes.iter().map(|mode| mode.0))
            .then_some(ability.id)
    });
    let Some(ability) = matching.next().filter(|_| matching.next().is_none()) else {
        return Default::default();
    };
    let Some(text) = ability_text(pack, ability) else {
        return Default::default();
    };
    let labels = text
        .lines()
        .filter_map(|line| line.trim_start().strip_prefix('•'))
        .map(str::trim)
        .collect::<Vec<_>>();
    if labels.len() != decision.modes.len() {
        return Default::default();
    }
    decision
        .modes
        .iter()
        .zip(labels)
        .map(|(id, label)| (id.0, label.to_owned()))
        .collect()
}

fn entry_characteristic_labels(
    view: &MagicView,
    pack: &CardPack,
    card: vizier_content_magic::CardDefId,
) -> Option<std::collections::BTreeMap<u32, String>> {
    let source = view.decision_source.as_ref()?;
    let decision = view.mode.as_ref()?;
    if source.is_ability || decision.cancelable || decision.minimum != 1 || decision.maximum != 1 {
        return None;
    }
    let choices = pack.entry_characteristics(card)?;
    if !decision
        .modes
        .iter()
        .map(|mode| mode.0 as usize)
        .eq(1..=choices.options.len())
    {
        return None;
    }
    let type_line = pack
        .default_face(card)?
        .type_line
        .card_types
        .iter()
        .map(|id| {
            pack.catalog()
                .registries
                .card_types
                .get(*id)
                .map(|name| name.external_id.to_ascii_lowercase())
        })
        .collect::<Option<Vec<_>>>()?
        .join(" ");
    Some(
        decision
            .modes
            .iter()
            .zip(choices.options)
            .map(|(mode, option)| {
                let mut label = format!("{}/{}", option.power, option.toughness);
                if let Some(subtype) = option.add_subtype {
                    label.push(' ');
                    label.push_str(&subtype);
                }
                label.push(' ');
                label.push_str(&type_line);
                if !option.keywords.is_empty() {
                    label.push_str(" with ");
                    label.push_str(
                        &option
                            .keywords
                            .iter()
                            .map(|keyword| keyword.oracle_name().to_ascii_lowercase())
                            .collect::<Vec<_>>()
                            .join(", "),
                    );
                }
                (mode.0, label)
            })
            .collect(),
    )
}

pub(super) fn mode_choice(
    view: &MagicView,
    pack: &CardPack,
    step: &ActionStep,
) -> Result<Option<Choice>> {
    if let Some(decision) = &view.tap_state {
        let option = step
            .positional()
            .next()
            .filter(|_| step.positional().count() == 1)
            .ok_or_else(|| ComplianceError::unsupported("tap decision needs a single mode"))?;
        let command = if option.eq_ignore_ascii_case("Do nothing") && decision.cancelable {
            MagicCommand::DecisionCancellation {
                decision_id: decision.id,
                decision_revision: decision.revision,
            }
        } else {
            let tapped = if option.eq_ignore_ascii_case("Tap") {
                true
            } else if option.eq_ignore_ascii_case("Untap") {
                false
            } else {
                return Err(ComplianceError::unsupported("unknown tap decision mode"));
            };
            MagicCommand::ChooseTappedState {
                decision_id: decision.id,
                decision_revision: decision.revision,
                tapped,
            }
        };
        return Ok(Some((decision.subject, ChoiceCommand::Direct(command))));
    }
    if let Some(decision) = &view.basic_land_type {
        if let Some(land_type) = step.positional().next().and_then(land_type)
            && step.positional().count() == 1
            && decision.options.contains(&land_type)
        {
            return Ok(Some((
                decision.subject,
                ChoiceCommand::Direct(MagicCommand::ChooseBasicLandType {
                    decision_id: decision.id,
                    decision_revision: decision.revision,
                    land_type,
                }),
            )));
        }
        return Ok(None);
    }
    let Some(decision) = view
        .mode
        .as_ref()
        .filter(|mode| mode.authority == view.viewer)
    else {
        return Ok(None);
    };
    let labels = mode_labels(view, pack);
    let mut modes = Vec::new();
    for spec in step.positional() {
        let mode = if let Ok(number) = spec.parse::<u32>() {
            decision.modes.iter().find(|mode| mode.0 == number)
        } else {
            let wanted = spec.to_lowercase();
            decision.modes.iter().find(|mode| {
                labels
                    .get(&mode.0)
                    .is_some_and(|label| label.to_lowercase().contains(&wanted))
            })
        }
        .ok_or_else(|| {
            ComplianceError::unsupported(format!(
                "mode {spec:?} is not visible by name or ordinal; offers: {labels:?}"
            ))
        })?;
        modes.push(*mode);
    }
    let command = MagicCommand::ChooseModes {
        decision_id: decision.id,
        decision_revision: decision.revision,
        modes,
    };
    Ok(Some((decision.subject, ChoiceCommand::Direct(command))))
}
