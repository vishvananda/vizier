//! Check refused priority actions through the acting seat's legal offers.
use cantrip_script::parse::{ActionStep, ScriptStep, ScriptVerb, ZoneKind};
use vizier_compliance::PlayerViewSession;
use vizier_magic::{
    ActionOffer, CardPack, CommandRejection, HypotheticalPosition, MagicCommand, MagicEngine,
    MagicOutcome, VisibleActionKind, VisibleTarget,
};

use super::{
    ComplianceError, MANA_KINDS, MAX_ADVANCE, ObjectSpec, PlayerId, Result, Scenario, mana_kind,
    select_target,
};

type Kind = VisibleActionKind;

pub(super) fn supports(action: &ActionStep) -> bool {
    if prompt_check(action)
        || matches!(action.verb, ScriptVerb::Cancel | ScriptVerb::Undo)
            && action.arguments.is_empty()
    {
        return true;
    }
    if matches!(action.verb, ScriptVerb::Attack | ScriptVerb::Block) {
        return action.arguments.iter().all(|arg| arg.key.is_none())
            || action.verb == ScriptVerb::Block
                && action.arguments.len() == 1
                && action.named("Count") == Some("0")
            || action.verb == ScriptVerb::Attack
                && action.arguments.len() == 2
                && action.positional().count() == 1
                && action.named("Alone") == Some("yes");
    }
    if action.card.is_none() || action.copy == Some(0) {
        return false;
    }
    if action.verb == ScriptVerb::Activate && action.zone.is_none() {
        return action.copy.is_none()
            && (action.arguments.is_empty()
                || action.arguments.len() == 1
                    && action
                        .named("Mana")
                        .is_some_and(|mode| mode.eq_ignore_ascii_case("short")));
    }
    let valid_source = match action.verb {
        ScriptVerb::Play => super::valid_land_play(action),
        ScriptVerb::Foretell | ScriptVerb::Suspend => {
            action.zone == Some(ZoneKind::Hand) && action.positional().next().is_none()
        }
        ScriptVerb::Cast => {
            if alternative_cost(action).is_some() {
                action.positional().next().is_none()
                    && action.named("X").is_none()
                    && action.named("Target").is_none()
            } else {
                super::cast_kind(action).is_some()
                    && action.named("Ability").is_none_or(|form| {
                        !form.eq_ignore_ascii_case("adventure")
                            && super::choices::alternative_cost_label(form).is_none()
                    })
            }
        }
        ScriptVerb::Activate => matches!(
            action.zone,
            Some(ZoneKind::Battlefield | ZoneKind::Hand | ZoneKind::Graveyard)
        ),
        _ => false,
    };
    valid_source
        && action.positional().count() + usize::from(action.named("Target").is_some()) <= 1
        && action.arguments.iter().all(|argument| {
            matches!(
                argument.key.as_deref(),
                None | Some(
                    "Target"
                        | "Ability"
                        | "Color"
                        | "Mana"
                        | "X"
                        | "Kicked"
                        | "Convoke"
                        | "Sacrifice"
                )
            )
        })
        && action.named("Ability").is_none_or(|ability| {
            ability
                .strip_prefix('#')
                .is_none_or(|ordinal| ordinal.parse::<u32>().is_ok_and(|ordinal| ordinal > 0))
        })
        && action
            .named("Color")
            .is_none_or(|color| action.verb == ScriptVerb::Activate && mana_kind(color).is_some())
        && action
            .named("Mana")
            .is_none_or(|mode| mode.eq_ignore_ascii_case("short"))
        && action.named("X").is_none_or(|x| x.parse::<u32>().is_ok())
        && action.named("Convoke").is_none_or(|objects| {
            matches!(action.verb, ScriptVerb::Cast | ScriptVerb::Activate)
                && !objects.trim().is_empty()
                && action.named("Sacrifice").is_none()
        })
        && action.named("Sacrifice").is_none_or(|object| {
            action.verb == ScriptVerb::Activate
                && action.zone == Some(ZoneKind::Battlefield)
                && action.positional().next().is_none()
                && !object.trim().is_empty()
                && action.arguments.len() == 1
        })
        && action.named("Kicked").is_none_or(|count| {
            action.verb == ScriptVerb::Cast
                && super::payment::inline_election_count(count).is_some()
        })
}

