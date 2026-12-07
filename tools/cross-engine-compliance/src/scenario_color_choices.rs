//! Replay one nonempty Cantrip color set across the native scalar prompts.
use std::sync::LazyLock;

use cantrip_script::parse::ActionStep;
use vizier_compliance::ComplianceError;
use vizier_core::PlayerId;
use vizier_magic::{
    CardPack, MagicCommand, PlayerView, SemanticPendingValueChoice, SemanticValueChoiceSubject,
    VisibleValueDecision, state::DecisionValue,
};

use super::{Choice, ChoiceCommand, Result, Scenario, reply};

fn color_set<'a>(
    recipient: &'a PlayerView,
    pack: &CardPack,
) -> Option<(&'a SemanticPendingValueChoice, &'a VisibleValueDecision)> {
    static COLOR_SET: LazyLock<vizier_rules::Program> =
        LazyLock::new(vizier_content_magic::chosen_colors::resolution);
    static SOURCE_TRIGGER_COLOR_SET: LazyLock<vizier_rules::Program> =
        LazyLock::new(vizier_content_magic::chosen_colors::trigger_resolution);
    let graph = recipient.recipient().graph();
    let pending = graph.pending_value_choice.as_ref()?;
    let SemanticValueChoiceSubject::Ability(source) = pending.subject else {
        return None;
    };
    let row = graph.stack.iter().find(|row| row.object == source)?;
    let (definition, expected) = if let Some(activation) = &row.references.activated {
        (activation.definition, &*COLOR_SET)
    } else {
        let trigger = row.references.triggered.as_ref()?;
        (trigger.definition, &*SOURCE_TRIGGER_COLOR_SET)
    };
    let program = pack.catalog().ability(definition)?.programs.resolution?;
    if pack.catalog().program(program)? != expected {
        return None;
    }
    Some((pending, recipient.view().value_choice.as_ref()?))
}

fn parse_colors(step: &ActionStep, decision: &VisibleValueDecision) -> Option<Vec<DecisionValue>> {
    if step.arguments.iter().any(|argument| argument.key.is_some()) {
        return None;
    }
    let mut colors = Vec::new();
    for name in step.positional() {
        let value = decision
            .candidates
            .iter()
            .copied()
            .zip(&decision.labels)
            .find_map(|(value, label)| {
                (matches!(value, DecisionValue::Color(_)) && label.eq_ignore_ascii_case(name))
                    .then_some(value)
            })?;
        if colors.contains(&value) {
            return None;
        }
        colors.push(value);
    }
    (!colors.is_empty()).then_some(colors)
}

pub(crate) fn color_set_offered(
    recipient: &PlayerView,
    pack: &CardPack,
    step: &ActionStep,
    count: Option<usize>,
) -> Option<bool> {
    let (pending, decision) = color_set(recipient, pack)?;
    pending.prior.is_empty().then(|| {
        count.map_or_else(
            || parse_colors(step, decision).is_some(),
            |count| (1..=decision.candidates.len()).contains(&count),
        )
    })
}

pub(crate) fn try_color_set(
    scenario: &mut Scenario,
    actor: PlayerId,
    step: &ActionStep,
) -> Result<bool> {
    let pack = scenario.engine.card_pack().clone();
    let selection = scenario.read_recipient(actor, |recipient| {
        let Some((pending, decision)) =
            color_set(recipient, &pack).filter(|(pending, _)| pending.prior.is_empty())
        else {
            return Ok(None);
        };
        let colors = parse_colors(step, decision)
            .ok_or_else(|| ComplianceError::invalid("color set was not offered"))?;
        Ok(Some((pending.subject, colors)))
    })??;
    let Some((subject, colors)) = selection else {
        return Ok(false);
    };
    let mut prior = Vec::new();
    for (index, color) in colors.iter().copied().enumerate() {
        let pick = current_answer(scenario, actor, &pack, subject, &prior, color)?;
        reply(scenario, actor, pick)?;
        prior.push(color);
        if index == 4 {
            break;
        }
        let more = DecisionValue::Bool(index + 1 < colors.len());
        let pick = current_answer(scenario, actor, &pack, subject, &prior, more)?;
        reply(scenario, actor, pick)?;
        prior.push(more);
    }
    Ok(true)
}

fn current_answer(
    scenario: &mut Scenario,
    actor: PlayerId,
    pack: &CardPack,
    subject: SemanticValueChoiceSubject,
    prior: &[DecisionValue],
    value: DecisionValue,
) -> Result<Choice> {
    scenario
        .read_recipient(actor, |recipient| {
            let (pending, decision) = color_set(recipient, pack)?;
            (pending.subject == subject
                && pending.prior == prior
                && decision.candidates.contains(&value))
            .then_some(answer(decision, value))
        })?
        .ok_or_else(|| ComplianceError::unsupported("color set continuation was not offered"))
}

pub(super) fn default_answer(recipient: &PlayerView, pack: &CardPack) -> Option<Choice> {
    if let Some(choice) = default_land_entry_color(recipient) {
        return Some(choice);
    }
    let (_, decision) = color_set(recipient, pack)?;
    let value = if decision.candidates.contains(&DecisionValue::Bool(false)) {
        DecisionValue::Bool(false)
    } else {
        *decision.candidates.first()?
    };
    Some(answer(decision, value))
}

fn default_land_entry_color(recipient: &PlayerView) -> Option<Choice> {
    let pending = recipient
        .recipient()
        .graph()
        .pending_entry_values
        .as_ref()?;
    let decision = recipient.view().mode.as_ref()?;
    if !pending.land_play
        || pending.decision_player != decision.subject
        || decision.authority != recipient.view().viewer
        || decision.cancelable
        || decision.minimum != 1
        || decision.maximum != 1
        || decision.prompt != "Choose a color"
    {
        return None;
    }
    // Cantrip elects the first offered color in WUBRG order when the
    // script advances without a named answer.
    let mode = ["White", "Blue", "Black", "Red", "Green"]
        .into_iter()
        .find_map(|name| {
            decision.modes.iter().copied().find(|mode| {
                decision
                    .labels
                    .get(&mode.0)
                    .is_some_and(|label| label == name)
            })
        })?;
    Some((
        decision.subject,
        ChoiceCommand::Direct(MagicCommand::ChooseModes {
            decision_id: decision.id,
            decision_revision: decision.revision,
            modes: vec![mode],
        }),
    ))
}

fn answer(decision: &VisibleValueDecision, value: DecisionValue) -> Choice {
    (
        decision.subject,
        ChoiceCommand::Direct(MagicCommand::ChooseValue {
            decision_id: decision.id,
            decision_revision: decision.revision,
            value,
        }),
    )
}
