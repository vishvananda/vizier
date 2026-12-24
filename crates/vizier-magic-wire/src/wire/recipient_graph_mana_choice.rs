//! Chooser-scoped forced mana choice in a recipient graph.

use vizier_core::PlayerId;
use vizier_magic::{
    AnalysisHandle, SemanticPendingManaAbilityChoice, SemanticPendingSubject,
    SemanticSelectedManaSource,
};

use super::{WireError, WireErrorKind, Wired, invalid, nonzero, proto};
use crate::wire::{decode_mana_pick, encode_pick_combination, encode_pick_kind};

pub(super) fn encode_selected_sources(
    sources: &[SemanticSelectedManaSource],
) -> Vec<proto::SelectedManaSource> {
    sources.iter().map(encode_selected_source).collect()
}

pub(super) fn encode_selected_source(
    source: &SemanticSelectedManaSource,
) -> proto::SelectedManaSource {
    proto::SelectedManaSource {
        source: source.source.0,
        ability_ordinal: source.ability_ordinal,
        mana_kind: encode_pick_kind(source.mana_kind),
        mana_combination: encode_pick_combination(source.mana_kind),
        sacrifice: source.sacrifice.map(|handle| handle.0),
        counters_removed: source.counters_removed,
    }
}

pub(super) fn semantic_selected_sources(
    sources: Vec<proto::SelectedManaSource>,
    field: &'static str,
) -> Wired<Vec<SemanticSelectedManaSource>> {
    sources
        .into_iter()
        .map(|source| semantic_selected_source(source, field))
        .collect()
}

pub(super) fn semantic_selected_source(
    source: proto::SelectedManaSource,
    field: &'static str,
) -> Wired<SemanticSelectedManaSource> {
    Ok(SemanticSelectedManaSource {
        source: AnalysisHandle(nonzero(source.source, field)?),
        ability_ordinal: source.ability_ordinal,
        mana_kind: decode_mana_pick(source.mana_kind, source.mana_combination)?,
        sacrifice: source
            .sacrifice
            .map(|handle| nonzero(handle, field).map(AnalysisHandle))
            .transpose()?,
        counters_removed: source.counters_removed,
    })
}

pub(super) fn encode_pending_mana_choice(
    choice: &SemanticPendingManaAbilityChoice,
) -> Wired<proto::PendingManaAbilityChoice> {
    let SemanticPendingSubject::ResolutionSpell(subject) = choice.subject else {
        return Err(invalid("graph.pending_mana_ability_choice.subject"));
    };
    Ok(proto::PendingManaAbilityChoice {
        subject: subject.0,
        command_player: choice.command_player.0,
        decision_player: choice.decision_player.0,
        lands: choice.lands.iter().map(|handle| handle.0).collect(),
        selected_sources: encode_selected_sources(&choice.selected_sources),
        candidates: encode_selected_sources(&choice.candidates),
    })
}

pub(super) fn semantic_pending_mana_choice(
    choice: proto::PendingManaAbilityChoice,
) -> Wired<SemanticPendingManaAbilityChoice> {
    if choice.candidates.is_empty() {
        return Err(WireError::new(
            WireErrorKind::InvalidDomain,
            "graph.pending_mana_ability_choice.candidates",
        ));
    }
    Ok(SemanticPendingManaAbilityChoice {
        subject: SemanticPendingSubject::ResolutionSpell(AnalysisHandle(nonzero(
            choice.subject,
            "graph.pending_mana_ability_choice.subject",
        )?)),
        command_player: PlayerId(choice.command_player),
        decision_player: PlayerId(choice.decision_player),
        lands: choice
            .lands
            .into_iter()
            .map(|handle| {
                nonzero(handle, "graph.pending_mana_ability_choice.lands").map(AnalysisHandle)
            })
            .collect::<Wired<_>>()?,
        selected_sources: semantic_selected_sources(
            choice.selected_sources,
            "graph.pending_mana_ability_choice.selected_sources.source",
        )?,
        candidates: semantic_selected_sources(
            choice.candidates,
            "graph.pending_mana_ability_choice.candidates.source",
        )?,
    })
}
