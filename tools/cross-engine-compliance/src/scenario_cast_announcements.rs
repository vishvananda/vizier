//! Finish spell and ability announcements before their remaining decisions.
use super::{
    ActionStep, CardPack, ChoiceCommand, ComplianceError, GameInt, MagicCommand, MagicOutcome,
    MagicView, PlayerId, PlayerView, Result, Scenario, ScriptStep, ScriptVerb, VisibleSelection,
    VisibleTarget, ZoneKind, answer_choice, committed, mode_choice, reply, select_target,
    target_choice,
};

pub(crate) fn post_action(outcome: MagicOutcome) -> Result<()> {
    match outcome {
        MagicOutcome::SuspendedModes(_)
        | MagicOutcome::Suspended(_)
        | MagicOutcome::SuspendedPayment(_)
        | MagicOutcome::SuspendedObjectChoice(_)
        | MagicOutcome::SuspendedObjectGroup(_)
        | MagicOutcome::SuspendedValueChoice(_)
        | MagicOutcome::SuspendedVariables(_)
        | MagicOutcome::SuspendedBasicLandType(_)
        | MagicOutcome::SuspendedTextWord(_)
        | MagicOutcome::SuspendedTapState(_)
        | MagicOutcome::SuspendedReplacement(_)
        | MagicOutcome::SuspendedDamageOrder(_)
        | MagicOutcome::SuspendedManaAbility(_)
        | MagicOutcome::SuspendedDiscardPlacement(_)
        | MagicOutcome::SuspendedProliferate(_)
        | MagicOutcome::SuspendedVenture(_)
        | MagicOutcome::SuspendedComponent(_) => Ok(()),
        outcome => committed(outcome),
    }
}

pub(crate) fn adventure_form(
    scenario: &mut Scenario,
    outcome: MagicOutcome,
    adventure: bool,
) -> Result<MagicOutcome> {
    let MagicOutcome::SuspendedModes(choice) = outcome else {
        return if adventure {
            Err(ComplianceError::unsupported(
                "cast did not expose the Adventure form choice",
            ))
        } else {
            Ok(outcome)
        };
    };
    let forms = [
        vizier_magic::state::ModeId(1),
        vizier_magic::state::ModeId(2),
    ];
    let valid = scenario.read(choice.authority, |view| {
        view.mode
            .as_ref()
            .is_some_and(|mode| mode.minimum == 1 && mode.maximum == 1 && mode.modes == forms)
    })?;
    if !valid {
        return Err(ComplianceError::unsupported(
            "cannot identify visible Adventure casting forms",
        ));
    }
    scenario.clients.answer(
        &mut scenario.engine,
        choice.authority,
        choice.player,
        MagicCommand::ChooseModes {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            modes: vec![forms[usize::from(adventure)]],
        },
    )
}

pub(crate) fn alternative_cost_label(form: &str) -> Option<&'static str> {
    match form.to_ascii_lowercase().as_str() {
        "dash" => Some("Pay dash cost"),
        "evoke" => Some("Pay evoke cost"),
        "freerunning" => Some("Pay freerunning cost"),
        "mutate" => Some("Pay mutate cost"),
        "sneak" => Some("Pay sneak cost"),
        "surge" => Some("Pay surge cost"),
        "warp" => Some("Pay warp cost"),
        "web-slinging" => Some("Pay web-slinging cost"),
        _ => None,
    }
}

pub(crate) fn cast_cost(
    scenario: &mut Scenario,
    actor: PlayerId,
    outcome: MagicOutcome,
    alternative: Option<&str>,
) -> Result<MagicOutcome> {
    let MagicOutcome::SuspendedModes(_) = outcome else {
        return if alternative.is_some() {
            Err(ComplianceError::unsupported(
                "cast did not offer its requested cost",
            ))
        } else {
            Ok(outcome)
        };
    };
    let decision = scenario.read(actor, |view| {
        view.mode
            .as_ref()
            .filter(|mode| mode.prompt == "Choose casting cost")
            .cloned()
    })?;
    let Some(decision) = decision else {
        return if alternative.is_some() {
            Err(ComplianceError::unsupported(
                "cast cost not identified by PlayerView",
            ))
        } else {
            Ok(outcome)
        };
    };
    let wanted = alternative.unwrap_or("Pay mana cost");
    let mode = decision
        .modes
        .iter()
        .find(|mode| {
            decision
                .labels
                .get(&mode.0)
                .is_some_and(|label| label == wanted)
        })
        .or_else(|| match decision.modes.as_slice() {
            [only] if alternative.is_none() => Some(only),
            _ => None,
        })
        .ok_or_else(|| {
            ComplianceError::invalid(format!("casting option {wanted:?} is not offered"))
        })?;
    scenario.clients.answer(
        &mut scenario.engine,
        actor,
        decision.subject,
        MagicCommand::ChooseModes {
            decision_id: decision.id,
            decision_revision: decision.revision,
            modes: vec![*mode],
        },
    )
}

