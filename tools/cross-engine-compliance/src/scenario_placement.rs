//! Replay Cantrip's ordered partitions through Vizier's library choices.
use cantrip_script::parse::{ActionStep, ScriptArgument};
use vizier_compliance::ComplianceError;
use vizier_core::PlayerId;
use vizier_magic::{CardPack, ObjectGroupChoiceKind, PlayerView};

use super::{Choice, ChoiceCommand, Result, Scenario, choose_object, reply};

fn staged_placement(
    recipient: &PlayerView,
    pack: &CardPack,
    step: &ActionStep,
    candidates: &[u64],
    inspected: &[vizier_magic::SemanticInspectedCard],
) -> Result<(Vec<u64>, Vec<u64>)> {
    let mut destinations = step.raw_arguments.split('|');
    let top = destinations.next().unwrap_or_default();
    let other = destinations.next().unwrap_or_default();
    if destinations.next().is_some() || top.trim().eq_ignore_ascii_case("shuffle") {
        return Err(ComplianceError::unsupported(
            "arrangement needs a different placement model",
        ));
    }
    let mut remaining = candidates.to_vec();
    let mut select = |names| {
        let mut handles = Vec::new();
        for arg in ScriptArgument::split(names) {
            let scope = if super::ObjectSpec::parse(&arg.value).copy.is_some() {
                candidates
            } else {
                remaining.as_slice()
            };
            let handle = choose_object(recipient, pack, scope, inspected, &arg.value)?;
            if !remaining.contains(&handle) {
                return Err(ComplianceError::invalid(
                    "arrangement names the same card twice",
                ));
            }
            handles.push(handle);
            remaining.retain(|candidate| *candidate != handle);
        }
        Ok(handles)
    };
    let top = select(top)?;
    let moved = select(other)?;
    if !remaining.is_empty() {
        return Err(ComplianceError::unsupported(
            "arrangement names a different set of inspected cards",
        ));
    }
    Ok((top, moved))
}

const SCRY_BOTTOM: &str = "Choose the next card to put on the bottom";
const SURVEIL_GRAVEYARD: &str = "Choose the next card to put into the graveyard";
const ORDER_TOP: &str = "Choose the next card to put on top";
const MANIFEST: &str = "Choose a card to manifest";

pub(crate) fn ordered_arrangement_offered(
    recipient: &PlayerView,
    pack: &CardPack,
    step: &ActionStep,
) -> Result<bool> {
    let view = recipient.view();
    let graph = recipient.recipient().graph();
    let Some((choice, pending)) = view
        .object_choice
        .as_ref()
        .zip(graph.pending_object_choice.as_ref())
        .filter(|(choice, pending)| {
            choice.prompt == ORDER_TOP
                && pending.chosen.is_empty()
                && !pending.ordered_inspection.is_empty()
                && pending.ordered_inspection.len() == choice.candidates.len()
                && pending
                    .ordered_inspection
                    .iter()
                    .all(|card| choice.candidates.contains(&card.0))
        })
    else {
        return Err(ComplianceError::unsupported(
            "refusal needs an observable top-only arrangement",
        ));
    };
    if step.raw_arguments.contains('|') || step.positional().count() != choice.candidates.len() {
        return Ok(false);
    }
    match staged_placement(
        recipient,
        pack,
        step,
        &choice.candidates,
        &pending.inspected,
    ) {
        Ok((_, moved)) => Ok(moved.is_empty()),
        Err(error) if error.kind() == vizier_compliance::ComplianceErrorKind::Invalid => Ok(false),
        Err(error) => Err(error),
    }
}