pub(super) fn check(
    scenario: &mut Scenario,
    action: &ActionStep,
    next: Option<&ScriptStep>,
) -> Result<()> {
    let actor = PlayerId(action.bot as u32);
    if action.verb == ScriptVerb::Undo {
        return conclude_prompt_refusal(action, super::mana_undo::available(scenario, actor)?);
    }
    if action.verb == ScriptVerb::Cancel {
        let authority = scenario.choice_authority(actor, action.verb)?;
        let available = scenario.read_recipient(authority, |recipient| {
            let view = recipient.view();
            let cancelable = |subject, cancelable| (subject == actor).then_some(cancelable);
            view.variable
                .as_ref()
                .and_then(|choice| cancelable(choice.subject, choice.cancelable))
                .or_else(|| {
                    view.payment
                        .as_ref()
                        .and_then(|choice| cancelable(choice.subject, choice.cancelable))
                })
                .or_else(|| {
                    view.decision
                        .as_ref()
                        .and_then(|choice| cancelable(choice.subject, choice.cancelable))
                })
                .or_else(|| {
                    view.mode
                        .as_ref()
                        .and_then(|choice| cancelable(choice.subject, choice.cancelable))
                })
        })?;
        return match available {
            Some(true) => conclude_prompt_refusal(action, true),
            Some(false) => Ok(()),
            None => Err(ComplianceError::unsupported(
                "did not observe the cancellation boundary",
            )),
        };
    }
    if prompt_check(action) {
        return check_prompt(scenario, actor, action, next);
    }
    if matches!(action.verb, ScriptVerb::Attack | ScriptVerb::Block) {
        return super::combat::refuse(scenario, actor, action);
    }
    let start = scenario.read(actor, |view| view.turn.ordinal)?;
    let pack = scenario.engine.card_pack().clone();
    for _ in 0..MAX_ADVANCE {
        if scenario.read(actor, |view| view.turn.ordinal)?
            > start + u64::from(cantrip_script::run::TURNS_TO_WAIT)
        {
            break;
        }
        if action.verb == ScriptVerb::Activate && action.zone == Some(ZoneKind::Battlefield) {
            let authority = scenario.choice_authority(actor, ScriptVerb::PayCost)?;
            if let Some(offered) = scenario.read_recipient(authority, |recipient| {
                super::payment::controlled_mana_refusal(recipient, &pack, action)
            })?? {
                return conclude_prompt_refusal(action, offered);
            }
        }
        if let Some(offered) = scenario.read_recipient(actor, |recipient| {
            super::payment::forced_mana_offers(recipient, &pack, actor, action)
                .map(|(_, offers)| !offers.is_empty())
        })? {
            return conclude_prompt_refusal(action, offered);
        }
        if let Some(offered) = scenario.read_recipient(actor, |recipient| {
            super::payment::squad_exile_refusal(recipient, &pack, action)
        })? {
            return conclude_prompt_refusal(action, offered);
        }
        if let Some(wanted) = action.named("X").and_then(|x| x.parse::<u32>().ok())
            && let Some(offered) =
                scenario
                    .clients
                    .read(&scenario.engine, actor, |recipient| {
                        let Some(choice) = &recipient.view().variable else {
                            return Ok(None);
                        };
                        let pending = recipient
                            .recipient()
                            .graph()
                            .pending_variables
                            .as_ref()
                            .ok_or_else(|| {
                                ComplianceError::unsupported("variable source is not visible")
                            })?;
                        let source = match pending.subject {
                            vizier_magic::SemanticPendingSubject::Cast(source)
                            | vizier_magic::SemanticPendingSubject::CastBack(source)
                            | vizier_magic::SemanticPendingSubject::ActivatedAbility {
                                source,
                                ..
                            } => source,
                            _ => {
                                return Err(ComplianceError::unsupported(
                                    "refusal refers to a different variable decision",
                                ));
                            }
                        };
                        let handles =
                            super::objects::action_source_handles(recipient, &pack, actor, action);
                        if !handles.contains(&source.0) {
                            return Err(ComplianceError::invalid(
                                "refusal names a different variable source",
                            ));
                        }
                        let [variable] = choice.variables.as_slice() else {
                            return Err(ComplianceError::unsupported(
                                "refusal expects exactly one variable",
                            ));
                        };
                        let wanted = vizier_magic::state::GameInt::new(i64::from(wanted));
                        Ok(Some(variable.contains(wanted)))
                    })??
        {
            return if offered {
                Err(ComplianceError::invalid(format!(
                    "X was offered: {}",
                    action.text
                )))
            } else {
                Ok(())
            };
        }
        if scenario.read(actor, |view| {
            view.priority.holder == Some(actor)
                && view
                    .actions
                    .iter()
                    .any(|offer| offer.kind == Kind::PassPriority)
        })? {
            if let Some(target) = action
                .named("Target")
                .or_else(|| action.positional().next())
            {
                let spec = ObjectSpec::parse(target);
                let witness = spec
                    .holder
                    .filter(|_| spec.zone == Some(ZoneKind::Hand))
                    .unwrap_or(actor);
                scenario
                    .clients
                    .read(&scenario.engine, witness, |recipient| {
                        confirm_target(recipient, &pack, target)
                    })??;
            }
            let election = alternative_cost(action)
                .map(|label| ("Choose casting cost", label))
                .or_else(|| {
                    super::named_split_face(action)
                        .map(|face| (super::choices::SPLIT_FACE_PROMPT, face))
                });
            let sacrifice = action.named("Sacrifice");
            let check_target_price = needs_selected_target_quote(&pack, action);
            let is_offered = if let Some(sacrifice) = sacrifice {
                check_activation_sacrifice(
                    &scenario.clients,
                    scenario.engine.clone(),
                    actor,
                    action,
                    sacrifice,
                )?
            } else if election.is_some() || check_target_price {
                check_cast_announcement(
                    &scenario.clients,
                    scenario.engine.clone(),
                    actor,
                    action,
                    election,
                )?
            } else {
                scenario
                    .clients
                    .read(&scenario.engine, actor, |recipient| {
                        check_offers(recipient, &pack, actor, action)
                    })??
            };
            if is_offered {
                return Err(ComplianceError::invalid(format!(
                    "action was offered: {}",
                    action.text
                )));
            }
            if action.verb == ScriptVerb::Play {
                return Ok(());
            }

            // Cantrip distinguishes a rule preventing an announcement from
            // an otherwise legal action that only needs more mana. Query a
            // separate rules position, then decode that seat's offers again.
            let mana = MANA_KINDS.map(|(kind, _, _)| kind);
            let fork = HypotheticalPosition::from_engine(scenario.engine.clone())
                .assume_unbounded_mana(actor, &mana, &[])
                .ok_or_else(|| ComplianceError::fault("could not build mana comparison"))?;
            let with_mana = if let Some(sacrifice) = sacrifice {
                check_activation_sacrifice(
                    &scenario.clients,
                    fork.engine().clone(),
                    actor,
                    action,
                    sacrifice,
                )?
            } else if election.is_some() || check_target_price {
                check_cast_announcement(
                    &scenario.clients,
                    fork.engine().clone(),
                    actor,
                    action,
                    election,
                )?
            } else {
                let mut clients = PlayerViewSession::new(fork.engine())?;
                clients.read(fork.engine(), actor, |recipient| {
                    check_offers(recipient, &pack, actor, action)
                })??
            };
            if with_mana != action.named("Mana").is_some() {
                return Err(ComplianceError::invalid(if with_mana {
                    "action would be offered with mana to spare"
                } else {
                    "action was also refused with mana to spare"
                }));
            }
            return Ok(());
        }
        scenario.idle()?;
    }
    Err(ComplianceError::invalid(
        "refusal never reached the player's priority",
    ))
}