pub(crate) fn cast_casualty(
    scenario: &mut Scenario,
    actor: PlayerId,
    outcome: MagicOutcome,
    next: &[ScriptStep],
) -> Result<(MagicOutcome, usize)> {
    if !matches!(outcome, MagicOutcome::SuspendedModes(_)) {
        return Ok((outcome, 0));
    }
    let planned = scenario
        .clients
        .read(&scenario.engine, actor, |recipient| {
            let view = recipient.view();
            let Some(mode) = view
                .mode
                .as_ref()
                .filter(|mode| mode.prompt == "Choose casualty")
            else {
                return Ok(None);
            };
            let mut extra = 0;
            for step in next {
                match step {
                    ScriptStep::Refused { action, .. }
                        if action.bot as u32 == actor.0 && action.verb == ScriptVerb::Modes =>
                    {
                        if casualty_mode_offered(mode, action) {
                            return Err(ComplianceError::invalid(format!(
                                "casualty mode was offered: {}",
                                action.text
                            )));
                        }
                        extra += 1;
                    }
                    ScriptStep::Action(step)
                        if step.bot as u32 == actor.0 && step.verb == ScriptVerb::Modes =>
                    {
                        let Some((subject, ChoiceCommand::Direct(command))) =
                            mode_choice(view, scenario.engine.card_pack(), step)?
                        else {
                            return Err(ComplianceError::invalid(
                                "scripted casualty mode is unavailable",
                            ));
                        };
                        return Ok(Some((subject, command, extra + 1)));
                    }
                    ScriptStep::Handover(step)
                        if extra == 0 && step.verb == Some(ScriptVerb::Modes) =>
                    {
                        return Ok(None);
                    }
                    _ => break,
                }
            }
            let default = mode
                .modes
                .iter()
                .find(|id| {
                    mode.labels
                        .get(&id.0)
                        .is_some_and(|label| label == "Cast without casualty")
                })
                .ok_or_else(|| {
                    ComplianceError::fault("missing ordinary casualty casting option")
                })?;
            Ok(Some((
                mode.subject,
                MagicCommand::ChooseModes {
                    decision_id: mode.id,
                    decision_revision: mode.revision,
                    modes: vec![*default],
                },
                extra,
            )))
        })??;
    let Some((subject, command, extra)) = planned else {
        return Ok((outcome, 0));
    };
    let outcome = scenario
        .clients
        .answer(&mut scenario.engine, actor, subject, command)?;
    Ok((outcome, extra))
}

pub(crate) const SPLIT_FACE_PROMPT: &str = "Choose a split spell face";

pub(crate) fn named_mode_answer(
    view: &MagicView,
    prompt: &str,
    label: &str,
) -> Option<(PlayerId, MagicCommand)> {
    let mode = view.mode.as_ref().filter(|mode| mode.prompt == prompt)?;
    let id = mode.modes.iter().find(|id| {
        mode.labels
            .get(&id.0)
            .is_some_and(|text| text.eq_ignore_ascii_case(label))
    })?;
    Some((
        mode.subject,
        MagicCommand::ChooseModes {
            decision_id: mode.id,
            decision_revision: mode.revision,
            modes: vec![*id],
        },
    ))
}

pub(crate) fn cast_split_face(
    scenario: &mut Scenario,
    actor: PlayerId,
    outcome: MagicOutcome,
    face: &str,
) -> Result<MagicOutcome> {
    if !matches!(outcome, MagicOutcome::SuspendedModes(_)) {
        post_action(outcome)?;
        return Err(ComplianceError::invalid(
            "cast did not offer a split spell face",
        ));
    }
    let (subject, answer) = scenario
        .read(actor, |view| {
            named_mode_answer(view, SPLIT_FACE_PROMPT, face)
        })?
        .ok_or_else(|| ComplianceError::invalid(format!("casting face {face:?} is not offered")))?;
    scenario
        .clients
        .answer(&mut scenario.engine, actor, subject, answer)
}

fn casualty_mode_offered(mode: &vizier_magic::VisibleModeDecision, step: &ActionStep) -> bool {
    if let Some(count) = step
        .named("Count")
        .and_then(|count| count.parse::<u32>().ok())
    {
        return count == 1;
    }
    let mut names = step.positional();
    let Some(name) = names.next() else {
        return !step.text.contains('(');
    };
    names.next().is_none()
        && mode.modes.iter().any(|id| {
            name.parse::<u32>().ok() == Some(id.0)
                || mode
                    .labels
                    .get(&id.0)
                    .is_some_and(|label| label.to_lowercase().contains(&name.to_lowercase()))
        })
}

