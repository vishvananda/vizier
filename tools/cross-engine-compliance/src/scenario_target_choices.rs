//! Bind named targets and divisions to the announced target groups.
use super::{
    ActionStep, CardPack, Choice, ChoiceCommand, ComplianceError, MagicOutcome, PlayerId,
    PlayerView, Result, Scenario, ScriptStep, ScriptVerb, TargetGroupRequest, VisibleSelection,
    VisibleTarget, answer_choice, reply, select_target, sequences,
};

pub(crate) fn try_target_groups(
    scenario: &mut Scenario,
    actor: PlayerId,
    first: &ActionStep,
    subsequent: &[ScriptStep],
) -> Result<Option<usize>> {
    let choice = scenario
        .clients
        .read(&scenario.engine, actor, |recipient| {
            let view = recipient.view();
            let Some(decision) = &view.decision else {
                return Ok(None);
            };
            if decision.groups.len() < 2 {
                return Ok(None);
            }
            let pack = scenario.engine.card_pack();
            let mut remaining = subsequent.iter().peekable();
            let mut consumed = 0;
            let mut groups = Vec::with_capacity(decision.groups.len());
            for (index, group) in decision.groups.iter().enumerate() {
                let verb = if group.division_total.is_some() {
                    ScriptVerb::Divide
                } else {
                    ScriptVerb::Target
                };
                let step = if index == 0 {
                    if first.verb != verb {
                        return Ok(None);
                    }
                    Some(first)
                } else {
                    loop {
                        match remaining.peek().copied() {
                            Some(ScriptStep::Refused { action, .. })
                                if action.bot == first.bot && action.verb == verb =>
                            {
                                remaining.next();
                                consumed += 1;
                                if group_answer_offered(recipient, pack, group, action)? {
                                    return Err(ComplianceError::invalid(format!(
                                        "target or division was offered: {}",
                                        action.text
                                    )));
                                }
                            }
                            Some(ScriptStep::Action(step))
                                if step.bot == first.bot && step.verb == verb =>
                            {
                                remaining.next();
                                consumed += 1;
                                break Some(step);
                            }
                            Some(ScriptStep::Handover(handover))
                                if handover.verb == Some(verb)
                                    && (handover.bot == 0 || handover.bot == first.bot) =>
                            {
                                return Err(ComplianceError::unsupported(
                                    "cannot stop at a partial target selection",
                                ));
                            }
                            _ if group.division_total.is_none() && group.minimum == 0 => {
                                break None;
                            }
                            _ => {
                                return Err(ComplianceError::unsupported(
                                    "script does not name each required target group in order",
                                ));
                            }
                        }
                    }
                };
                groups.push(if let Some(step) = step {
                    group_answer(recipient, pack, group, step)?
                } else {
                    // Cantrip's default for an unanswered target slot uses its minimum.
                    VisibleSelection {
                        group: group.id,
                        targets: Vec::new(),
                        divisions: Vec::new(),
                    }
                });
            }
            Ok(Some((
                decision.subject,
                ChoiceCommand::Targets {
                    id: decision.id,
                    revision: decision.revision,
                    groups,
                },
                consumed,
            )))
        })??;
    let Some((subject, command, extra)) = choice else {
        return Ok(None);
    };
    reply(scenario, actor, (subject, command))?;
    Ok(Some(extra))
}

pub(crate) fn division_answer_offered(
    recipient: &PlayerView,
    pack: &CardPack,
    step: &ActionStep,
) -> Result<bool> {
    let decision = recipient.view().decision.as_ref().ok_or_else(|| {
        ComplianceError::unsupported("PlayerView does not offer a divided target")
    })?;
    let mut groups = decision
        .groups
        .iter()
        .filter(|group| group.division_total.is_some());
    let group = groups
        .next()
        .filter(|_| groups.next().is_none())
        .ok_or_else(|| {
            ComplianceError::unsupported("cannot identify which target group to divide")
        })?;
    group_answer_offered(recipient, pack, group, step)
}

pub(super) fn divided_targets(
    recipient: &PlayerView,
    pack: &CardPack,
    step: &ActionStep,
) -> Result<Option<Choice>> {
    let view = recipient.view();
    let Some(decision) = &view.decision else {
        return Ok(None);
    };
    let [group] = decision.groups.as_slice() else {
        return Err(ComplianceError::unsupported(
            "division requires one target group",
        ));
    };
    if group.division_total.is_none() {
        return Err(ComplianceError::unsupported(
            "PlayerView does not offer a divided target",
        ));
    }
    Ok(Some((
        decision.subject,
        ChoiceCommand::Targets {
            id: decision.id,
            revision: decision.revision,
            groups: vec![group_answer(recipient, pack, group, step)?],
        },
    )))
}

pub(super) fn group_answer_offered(
    recipient: &PlayerView,
    pack: &CardPack,
    group: &TargetGroupRequest,
    step: &ActionStep,
) -> Result<bool> {
    if step.arguments.is_empty() && !step.text.contains('(') {
        return Ok(true);
    }
    if step.arguments.iter().any(|argument| argument.key.is_some()) {
        return Err(ComplianceError::unsupported(
            "target group requires named targets",
        ));
    }
    match group_answer(recipient, pack, group, step) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == vizier_compliance::ComplianceErrorKind::Invalid => Ok(false),
        Err(error) => Err(error),
    }
}