/// The offer can be based on a legal discounted target other than the one
/// named in the refusal. Quote the locked price for this family of casts.
fn needs_selected_target_quote(pack: &CardPack, action: &ActionStep) -> bool {
    if action.verb != ScriptVerb::Cast
        || super::cast_kind(action) != Some(Kind::CastSpell)
        || action.named("Mana").is_none()
        || (action.named("Target").is_none() && action.positional().next().is_none())
        || action
            .arguments
            .iter()
            .any(|argument| !matches!(argument.key.as_deref(), None | Some("Target" | "Mana")))
    {
        return false;
    }
    let Some(face) = action
        .card
        .as_deref()
        .and_then(|name| pack.id_for_name(name))
        .and_then(|card| pack.default_face(card))
    else {
        return false;
    };
    let catalog = pack.catalog();
    face.abilities
        .iter()
        .filter_map(|ability| catalog.ability(*ability))
        .flat_map(|ability| &ability.programs.continuous)
        .filter_map(|program| catalog.program(*program))
        .any(|program| {
            matches!(
                vizier_content_magic::decode_static_cost_modifier(program),
                Ok(vizier_content_magic::StaticCostModifier::SelfSpellReductionIfTargetsTappedCreature { .. })
            )
        })
}

fn alternative_cost(action: &ActionStep) -> Option<&'static str> {
    if action.verb != ScriptVerb::Cast {
        return None;
    }
    let form = action.named("Ability")?;
    if action.zone != Some(ZoneKind::Hand)
        && !(action.zone == Some(ZoneKind::Exile) && form.eq_ignore_ascii_case("warp"))
    {
        return None;
    }
    super::choices::alternative_cost_label(form)
}