pub(crate) fn answer_announcement_mode(
    scenario: &mut Scenario,
    authority: PlayerId,
    step: &ActionStep,
) -> Result<MagicOutcome> {
    let choice = scenario
        .clients
        .read(&scenario.engine, authority, |view| {
            mode_choice(view.view(), scenario.engine.card_pack(), step)
        })??
        .ok_or_else(|| ComplianceError::unsupported("named announcement mode was not offered"))?;
    answer_choice(
        &mut scenario.clients,
        &mut scenario.engine,
        authority,
        choice,
    )
}

pub(crate) fn parse_mana_bundle(colors: &str) -> Option<Vec<vizier_magic::state::ManaKind>> {
    let mut result = colors
        .split(',')
        .map(|color| crate::mana_kind(color.trim()))
        .collect::<Option<Vec<_>>>()?;
    result.sort_unstable();
    Some(result)
}

fn mana_bundle_from_label(label: &str) -> Option<Vec<vizier_magic::state::ManaKind>> {
    let mut bundle = Vec::new();
    for part in label.strip_prefix("Add ")?.split(" + ") {
        if let Some((count, symbol)) = part.split_once(" × ") {
            let count = count.parse::<usize>().ok()?;
            if count > 1000 {
                return None;
            }
            bundle.extend(std::iter::repeat_n(crate::mana_symbol(symbol)?, count));
        } else {
            let mut symbols = part;
            while !symbols.is_empty() {
                let end = symbols.find('}')? + 1;
                bundle.push(crate::mana_symbol(&symbols[..end])?);
                symbols = &symbols[end..];
            }
        }
    }
    bundle.sort_unstable();
    Some(bundle)
}

pub(crate) fn choose_mana_bundle(
    scenario: &mut Scenario,
    actor: PlayerId,
    outcome: MagicOutcome,
    colors: &str,
) -> Result<MagicOutcome> {
    if !matches!(outcome, MagicOutcome::SuspendedModes(_)) {
        post_action(outcome)?;
        return Err(ComplianceError::unsupported(
            "colored mana split has no mode decision",
        ));
    }
    let wanted =
        parse_mana_bundle(colors).ok_or_else(|| ComplianceError::invalid("invalid mana colors"))?;
    let choice = scenario.read_recipient(actor, |recipient| {
        let Some(mode) = recipient.view().mode.as_ref() else {
            return Err(ComplianceError::unsupported(
                "colored mana split has no visible modes",
            ));
        };
        let Some(pending) = recipient.recipient().graph().pending_modes.as_ref() else {
            return Err(ComplianceError::fault("mode lacks a recipient binding"));
        };
        if !matches!(
            pending.subject,
            vizier_magic::SemanticPendingSubject::ActivatedAbility { .. }
        ) || mode.minimum != 1
            || mode.maximum != 1
        {
            return Err(ComplianceError::unsupported(
                "colored mana split is not an activation mode",
            ));
        }
        let matches = mode
            .modes
            .iter()
            .copied()
            .filter(|offered| {
                mode.labels
                    .get(&offered.0)
                    .and_then(|label| mana_bundle_from_label(label))
                    .is_some_and(|offered| offered == wanted)
            })
            .collect::<Vec<_>>();
        let [selected] = matches.as_slice() else {
            return Err(ComplianceError::invalid(
                "the exact colored mana split was not offered",
            ));
        };
        Ok((
            mode.subject,
            ChoiceCommand::Direct(MagicCommand::ChooseModes {
                decision_id: mode.id,
                decision_revision: mode.revision,
                modes: vec![*selected],
            }),
        ))
    })??;
    answer_choice(&mut scenario.clients, &mut scenario.engine, actor, choice)
}

#[derive(Clone, Copy)]
enum FixedActivationCost {
    TapAttachment(vizier_core::ObjectId),
    DiscardLastDrawn,
}

pub(crate) struct ActivationCostCheck {
    cost: FixedActivationCost,
    selections: crate::objects::FixedSelections,
    before: usize,
}