fn try_sequential_placement(
    scenario: &mut Scenario,
    actor: PlayerId,
    step: &ActionStep,
) -> Result<bool> {
    use vizier_magic::SemanticPendingSubject;
    let plan = scenario
        .clients
        .read(&scenario.engine, actor, |recipient| {
            let view = recipient.view();
            let graph = recipient.recipient().graph();
            let Some(pending) = graph.pending_object_choice.as_ref() else {
                return Ok(None);
            };
            let Some(choice) = view.object_choice.as_ref().filter(|d| {
                matches!(
                    d.prompt.as_str(),
                    SCRY_BOTTOM | SURVEIL_GRAVEYARD | ORDER_TOP | MANIFEST
                )
            }) else {
                return Ok(None);
            };
            let source = match pending.subject {
                SemanticPendingSubject::ResolutionSpell(source)
                | SemanticPendingSubject::ResolutionAbility(source) => source.0,
                _ => {
                    return Err(ComplianceError::unsupported(
                        "library placement has no visible resolution source",
                    ));
                }
            };
            let candidates = if choice.prompt == ORDER_TOP
                && pending.ordered_inspection.is_empty()
                && choice.subject == view.viewer
                && graph.recipient_hand.len() == choice.candidates.len()
                && graph
                    .recipient_hand
                    .iter()
                    .all(|card| choice.candidates.contains(&card.handle.0))
            {
                // Ordering an entire hand is a succession of visible card
                // picks, with no library inspection at this boundary.
                choice.candidates.clone()
            } else {
                pending
                    .ordered_inspection
                    .iter()
                    .map(|card| card.0)
                    .collect()
            };
            let partitions = matches!(choice.prompt.as_str(), SCRY_BOTTOM | SURVEIL_GRAVEYARD);
            if candidates.is_empty()
                || !pending.chosen.is_empty()
                || choice.candidates.len() != candidates.len() + usize::from(partitions)
                || (partitions && !choice.candidates.contains(&source))
                || !candidates
                    .iter()
                    .all(|card| choice.candidates.contains(card))
            {
                return Ok(None);
            }
            let (top, away) = staged_placement(
                recipient,
                scenario.engine.card_pack(),
                step,
                &candidates,
                &pending.inspected,
            )?;
            if choice.prompt == MANIFEST && (top.len() != 1 || away.len() > 1) {
                return Err(ComplianceError::invalid(
                    "choose exactly one card to manifest",
                ));
            }
            if choice.prompt == ORDER_TOP && !away.is_empty() {
                return Err(ComplianceError::unsupported(
                    "order-only choice does not offer a second destination",
                ));
            }
            Ok(Some((
                pending.subject,
                source,
                choice.prompt.clone(),
                top,
                away,
            )))
        })??;
    let Some((subject, source, placement_prompt, top, mut away)) = plan else {
        return Ok(false);
    };
    if placement_prompt == MANIFEST {
        let selected = top[0];
        let answer = scenario
            .read_recipient(actor, |recipient| {
                let choice = recipient.view().object_choice.as_ref()?;
                (choice.prompt == MANIFEST && choice.candidates.contains(&selected)).then_some((
                    choice.subject,
                    ChoiceCommand::Object {
                        id: choice.id,
                        revision: choice.revision,
                        handle: selected,
                    },
                ))
            })?
            .ok_or_else(|| ComplianceError::fault("manifest selection changed before answering"))?;
        reply(scenario, actor, answer)?;
        return Ok(true);
    }
    // Scry applies its bottom choices in region order, bottommost first.
    // Cantrip lists every destination from its topmost card.
    if placement_prompt == SCRY_BOTTOM {
        away.reverse();
    }
    let mut away_choices = away
        .into_iter()
        .chain((placement_prompt != ORDER_TOP && !top.is_empty()).then_some(source));
    let mut top_choices = top.iter().copied();
    for _ in 0..=top.len() + away_choices.size_hint().0 {
        let choice = scenario
            .clients
            .read(&scenario.engine, actor, |recipient| {
                let view = recipient.view();
                let pending = recipient.recipient().graph().pending_object_choice.as_ref();
                view.object_choice
                    .as_ref()
                    .filter(|choice| {
                        pending.is_some_and(|pending| pending.subject == subject)
                            && (choice.prompt == placement_prompt || choice.prompt == ORDER_TOP)
                    })
                    .cloned()
            })?;
        let Some(choice) = choice else {
            // A sole remaining card on top is already in the only legal order.
            if away_choices.next().is_none() && top_choices.count() <= 1 {
                return Ok(true);
            }
            return Err(ComplianceError::unsupported(
                "library placement ended before its declared arrangement",
            ));
        };
        let selected = if choice.prompt == ORDER_TOP {
            top_choices.next()
        } else {
            away_choices.next()
        }
        .filter(|selected| choice.candidates.contains(selected))
        .ok_or_else(|| {
            ComplianceError::unsupported("library placement did not offer the next arranged card")
        })?;
        reply(
            scenario,
            actor,
            (
                choice.subject,
                ChoiceCommand::Object {
                    id: choice.id,
                    revision: choice.revision,
                    handle: selected,
                },
            ),
        )?;
    }
    Err(ComplianceError::unsupported(
        "library placement did not finish within its inspected cards",
    ))
}