fn check_activation_sacrifice(
    session: &PlayerViewSession,
    mut engine: MagicEngine,
    actor: PlayerId,
    action: &ActionStep,
    sacrifice: &str,
) -> Result<bool> {
    let mut clients = session.fork(&engine)?;
    let pack = engine.card_pack().clone();
    let selected = clients.read(&engine, actor, |recipient| {
        confirm_target(recipient, &pack, sacrifice)?;
        super::select_action(recipient, &pack, actor, action, Kind::ActivateManaAbility)
    })??;
    let Some(offer) = selected else {
        return Ok(false);
    };
    let source = offer
        .source
        .and_then(|handle| clients.resolve(actor, handle))
        .ok_or_else(|| ComplianceError::fault("activation offer has no source"))?;
    let ability_ordinal = offer
        .ability_ordinal
        .ok_or_else(|| ComplianceError::fault("activation offer has no ability ordinal"))?;
    let command = match offer.kind {
        Kind::ActivateManaAbility => MagicCommand::ActivateManaAbility {
            activation: vizier_magic::ManaAbilityActivation {
                source,
                ability_ordinal,
                mana_kind: offer.mana_kind,
                sacrifice: None,
                counters_removed: None,
            },
        },
        Kind::ActivateAbility => MagicCommand::ActivateAbility {
            activation: vizier_magic::AbilityActivation {
                source,
                ability_ordinal,
            },
        },
        _ => {
            return Err(ComplianceError::fault(
                "activation probe selected the wrong action",
            ));
        }
    };
    let outcome = clients.submit(&mut engine, actor, command)?;
    match outcome {
        MagicOutcome::SuspendedPayment(_) => clients.read(&engine, actor, |recipient| {
            let choice = recipient
                .view()
                .payment
                .as_ref()
                .filter(|payment| payment.subject == actor)
                .ok_or_else(|| ComplianceError::fault("activation did not publish its payment"))?;
            let candidates = choice
                .sacrifices
                .iter()
                .map(|offer| VisibleTarget::Handle(offer.object))
                .collect::<Vec<_>>();
            select_target(recipient, &pack, Some(sacrifice), &candidates)
                .map(|target| target.is_some())
        })?,
        MagicOutcome::Rejected(
            CommandRejection::CannotPay | CommandRejection::ManaSourceUnavailable,
        ) => Ok(false),
        MagicOutcome::Faulted(fault) => Err(ComplianceError::fault(format!(
            "activation cost probe: {fault:?}"
        ))),
        _ => Err(ComplianceError::unsupported(
            "activation did not offer a projectable sacrifice cost",
        )),
    }
}

fn check_cast_announcement(
    session: &PlayerViewSession,
    mut engine: MagicEngine,
    actor: PlayerId,
    action: &ActionStep,
    election: Option<(&str, &str)>,
) -> Result<bool> {
    let mut clients = session.fork(&engine)?;
    let selected = clients.read(&engine, actor, |recipient| {
        super::select_action(
            recipient,
            engine.card_pack(),
            actor,
            action,
            Kind::CastSpell,
        )
    })??;
    let Some(offer) = selected else {
        return Ok(false);
    };
    let source = offer
        .source
        .and_then(|handle| clients.resolve(actor, handle))
        .ok_or_else(|| ComplianceError::fault("cast offer has no bound source"))?;
    let mut outcome = clients.submit(
        &mut engine,
        actor,
        MagicCommand::CastSpell { object: source },
    )?;
    if let Some((prompt, label)) = election {
        match outcome {
            MagicOutcome::Faulted(fault) => {
                return Err(ComplianceError::fault(format!(
                    "cast-cost probe: {fault:?}"
                )));
            }
            MagicOutcome::Rejected(reason) => {
                return Err(ComplianceError::fault(format!(
                    "visible cast was rejected: {reason:?}"
                )));
            }
            MagicOutcome::SuspendedModes(_) => {}
            _ => return Ok(false),
        }
        let decision = clients.read(&engine, actor, |recipient| {
            super::choices::named_mode_answer(recipient.view(), prompt, label)
        })?;
        let Some((subject, choice)) = decision else {
            return Ok(false);
        };
        outcome = clients.answer(&mut engine, actor, subject, choice)?;
    }
    if let MagicOutcome::Suspended(decision) = &outcome
        && let Some(target) = action
            .named("Target")
            .or_else(|| action.positional().next())
    {
        let Some(answer) = super::choices::answer_named_target(
            &mut clients,
            &mut engine,
            decision.authority,
            target,
        )?
        else {
            return Ok(false);
        };
        outcome = answer;
    }
    match outcome {
        MagicOutcome::Rejected(
            CommandRejection::CannotPay
            | CommandRejection::CastTimingRestriction
            | CommandRejection::NoLegalTargets
            | CommandRejection::SorceryTiming,
        ) => Ok(false),
        MagicOutcome::Rejected(reason) => Err(ComplianceError::fault(format!(
            "visible casting cost was rejected: {reason:?}"
        ))),
        MagicOutcome::SuspendedPayment(payment) if election.is_none() => {
            clients.read(&engine, payment.authority, |recipient| {
                super::payment::has_complete_quote(recipient, engine.card_pack())
            })?
        }
        MagicOutcome::SuspendedPayment(_) | MagicOutcome::Committed(_) => Ok(true),
        MagicOutcome::Faulted(fault) => Err(ComplianceError::fault(format!(
            "cast-cost probe: {fault:?}"
        ))),
        other => Err(ComplianceError::unsupported(format!(
            "cast-cost probe has an additional decision: {other:?}"
        ))),
    }
}