impl ActivationCostCheck {
    pub(crate) fn confirm(self, scenario: &Scenario) -> Result<Option<usize>> {
        use vizier_magic::state::{DiscardCause, MagicEventKind, VisibilityScope, ZoneMoveReason};

        let mut paid = Vec::new();
        for event in scenario.engine.batches()[self.before..]
            .iter()
            .flat_map(|batch| &batch.events)
        {
            if event.visibility != VisibilityScope::Public {
                continue;
            }
            match (self.cost, &event.kind) {
                (
                    FixedActivationCost::TapAttachment(attachment),
                    MagicEventKind::PermanentChanged {
                        object,
                        before,
                        after,
                        ..
                    },
                ) if *object == attachment && !before.tapped && after.tapped => {
                    paid.push(*object);
                }
                (FixedActivationCost::DiscardLastDrawn, MagicEventKind::ZoneChanged(zone)) => {
                    paid.extend(
                        zone.transitions
                            .iter()
                            .filter(|moved| {
                                moved.reason == ZoneMoveReason::Discard(DiscardCause::Cost)
                            })
                            .map(|moved| moved.old_object),
                    );
                }
                _ => {}
            }
        }
        if paid.len() != 1 {
            return Ok(None);
        }
        self.selections.verify(paid).map(Some)
    }
}

pub(crate) fn prepare_fixed_activation(
    scenario: &mut Scenario,
    actor: PlayerId,
    offer: &vizier_magic::ActionOffer,
    steps: &[ScriptStep],
) -> Result<Option<ActivationCostCheck>> {
    use vizier_content_magic::AdditionalCostDefinition;
    use vizier_magic::{
        AnalysisHandle, SemanticObjectReference, VisiblePermanentDefinition,
        state::{RelationEndpoint, RelationKind},
    };

    if offer.kind != vizier_magic::VisibleActionKind::ActivateAbility
        || !matches!(steps.first(), Some(ScriptStep::Action(action) | ScriptStep::Refused { action, .. })
            if action.verb == ScriptVerb::Choose && action.bot as u32 == actor.0)
    {
        return Ok(None);
    }
    let pack = scenario.engine.card_pack().clone();
    let cost = scenario.read_recipient(actor, |recipient| {
        let source = offer.source?;
        let row = recipient
            .view()
            .battlefield
            .iter()
            .find(|row| row.handle == source)?;
        let VisiblePermanentDefinition::Card(card) = row.definition else {
            return None;
        };
        let ability = pack
            .abilities(card)
            .into_iter()
            .find(|ability| Some(ability.ordinal) == offer.ability_ordinal)?;
        match ability.additional_costs.as_slice() {
            [AdditionalCostDefinition::DiscardLastCardDrawnThisTurn] => {
                Some((ZoneKind::Hand, None))
            }
            [AdditionalCostDefinition::TapAttachedPermanent] => {
                let from = RelationEndpoint::Object(SemanticObjectReference::Present(
                    AnalysisHandle(source),
                ));
                let link = recipient
                    .recipient()
                    .graph()
                    .relations
                    .iter()
                    .find(|link| link.kind == RelationKind::Attachment && link.from == from)?;
                let RelationEndpoint::Object(SemanticObjectReference::Present(target)) = link.to
                else {
                    return None;
                };
                let target = recipient
                    .view()
                    .battlefield
                    .iter()
                    .find(|row| row.handle == target.0 && !row.tapped)?;
                Some((ZoneKind::Battlefield, Some(target.handle)))
            }
            _ => None,
        }
    })?;
    let Some((zone, target)) = cost else {
        return Ok(None);
    };
    let Some(selections) = crate::objects::fixed_selections(scenario, actor, zone, steps)? else {
        return Ok(None);
    };
    let cost = match target {
        Some(target) => FixedActivationCost::TapAttachment(scenario.bind(actor, target)?),
        None => FixedActivationCost::DiscardLastDrawn,
    };
    Ok(Some(ActivationCostCheck {
        cost,
        selections,
        before: scenario.engine.batches().len(),
    }))
}