fn group_answer(
    recipient: &PlayerView,
    pack: &CardPack,
    group: &TargetGroupRequest,
    step: &ActionStep,
) -> Result<VisibleSelection> {
    let mut divisions = Vec::new();
    let names = if let Some(total) = group.division_total {
        let mut names = Vec::new();
        let mut sum = 0_i64;
        for piece in step.positional() {
            let (name, value) = piece
                .rsplit_once(':')
                .ok_or_else(|| ComplianceError::invalid("division requires a target and amount"))?;
            let value = value
                .trim()
                .parse::<i64>()
                .ok()
                .filter(|&amount| amount > 0)
                .ok_or_else(|| ComplianceError::invalid("division requires a positive amount"))?;
            sum = sum
                .checked_add(value)
                .ok_or_else(|| ComplianceError::invalid("division total overflow"))?;
            names.push(name.trim());
            divisions.push(value);
        }
        if !names.is_empty() && total != sum {
            return Err(ComplianceError::invalid(format!(
                "division total {sum} differs from {total}"
            )));
        }
        names
    } else {
        step.positional().collect()
    };
    let targets = select_group(recipient, pack, group, &names)?;
    Ok(VisibleSelection {
        group: group.id,
        targets,
        divisions,
    })
}

pub(super) fn target_choice(
    recipient: &PlayerView,
    pack: &vizier_magic::CardPack,
    names: &[&str],
) -> Result<Option<Choice>> {
    let view = recipient.view();
    let Some(decision) = view
        .decision
        .as_ref()
        .filter(|choice| choice.authority == view.viewer)
    else {
        return Ok(None);
    };
    let [group] = decision.groups.as_slice() else {
        return Err(ComplianceError::unsupported(
            "choice with multiple target groups",
        ));
    };
    if group.division_total.is_some() {
        return Err(ComplianceError::unsupported("divided target choice"));
    }
    let selected = select_group(recipient, pack, group, names)?;
    Ok(Some(target_answer(decision, group, selected)))
}

pub(super) fn select_group(
    recipient: &PlayerView,
    pack: &CardPack,
    group: &TargetGroupRequest,
    names: &[&str],
) -> Result<Vec<VisibleTarget>> {
    if !(group.minimum as usize..=group.maximum as usize).contains(&names.len()) {
        return Err(ComplianceError::invalid(
            "script names the wrong number of targets",
        ));
    }
    let mut selected = Vec::new();
    for name in names {
        let offered = group
            .candidates
            .iter()
            .copied()
            .filter(|target| group.allow_repeated || !selected.contains(target))
            .collect::<Vec<_>>();
        let target = select_target(recipient, pack, Some(name), &offered)?.ok_or_else(|| {
            ComplianceError::invalid(format!("target {name:?} not offered in the decision"))
        })?;
        selected.push(target);
    }
    Ok(selected)
}

pub(super) fn keep_copy_targets(recipient: &PlayerView, pack: &CardPack) -> Option<Choice> {
    use vizier_rules::{ActionKind, Capability};
    let decision = recipient.view().decision.as_ref()?;
    if decision.groups.is_empty()
        || decision
            .groups
            .iter()
            .any(|group| group.minimum != 0 || group.division_total.is_some())
    {
        return None;
    }
    let graph = recipient.recipient().graph();
    let pending = graph.pending_targets.as_ref()?;
    let ability = sequences::resolving_trigger_ability(recipient, Some(pending.subject))?;
    let program = pack
        .catalog()
        .program(pack.catalog().ability(ability)?.programs.resolution?)?;
    if !program
        .required_capabilities
        .contains(&Capability::CoreAction(ActionKind::CopyStackObject))
    {
        return None;
    }
    // For a copy, an empty replacement selection preserves each copied
    // target, including one that is no longer legal. It does not pick a new one.
    Some((
        decision.subject,
        ChoiceCommand::Targets {
            id: decision.id,
            revision: decision.revision,
            groups: decision
                .groups
                .iter()
                .map(|group| VisibleSelection {
                    group: group.id,
                    targets: Vec::new(),
                    divisions: Vec::new(),
                })
                .collect(),
        },
    ))
}

pub(super) fn target_answer(
    decision: &vizier_magic::VisibleTargetDecision,
    group: &TargetGroupRequest,
    selected: Vec<VisibleTarget>,
) -> Choice {
    (
        decision.subject,
        ChoiceCommand::Targets {
            id: decision.id,
            revision: decision.revision,
            groups: vec![VisibleSelection {
                group: group.id,
                targets: selected,
                divisions: Vec::new(),
            }],
        },
    )
}

pub(crate) fn answer_named_target(
    clients: &mut vizier_compliance::PlayerViewSession,
    engine: &mut vizier_magic::MagicEngine,
    actor: PlayerId,
    name: &str,
) -> Result<Option<MagicOutcome>> {
    let choice = match clients.read(engine, actor, |view| {
        target_choice(view, engine.card_pack(), &[name])
    })? {
        Ok(choice) => choice,
        Err(error) if error.kind() == vizier_compliance::ComplianceErrorKind::Invalid => None,
        Err(error) => return Err(error),
    };
    choice
        .map(|choice| answer_choice(clients, engine, actor, choice))
        .transpose()
}