fn prompt_check(action: &ActionStep) -> bool {
    match action.verb {
        ScriptVerb::Target | ScriptVerb::Modes => {
            action.arguments.iter().all(|arg| arg.key.is_none())
                || action.arguments.len() == 1
                    && action
                        .named("Count")
                        .is_some_and(|count| count.parse::<usize>().is_ok())
        }
        ScriptVerb::Divide | ScriptVerb::Colors => {
            action.arguments.iter().all(|arg| arg.key.is_none())
        }
        ScriptVerb::Choose | ScriptVerb::Search => {
            action.arguments.iter().all(|arg| arg.key.is_none())
                && action.positional().all(|name| {
                    let spec = ObjectSpec::parse(gone_object(name).unwrap_or(name));
                    cantrip_engine::card(spec.name).is_some() || spec.name.is_empty()
                })
        }
        ScriptVerb::PayCost => {
            action.arguments.is_empty()
                || action.arguments.len() == 1
                    && action.named("X").is_some_and(|x| x.parse::<u32>().is_ok())
        }
        ScriptVerb::Number => {
            action.arguments.is_empty()
                || action.arguments.len() == 1
                    && action
                        .positional()
                        .next()
                        .is_some_and(|number| number.parse::<i64>().is_ok())
        }
        ScriptVerb::ChoosePlayer => {
            action.arguments.iter().all(|arg| arg.key.is_none())
                && action.positional().count() <= 1
                && action
                    .positional()
                    .all(|name| super::bot_id(name).is_some())
        }
        ScriptVerb::Arrange => action.arguments.iter().all(|arg| arg.key.is_none()),
        ScriptVerb::Accept | ScriptVerb::Decline | ScriptVerb::Replace => {
            action.arguments.is_empty() && !action.text.contains('(')
        }
        _ => false,
    }
}

fn gone_object(name: &str) -> Option<&str> {
    let (prefix, rest) = name.split_once('.')?;
    (prefix.eq_ignore_ascii_case("Gone") && !rest.is_empty()).then_some(rest)
}

