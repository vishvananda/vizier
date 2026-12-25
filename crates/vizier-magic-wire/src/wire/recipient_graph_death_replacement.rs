//! Recipient codec for public state-based death replacements.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::{Wired, invalid, proto};
use std::collections::BTreeSet;
use vizier_core::PlayerId;
use vizier_magic::{
    AnalysisHandle, SemanticDeathAnswer, SemanticDeathOption, SemanticEffectHandle,
    SemanticPendingDeathReplacement,
};

const FIELD: &str = "graph.pending_death_replacement";

pub(super) fn encode(
    value: &SemanticPendingDeathReplacement,
) -> Wired<proto::PendingDeathReplacement> {
    validate(value)?;
    Ok(proto::PendingDeathReplacement {
        command_player: value.command_player.0,
        decision_player: value.decision_player.0,
        target: value.target.0,
        stack_object: value.stack_object.map(|object| object.0),
        prior_protections: super::destruction_protection::encode_answers(&value.prior_protections)?,
        prior_objects: value.prior_objects.iter().map(|object| object.0).collect(),
        prior: value
            .prior
            .iter()
            .map(|answer| proto::DeathReplacementAnswer {
                target: answer.target.0,
                option: answer.option,
            })
            .collect(),
        options: value.options.iter().copied().map(encode_option).collect(),
    })
}

fn encode_option(option: SemanticDeathOption) -> proto::DeathReplacementOption {
    let of_source = |source: AnalysisHandle| proto::DeathReplacementOption {
        source: Some(source.0),
        effect: None,
        finality_counter: false,
        graveyard_exile: false,
        library_bottom: None,
    };
    match option {
        SemanticDeathOption::Exile { effect, source } => proto::DeathReplacementOption {
            source: source.map(|source| source.0),
            effect: Some(effect.0),
            finality_counter: false,
            graveyard_exile: false,
            library_bottom: None,
        },
        SemanticDeathOption::ReturnToHand(source) => of_source(source),
        SemanticDeathOption::FinalityCounter(permanent) => proto::DeathReplacementOption {
            finality_counter: true,
            ..of_source(permanent)
        },
        SemanticDeathOption::GraveyardExile(source) => proto::DeathReplacementOption {
            graveyard_exile: true,
            ..of_source(source)
        },
        SemanticDeathOption::Library { source, bottom } => proto::DeathReplacementOption {
            library_bottom: Some(bottom),
            ..of_source(source)
        },
    }
}

fn decode_option(option: proto::DeathReplacementOption) -> Wired<SemanticDeathOption> {
    let source = option.source.map(AnalysisHandle);
    match (
        option.finality_counter,
        option.graveyard_exile,
        option.library_bottom,
        option.effect,
        source,
    ) {
        (false, false, None, Some(effect), source) => Ok(SemanticDeathOption::Exile {
            effect: SemanticEffectHandle(effect),
            source,
        }),
        (false, false, None, None, Some(source)) => Ok(SemanticDeathOption::ReturnToHand(source)),
        (true, false, None, None, Some(source)) => Ok(SemanticDeathOption::FinalityCounter(source)),
        (false, true, None, None, Some(source)) => Ok(SemanticDeathOption::GraveyardExile(source)),
        (false, false, Some(bottom), None, Some(source)) => {
            Ok(SemanticDeathOption::Library { source, bottom })
        }
        (true | false, true | false, None | Some(_), None | Some(_), None | Some(_)) => {
            Err(invalid(FIELD))
        }
    }
}

pub(super) fn decode(
    value: proto::PendingDeathReplacement,
) -> Wired<SemanticPendingDeathReplacement> {
    let options = value
        .options
        .into_iter()
        .map(decode_option)
        .collect::<Wired<Vec<_>>>()?;
    let result = SemanticPendingDeathReplacement {
        command_player: PlayerId(value.command_player),
        decision_player: PlayerId(value.decision_player),
        target: AnalysisHandle(value.target),
        stack_object: value.stack_object.map(AnalysisHandle),
        prior_protections: super::destruction_protection::decode_answers(value.prior_protections)?,
        prior_objects: value
            .prior_objects
            .into_iter()
            .map(AnalysisHandle)
            .collect(),
        prior: value
            .prior
            .into_iter()
            .map(|answer| SemanticDeathAnswer {
                target: AnalysisHandle(answer.target),
                option: answer.option,
            })
            .collect(),
        options,
    };
    validate(&result)?;
    Ok(result)
}

fn validate(value: &SemanticPendingDeathReplacement) -> Wired<()> {
    let maximum = vizier_magic::MAX_ENUMERATED_OBJECT_CANDIDATES;
    if value.command_player.0 == 0
        || value.decision_player.0 == 0
        || value.target.0 == 0
        || value.stack_object.is_some_and(|object| object.0 == 0)
        || value.prior_objects.len() > maximum
        || value.prior.len() > maximum
        || value.options.len() < 2
        || value.options.len() > maximum
        || value.prior_objects.iter().any(|object| object.0 == 0)
        || value
            .prior
            .iter()
            .any(|answer| answer.target.0 == 0 || answer.option == 0)
    {
        return Err(invalid(FIELD));
    }
    let mut effects = BTreeSet::new();
    let mut permanents = BTreeSet::new();
    let mut finality = false;
    let mut static_exiles = BTreeSet::new();
    let mut library = false;
    for option in &value.options {
        let valid = match *option {
            SemanticDeathOption::Exile { effect, source } => {
                effect.0 != 0 && source.is_none_or(|source| source.0 != 0) && effects.insert(effect)
            }
            SemanticDeathOption::ReturnToHand(source) => source.0 != 0 && permanents.insert(source),
            SemanticDeathOption::FinalityCounter(permanent) => {
                permanent == value.target && !std::mem::replace(&mut finality, true)
            }
            SemanticDeathOption::GraveyardExile(source) => {
                source.0 != 0 && static_exiles.insert(source)
            }
            SemanticDeathOption::Library { source, .. } => {
                source == value.target && !std::mem::replace(&mut library, true)
            }
        };
        if !valid {
            return Err(invalid(FIELD));
        }
    }
    Ok(())
}