fn stack_target_cost(recipient: &PlayerView, pack: &CardPack, name: &str) -> Result<Option<i64>> {
    use vizier_content_magic::TargetPredicate;
    use vizier_magic::{SemanticPendingSubject, VisiblePermanentDefinition};

    let graph = recipient.recipient().graph();
    let view = recipient.view();
    let Some(SemanticPendingSubject::ActivatedAbility {
        source,
        ability_ordinal,
    }) = graph
        .pending_variables
        .as_ref()
        .map(|pending| pending.subject)
    else {
        return Ok(None);
    };
    let Some(VisiblePermanentDefinition::Card(card)) = view
        .battlefield
        .iter()
        .find(|row| row.handle == source.0)
        .map(|row| row.definition)
    else {
        return Ok(None);
    };
    let Some(ability) = pack
        .abilities(card)
        .into_iter()
        .find(|ab| ab.ordinal == ability_ordinal)
    else {
        return Ok(None);
    };
    let [group] = ability.targets.as_slice() else {
        return Ok(None);
    };
    if group.predicate != TargetPredicate::SpellWithSingleTargetAtChosenXHalfManaValue {
        return Ok(None);
    }

    let candidates = view
        .stack
        .iter()
        .filter(|item| {
            item.object_kind == Some(vizier_magic::VisibleStackObjectKind::Spell)
                && item.targets.len() == 1
        })
        .map(|item| VisibleTarget::Handle(item.handle))
        .collect::<Vec<_>>();
    let Some(VisibleTarget::Handle(handle)) =
        select_target(recipient, pack, Some(name), &candidates)?
    else {
        return Err(ComplianceError::invalid(
            "the named spell does not have exactly one target",
        ));
    };
    let item = view
        .stack
        .iter()
        .find(|item| item.handle == handle)
        .expect("visible stack target");
    let value = if item.face_down {
        Some(0)
    } else {
        graph
            .stack
            .iter()
            .find(|row| row.object.0 == handle)
            .and_then(|row| {
                let card = row.spell.as_ref()?.representation.known()?;
                let variables: std::collections::BTreeMap<_, _> = item
                    .variables
                    .iter()
                    .map(|var| (var.id, var.value))
                    .collect();
                if let Some(copy) = &card.copy {
                    let x = variables
                        .get(&vizier_magic::state::VariableId(0))
                        .copied()
                        .unwrap_or(GameInt::ZERO);
                    copy.copiable.mana_cost.map_or(Some(0), |cost| {
                        pack.catalog().cost_mana_value(cost, x.get())
                    })
                } else {
                    pack.mana_value(card.face.face, &variables)
                        .map(GameInt::get)
                }
            })
    };
    value
        .and_then(|value| value.checked_mul(2))
        .map(Some)
        .ok_or_else(|| {
            ComplianceError::unsupported("PlayerView cannot determine the named spell's mana value")
        })
}

pub(crate) fn complete_announcement(
    scenario: &mut Scenario,
    mut outcome: MagicOutcome,
    target: Option<&str>,
    x: Option<&str>,
) -> Result<()> {
    if let MagicOutcome::SuspendedVariables(decision) = outcome {
        let fixed_x = match decision.variables.as_slice() {
            [variable] if variable.minimum == variable.maximum => Some(variable.minimum.get()),
            _ => None,
        };
        let value = match (x, target, fixed_x) {
            (Some(value), _, _) => i64::from(
                value
                    .parse::<u32>()
                    .map_err(|_| ComplianceError::invalid("invalid X"))?,
            ),
            (None, _, Some(value)) => value,
            (None, Some(name), None) => {
                let pack = scenario.engine.card_pack().clone();
                scenario
                    .read_recipient(decision.authority, |recipient| {
                        stack_target_cost(recipient, &pack, name)
                    })??
                    .unwrap_or(0)
            }
            (None, None, None) => 0,
        };
        let command = decision
            .choose_x(GameInt::new(value))
            .ok_or_else(|| ComplianceError::invalid(format!("X={value} not offered")))?;
        outcome = scenario.clients.answer(
            &mut scenario.engine,
            decision.authority,
            decision.player,
            command,
        )?;
    } else if x.is_some() {
        return Err(ComplianceError::unsupported(
            "announcement has no supported X decision",
        ));
    }
    if let Some(name) = target {
        let MagicOutcome::Suspended(decision) = outcome else {
            return Err(ComplianceError::unsupported(
                "announcement did not expose the named target decision",
            ));
        };
        let authority = decision.authority;
        let choice = scenario
            .clients
            .read(&scenario.engine, authority, |view| {
                target_choice(view, scenario.engine.card_pack(), &[name])
            })??
            .ok_or_else(|| ComplianceError::fault("missing PlayerView target decision"))?;
        return reply(scenario, authority, choice);
    }
    if let MagicOutcome::Suspended(decision) = &outcome {
        let choice = scenario.read(decision.authority, |view| {
            let pending = view.decision.as_ref()?;
            let [group] = pending.groups.as_slice() else {
                return None;
            };
            (group.maximum == 0 && group.division_total == Some(0)).then(|| {
                (
                    pending.subject,
                    ChoiceCommand::Targets {
                        id: pending.id,
                        revision: pending.revision,
                        groups: vec![VisibleSelection {
                            group: group.id,
                            targets: Vec::new(),
                            divisions: Vec::new(),
                        }],
                    },
                )
            })
        })?;
        if let Some(choice) = choice {
            return reply(scenario, decision.authority, choice);
        }
    }
    post_action(outcome)
}