fn check_prompt(
    scenario: &mut Scenario,
    actor: PlayerId,
    action: &ActionStep,
    next: Option<&ScriptStep>,
) -> Result<()> {
    let pack = scenario.engine.card_pack().clone();
    let count = action
        .named("Count")
        .and_then(|count| count.parse::<usize>().ok());
    let names = action.positional().collect::<Vec<_>>();
    let bare = count.is_none()
        && names.is_empty()
        && !(matches!(action.verb, ScriptVerb::Choose | ScriptVerb::Search)
            && action.text.contains('('))
        && action.named("X").is_none();
    let start = scenario.read(actor, |view| view.turn.ordinal)?;
    for _ in 0..MAX_ADVANCE {
        if bare
            && action.verb == ScriptVerb::Target
            && super::choices::answer_forced_target_for_refusal(scenario, actor)?
        {
            continue;
        }
        if matches!(action.verb, ScriptVerb::Choose | ScriptVerb::Search)
            && names.len() > 1
            && scenario
                .clients
                .read(&scenario.engine, actor, |recipient| {
                    let graph = recipient.recipient().graph();
                    graph.pending_object_choice.is_some()
                        || graph.pending_constrained_untap.is_some()
                })?
            && let Some(offered) =
                super::choices::sequential_object_answer_offered(scenario, actor, action)?
        {
            return conclude_prompt_refusal(action, offered);
        }
        if action.verb == ScriptVerb::Modes
            && let Some(offered) = super::payment::conspire_refusal(scenario, actor, action)?
        {
            return conclude_prompt_refusal(action, offered);
        }
        let verdict = scenario
            .clients
            .read(&scenario.engine, actor, |recipient| {
                let view = recipient.view();
                if action.verb == ScriptVerb::Modes
                    && let Some(choice) = &view.value_choice
                    && choice.subject == actor
                    && !choice.candidates.is_empty()
                    && choice.candidates.iter().all(|candidate| matches!(candidate, vizier_magic::state::DecisionValue::LandType(_)))
                {
                    let offered = if bare {
                        true
                    } else if let Some(count) = count {
                        count == 1
                    } else if let [wanted] = names.as_slice() {
                        choice.labels.iter().any(|label| label.eq_ignore_ascii_case(wanted))
                    } else {
                        false
                    };
                    return Ok(Some(offered));
                }
                if action.verb == ScriptVerb::Modes
                    && let Some(offered) =
                        super::choices::color_set_offered(recipient, &pack, action, count)
                {
                    return Ok(Some(offered));
                }
                if action.verb == ScriptVerb::Modes
                    && let Some(offered) =
                        super::choices::sacrifice_or_damage_mode_offered(recipient, &pack, action)
                {
                    return Ok(Some(offered));
                }
                if action.verb == ScriptVerb::Choose
                    && let Some(offered) =
                        super::payment::cost_object_refusal(recipient, &pack, action)?
                {
                    return Ok(Some(offered));
                }
                if bare
                    && matches!(action.verb, ScriptVerb::Accept | ScriptVerb::Decline | ScriptVerb::PayCost)
                    && let Some(choice) = super::choices::resolution_resource_choice(recipient, &pack)
                {
                    return Ok(Some(if action.verb == ScriptVerb::Decline {
                        choice.cancelable
                    } else {
                        !choice.candidates.is_empty()
                    }));
                }
                if action.verb == ScriptVerb::Colors
                    && let Some(offered) = super::choices::mana_combination_answer_offered(recipient, &pack, action)
                {
                    return Ok(Some(offered));
                }
                if action.verb == ScriptVerb::Modes
                    && let Some(offered) = super::choices::modal_blast_answer_offered(recipient, &pack, action)?
                {
                    return Ok(Some(offered));
                }
                let graph = recipient.recipient().graph();
                if action.verb == ScriptVerb::Modes
                    && let Some(mode) = view.mode.as_ref()
                    && graph.pending_modes.as_ref().is_some_and(|pending| pending.mana_ability.is_some())
                {
                    let offered = bare || if let Some(count) = count {
                        (mode.minimum as usize..=mode.maximum as usize).contains(&count)
                    } else if let [wanted] = names.as_slice() {
                        mode.labels.values().any(|label| label.eq_ignore_ascii_case(wanted))
                    } else {
                        false
                    };
                    return Ok(Some(offered));
                }
                if action.verb == ScriptVerb::Arrange
                    && let Some(pending) = &graph.pending_object_choice
                    && super::choices::cloak_from_library(recipient, &pack, pending)
                {
                    // The top cards are disclosed so the chooser can select
                    // which to cloak. Their current order is not an answer set.
                    return Ok(Some(false));
                }
                if action.verb == ScriptVerb::Choose
                    && names.iter().any(|name| gone_object(name).is_some())
                    && let Some(group) = &graph.pending_object_group
                    && group.kind == vizier_magic::ObjectGroupChoiceKind::CoordinatedLandSelection
                    && group.candidates.iter().all(|candidate| {
                        view.battlefield.iter().any(|row| row.handle == candidate.0)
                    })
                {
                    // This prompt accepts only current land objects. A gone
                    // reference cannot denote any of those live incarnations.
                    return Ok(Some(false));
                }
                let visible = super::choices::prompt(recipient, action.verb);
                // The player's public departure closes their refusal boundary.
                if bare && graph.players.iter().any(|player| {
                    player.id == actor
                        && matches!(
                            player.participation,
                            vizier_magic::SemanticParticipation::Conceded { .. }
                                | vizier_magic::SemanticParticipation::Lost { .. }
                                | vizier_magic::SemanticParticipation::Left { .. }
                        )
                }) {
                    return Ok(Some(visible));
                }
                if visible && bare {
                    if action.verb == ScriptVerb::PayCost {
                        if let Some(offered) =
                            super::payment::ordered_cost_available(recipient, &pack, scenario.ordered_payment)?
                        {
                            return Ok(Some(offered));
                        }
                        if let Some(offered) = super::payment::bare_resolution_cost_available(recipient, &pack)? {
                            return Ok(Some(offered));
                        }
                        if let Some(offered) = super::payment::bare_announcement_cost_available(recipient, &pack)? {
                            return Ok(Some(offered));
                        }
                    }
                    return Ok(Some(true));
                }
                if visible {
                    return match action.verb {
                        ScriptVerb::Target | ScriptVerb::ChoosePlayer => {
                            let decision = view.decision.as_ref().expect("target prompt");
                            let group = match decision.groups.as_slice() {
                                [group] => group,
                                [first, ..] if action.verb == ScriptVerb::Target
                                    && matches!(next,
                                        Some(ScriptStep::Action(step) | ScriptStep::Refused { action: step, .. })
                                            if step.bot == action.bot && step.verb == ScriptVerb::Target) =>
                                {
                                    // Later groups are checked alongside the preceding
                                    // selections by the grouped target replay.
                                    first
                                }
                                _ => return Err(ComplianceError::unsupported(
                                    "refusal without an identifiable target group",
                                )),
                            };
                            if group.division_total.is_some() {
                                return Err(ComplianceError::unsupported(
                                    "refusal for divided targets",
                                ));
                            }
                            if let Some(count) = count {
                                if !group.allow_repeated && group.candidates.len() < count {
                                    return Err(ComplianceError::unsupported(
                                        "target count refusal has fewer legal candidates than requested"
                                    ));
                                }
                                return Ok(Some(
                                    (group.minimum as usize..=group.maximum as usize).contains(&count)
                                ));
                            }
                            let mut remaining = group.candidates.clone();
                            let mut valid = (group.minimum as usize..=group.maximum as usize)
                                .contains(&names.len());
                            for name in &names {
                                confirm_target(recipient, &pack, name)?;
                                if let Some(target) =
                                    select_target(recipient, &pack, Some(name), &remaining)?
                                {
                                    if !group.allow_repeated {
                                        remaining.retain(|candidate| *candidate != target);
                                    }
                                } else {
                                    valid = false;
                                }
                            }
                            Ok(Some(valid))
                        }
                        ScriptVerb::Modes => {
                            if let Some(land_types) = &view.basic_land_type {
                                return Ok(Some(if let Some(count) = count {
                                    count == 1 && !land_types.options.is_empty()
                                } else if let [wanted] = names.as_slice() {
                                    land_types.options.iter().any(|land| {
                                        format!("{land:?}").eq_ignore_ascii_case(wanted)
                                    })
                                } else {
                                    false
                                }));
                            }
                            let Some(mode) = &view.mode else {
                                return Err(ComplianceError::unsupported(
                                    "refusal for a specialized mode prompt",
                                ));
                            };
                            let labels = super::choices::mode_labels(view, &pack);
                            let length = count.unwrap_or(names.len());
                            let mut valid =
                                (mode.minimum as usize..=mode.maximum as usize).contains(&length);
                            let mut selected = Vec::new();
                            for name in &names {
                                let wanted = name.to_ascii_lowercase();
                                if wanted.parse::<u32>().is_err() && labels.len() < mode.modes.len()
                                {
                                    return Err(ComplianceError::unsupported(
                                        "mode refusal needs visible labels",
                                    ));
                                }
                                let id = mode.modes.iter().find(|id| {
                                    wanted.parse().ok() == Some(id.0)
                                        || labels.get(&id.0).is_some_and(|label| {
                                            label.to_ascii_lowercase().contains(&wanted)
                                        })
                                });
                                if let Some(id) = id {
                                    valid &= mode.allow_repetition || !selected.contains(id);
                                    selected.push(*id);
                                } else {
                                    valid = false;
                                }
                            }
                            Ok(Some(valid))
                        }
                        ScriptVerb::Divide => {
                            super::choices::division_answer_offered(recipient, &pack, action).map(Some)
                        }
                        ScriptVerb::Colors => {
                            super::choices::color_answer_offered(recipient, &pack, action).map(Some)
                        }
                        ScriptVerb::Arrange => {
                            super::choices::ordered_arrangement_offered(recipient, &pack, action).map(Some)
                        }
                        ScriptVerb::Choose | ScriptVerb::Search => {
                            super::choices::object_answer_offered(recipient, &pack, action)
                        }
                        ScriptVerb::PayCost | ScriptVerb::Number => {
                            let spec = action.named("X").or_else(|| action.positional().next());
                            let Some(wanted) = spec.and_then(|spec| spec.parse::<i64>().ok())
                            else {
                                return Err(ComplianceError::invalid(
                                    "payment refusal requires a number",
                                ));
                            };
                            if let Some(variable) = &view.variable
                                && let [value] = variable.variables.as_slice()
                            {
                                let wanted = vizier_magic::state::GameInt::new(wanted);
                                return Ok(Some(value.contains(wanted)));
                            }
                            if action.verb == ScriptVerb::PayCost && view.payment.is_some() {
                                return Ok(Some(false));
                            }
                            Err(ComplianceError::unsupported(
                                "numeric refusal does not expose a single range",
                            ))
                        }
                        _ => unreachable!("validated named prompt refusal"),
                    };
                }
                if view.turn.ordinal > start + u64::from(cantrip_script::run::TURNS_TO_WAIT) {
                    return Err(ComplianceError::unsupported(
                        "did not observe the matching refusal boundary",
                    ));
                }
                if bare
                    && (super::choices::prompt(recipient, ScriptVerb::Pass)
                        || matches!(next, Some(ScriptStep::Action(step)) if step.bot == action.bot
                    && super::choices::prompt(recipient, step.verb)))
                {
                    return Ok(Some(false));
                }
                Ok(None)
            })??;
        if let Some(offered) = verdict {
            return conclude_prompt_refusal(action, offered);
        }
        scenario.idle()?;
    }
    Err(ComplianceError::unsupported(
        "did not observe the matching refusal boundary",
    ))
}