/// Cantrip's default leaves inspected cards where they were, in top-down order.
pub(super) fn default_library_partition(recipient: &PlayerView) -> Option<Choice> {
    let group = recipient.view().object_group.as_ref()?;
    let graph = recipient.recipient().graph();
    let pending = graph.pending_object_group.as_ref()?;
    if group.kind != ObjectGroupChoiceKind::LibrarySelection
        || !group.ordered
        || group.maximum as usize != group.candidates.len()
    {
        return None;
    }
    let mut known = group
        .candidates
        .iter()
        .map(|handle| {
            graph
                .visible_library
                .iter()
                .find(|card| card.handle.0 == *handle)
        })
        .collect::<Option<Vec<_>>>()?;
    known.sort_by_key(|card| card.depth);
    let owner = known.first()?.owner;
    if !known
        .iter()
        .enumerate()
        .all(|(depth, card)| card.owner == owner && card.depth as usize == depth)
    {
        return None;
    }
    let handles = if group.minimum == 0 {
        Vec::new()
    } else if group.minimum == group.maximum
        && pending.prior.last().is_some_and(|prior| {
            prior.kind == ObjectGroupChoiceKind::LibrarySelection
                && prior.ordered
                && prior.minimum == 0
                && prior.selected.is_empty()
        })
    {
        known.iter().map(|card| card.handle.0).collect()
    } else {
        return None;
    };
    Some((
        group.subject,
        ChoiceCommand::ObjectGroup {
            id: group.id,
            revision: group.revision,
            handles,
        },
    ))
}

pub(crate) fn try_arrange(
    scenario: &mut Scenario,
    actor: PlayerId,
    step: &ActionStep,
) -> Result<bool> {
    if try_sequential_placement(scenario, actor, step)? {
        return Ok(true);
    }
    let arrangement = scenario
        .clients
        .read(&scenario.engine, actor, |recipient| {
            let view = recipient.view();
            let graph = recipient.recipient().graph();
            let Some(group) = &view.object_group else {
                return Ok(None);
            };
            let Some(pending) = graph.pending_object_group.as_ref().filter(|pending| {
                pending.kind == ObjectGroupChoiceKind::LibrarySelection
                    && pending.ordered
                    && pending.minimum == 0
            }) else {
                return Err(ComplianceError::unsupported(format!(
                    "arrangement requires an ordered library selection (offered {:?}, ordered {})",
                    group.kind, group.ordered,
                )));
            };
            let inspected = graph
                .visible_library
                .iter()
                .filter(|card| group.candidates.contains(&card.handle.0))
                .map(|card| vizier_magic::SemanticInspectedCard {
                    handle: card.handle,
                    definition: card.definition,
                    owner: card.owner,
                    depth: Some(card.depth),
                    perpetual: card.perpetual.clone(),
                })
                .chain(pending.inspected.iter().cloned())
                .collect::<Vec<_>>();
            if !group
                .candidates
                .iter()
                .all(|candidate| inspected.iter().any(|card| card.handle.0 == *candidate))
            {
                return Err(ComplianceError::unsupported(
                    "library selection has undisclosed cards",
                ));
            }
            let (top, moved) = staged_placement(
                recipient,
                scenario.engine.card_pack(),
                step,
                &group.candidates,
                &inspected,
            )?;
            let subject = group.subject;
            let first = ChoiceCommand::ObjectGroup {
                id: group.id,
                revision: group.revision,
                handles: moved,
            };
            Ok(Some((subject, first, pending.subject, top)))
        })??;
    let Some((subject, first, source, top)) = arrangement else {
        return Ok(false);
    };
    reply(scenario, actor, (subject, first))?;
    if top.len() > 1 {
        let second = scenario
            .clients
            .read(&scenario.engine, actor, |recipient| {
                let group = recipient.view().object_group.as_ref()?;
                let pending = recipient
                    .recipient()
                    .graph()
                    .pending_object_group
                    .as_ref()?;
                if pending.subject != source
                    || group.kind != ObjectGroupChoiceKind::LibrarySelection
                    || !group.ordered
                    || group.minimum as usize != top.len()
                    || group.maximum != group.minimum
                    || !top.iter().all(|handle| group.candidates.contains(handle))
                {
                    return None;
                }
                Some((
                    group.subject,
                    ChoiceCommand::ObjectGroup {
                        id: group.id,
                        revision: group.revision,
                        handles: top,
                    },
                ))
            })?
            .ok_or_else(|| {
                ComplianceError::unsupported("PlayerView did not expose the matching library order")
            })?;
        reply(scenario, actor, second)?;
    }
    Ok(true)
}
