//! Bridge a script's modal blast to a typed spell-or-permanent target.
use cantrip_script::parse::{ActionStep, ScriptStep, ScriptVerb};
use vizier_compliance::ComplianceError;
use vizier_content_magic::AbilityDefId;
use vizier_core::PlayerId;
use vizier_magic::{CardPack, VisibleTarget};

use super::{
    Result, Scenario, ability_text, group_answer_offered, reply, select_group, target_answer,
};

/// The catalog can represent a counter-or-destroy spell with one typed
/// spell-or-permanent target. The target's zone then fixes the announced mode.
pub(crate) fn try_modal_blast(
    scenario: &mut Scenario,
    actor: PlayerId,
    modes: &ActionStep,
    next: &[ScriptStep],
) -> Result<Option<usize>> {
    let matches_target =
        |step: &ActionStep| step.bot == modes.bot && step.verb == ScriptVerb::Target;
    if !matches!(next.first(),
        Some(ScriptStep::Action(target) | ScriptStep::Refused { action: target, .. })
        if matches_target(target))
    {
        return Ok(None);
    }
    let choice = scenario
        .clients
        .read(&scenario.engine, actor, |recipient| {
            let view = recipient.view();
            let pack = scenario.engine.card_pack();
            let Some((decision, group, blast)) = blast_announcement(view, pack) else {
                return Ok(None);
            };
            let Some(label) = modes
                .positional()
                .next()
                .filter(|_| modes.positional().count() == 1)
            else {
                return Err(ComplianceError::invalid(
                    "counter-or-destroy requires one mode",
                ));
            };
            let mode = modal_blast_mode(pack, blast, label)?;
            let mut scoped = group.clone();
            scoped.candidates.retain(|candidate| match candidate {
                VisibleTarget::Handle(handle) if mode == 1 => view.stack.iter().any(|row| {
                    row.handle == *handle
                        && row.object_kind == Some(vizier_magic::VisibleStackObjectKind::Spell)
                }),
                VisibleTarget::Handle(handle) => {
                    view.battlefield.iter().any(|row| row.handle == *handle)
                }
                VisibleTarget::Player(_) | VisibleTarget::Team(_) => false,
            });
            for (index, step) in next.iter().enumerate() {
                match step {
                    ScriptStep::Refused { action, .. } if matches_target(action) => {
                        if group_answer_offered(recipient, pack, &scoped, action)? {
                            return Err(ComplianceError::invalid(format!(
                                "target was offered for the scripted blast mode: {}",
                                action.text
                            )));
                        }
                    }
                    ScriptStep::Action(target) if matches_target(target) => {
                        let names = target.positional().collect::<Vec<_>>();
                        let selected = select_group(recipient, pack, group, &names)?;
                        if !selected
                            .iter()
                            .all(|target| scoped.candidates.contains(target))
                        {
                            return Err(ComplianceError::invalid(
                                "target does not match the scripted blast mode",
                            ));
                        }
                        return Ok(Some((target_answer(decision, group, selected), index + 1)));
                    }
                    _ => break,
                }
            }
            Err(ComplianceError::unsupported(
                "blast mode is missing its target",
            ))
        })??;
    let Some((choice, consumed)) = choice else {
        return Ok(None);
    };
    reply(scenario, actor, choice)?;
    Ok(Some(consumed))
}

fn blast_announcement<'a>(
    view: &'a vizier_magic::MagicView,
    pack: &CardPack,
) -> Option<(
    &'a vizier_magic::VisibleTargetDecision,
    &'a vizier_magic::TargetGroupRequest,
    AbilityDefId,
)> {
    use vizier_content_magic::TargetPredicate;
    let decision = view.decision.as_ref().filter(|_| view.mode.is_none())?;
    let source = view.decision_source.as_ref()?;
    let [group] = decision.groups.as_slice() else {
        return None;
    };
    let mut blasts = pack
        .abilities(source.definition)
        .into_iter()
        .filter(|ability| {
            let [target] = ability.targets.as_slice() else {
                return false;
            };
            matches!(
                target.predicate,
                TargetPredicate::SpellOrPermanentColors(_)
                    | TargetPredicate::SpellOrPermanentColorsConditional(_)
            ) && ability.mode_choice.is_none()
        });
    let blast = blasts.next().filter(|_| blasts.next().is_none())?;
    Some((decision, group, blast.id))
}

pub(crate) fn modal_blast_answer_offered(
    recipient: &vizier_magic::PlayerView,
    pack: &CardPack,
    action: &ActionStep,
) -> Result<Option<bool>> {
    let Some((_, _, ability)) = blast_announcement(recipient.view(), pack) else {
        return Ok(None);
    };
    if action.arguments.len() == 1
        && let Some(count) = action.named("Count")
        && let Ok(count) = count.parse::<usize>()
    {
        return Ok(Some(count == 1));
    }
    let labels = action.positional().collect::<Vec<_>>();
    if labels.len() < 2 || labels.len() != action.arguments.len() {
        return Ok(None);
    }
    for label in labels {
        modal_blast_mode(pack, ability, label)?;
    }
    // Each recognized branch uses one required target group. No announcement
    // can choose several of them for this single spell.
    Ok(Some(false))
}

fn modal_blast_mode(pack: &CardPack, ability: AbilityDefId, choice: &str) -> Result<usize> {
    let text = ability_text(pack, ability)
        .ok_or_else(|| ComplianceError::unsupported("counter-or-destroy modes are not rendered"))?;
    let labels = text
        .lines()
        .filter_map(|line| line.trim_start().strip_prefix('•'))
        .map(|label| label.trim().to_ascii_lowercase())
        .collect::<Vec<_>>();
    let [counter, destroy] = labels.as_slice() else {
        return Err(ComplianceError::unsupported(
            "can't identify the counter-or-destroy modes",
        ));
    };
    if !counter.starts_with("counter target") || !destroy.starts_with("destroy target") {
        return Err(ComplianceError::unsupported(
            "can't identify the counter-or-destroy mode order",
        ));
    }
    let choice = choice.to_ascii_lowercase();
    let matches = labels
        .iter()
        .enumerate()
        .filter(|(idx, label)| {
            choice
                .parse::<usize>()
                .map_or_else(|_| label.contains(&choice), |number| number == idx + 1)
        })
        .map(|(index, _)| index + 1)
        .collect::<Vec<_>>();
    let [mode] = matches.as_slice() else {
        return Err(ComplianceError::invalid(
            "counter-or-destroy mode is not offered",
        ));
    };
    Ok(*mode)
}