fn conclude_prompt_refusal(action: &ActionStep, offered: bool) -> Result<()> {
    if offered {
        return Err(ComplianceError::invalid(format!(
            "prompt or answer was offered: {}",
            action.text
        )));
    }
    Ok(())
}

fn check_offers(
    recipient: &vizier_magic::PlayerView,
    pack: &CardPack,
    actor: PlayerId,
    action: &ActionStep,
) -> Result<bool> {
    let name = action.card.as_deref().expect("validated refusal name");
    if action.zone.is_none() {
        return super::objects::special_offer(recipient, pack, name).map(|offer| offer.is_some());
    }
    let view = recipient.view();
    let sources = super::objects::action_source_handles(recipient, pack, actor, action);
    let target = action
        .named("Target")
        .or_else(|| action.positional().next());
    let color = action.named("Color").and_then(mana_kind);
    for offer in view.actions.iter().filter(|offer| {
        offer.source.is_some_and(|source| sources.contains(&source))
            && match action.verb {
                ScriptVerb::Play => super::land_play_offer(view, pack, offer, action),
                ScriptVerb::Cast => super::cast_kind(action) == Some(offer.kind),
                ScriptVerb::Foretell | ScriptVerb::Suspend => offer.kind == Kind::ActivateAbility,
                ScriptVerb::Activate => matches!(
                    offer.kind,
                    Kind::ActivateManaAbility | Kind::ActivateAbility
                ),
                _ => unreachable!("validated priority refusal"),
            }
            && (action.verb == ScriptVerb::Play
                || super::ability_matches(view, pack, offer, action))
            && color.is_none_or(|color| super::mana_offer_adds(offer, color))
    }) {
        if let Some(wanted) = action.named("X").and_then(|x| x.parse::<u32>().ok()) {
            let wanted = vizier_magic::state::GameInt::new(i64::from(wanted));
            let variable = offer
                .preview
                .as_ref()
                .and_then(|preview| {
                    let [variable] = preview.variables.as_slice() else {
                        return None;
                    };
                    Some(variable)
                })
                .ok_or_else(|| ComplianceError::unsupported("refusal has no offered X range"))?;
            if !variable.contains(wanted) {
                continue;
            }
        }
        if target.is_none() || target_offered(recipient, pack, offer, target)? {
            if action
                .named("Kicked")
                .and_then(super::payment::inline_election_count)
                .is_some_and(|count| count > 0)
            {
                return Err(ComplianceError::unsupported(
                    "refusal of an offered source needs the full optional cost quote",
                ));
            }
            if action.named("Convoke").is_some() {
                return Err(ComplianceError::unsupported(
                    "offered action needs a quote for its named tap payment",
                ));
            }
            return Ok(true);
        }
    }
    Ok(false)
}

fn confirm_target(
    recipient: &vizier_magic::PlayerView,
    pack: &CardPack,
    target: &str,
) -> Result<()> {
    let view = recipient.view();
    let visible = view
        .players
        .iter()
        .map(|player| VisibleTarget::Player(player.id))
        .chain(
            view.battlefield
                .iter()
                .map(|object| VisibleTarget::Handle(object.handle)),
        )
        .chain(
            view.stack
                .iter()
                .map(|object| VisibleTarget::Handle(object.handle)),
        )
        .chain(view.zones.iter().flat_map(|zone| {
            zone.cards
                .iter()
                .map(|object| VisibleTarget::Handle(object.handle))
        }))
        .collect::<Vec<_>>();
    if !super::objects::has_matching_target(recipient, pack, target, &visible)? {
        return Err(ComplianceError::invalid(format!(
            "refusal target {target:?} has no visible match"
        )));
    }
    Ok(())
}

fn target_offered(
    recipient: &vizier_magic::PlayerView,
    pack: &CardPack,
    offer: &ActionOffer,
    target: Option<&str>,
) -> Result<bool> {
    let Some(preview) = &offer.preview else {
        return Err(ComplianceError::unsupported(
            "refusal offer lacks target preview",
        ));
    };
    let mut found = false;
    for group in &preview.targets {
        found |= select_target(recipient, pack, target, &group.candidates)?.is_some();
    }
    Ok(found)
}
