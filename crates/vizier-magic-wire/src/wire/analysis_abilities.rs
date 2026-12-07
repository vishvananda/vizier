//! Permitted ability facts and snapshot-local past references, never live LKI.

use vizier_core::{DenseId, PlayerId};
use vizier_magic::{
    AnalysisHandle, AnalysisPermanent, MAX_SIMULATION_TARGET_CANDIDATES, MAX_SIMULATION_TARGETS,
    SimulationAnnouncement, SimulationPastHandle, SimulationPastPermanent, SimulationPastSpell,
    SimulationSourceRef, SimulationStackEntry, SimulationStackKind, SimulationStackTarget,
    SimulationTarget, SimulationTargetChoice,
};
use vizier_protocol::vizier::analysis::v8 as wire;

use super::{WireError, WireErrorKind, analysis_facts, analysis_observation, required};

pub(super) fn encode_stack(value: &SimulationStackEntry) -> wire::SimulationStackEntry {
    use wire::simulation_stack_entry::Kind;
    wire::SimulationStackEntry {
        handle: value.handle.0,
        controller: value.controller.0,
        kind: Some(match &value.kind {
            SimulationStackKind::Spell { card, targets } => Kind::Spell(wire::SimulationSpell {
                card: card.0,
                targets: encode_stack_targets(targets),
            }),
            SimulationStackKind::ActivatedAbility {
                source,
                ability_ordinal,
                targets,
            } => Kind::ActivatedAbility(wire::SimulationActivatedAbility {
                source: Some(encode_source(*source)),
                ability_ordinal: *ability_ordinal,
                targets: encode_stack_targets(targets),
            }),
        }),
    }
}

pub(super) fn decode_stack(
    value: wire::SimulationStackEntry,
) -> Result<SimulationStackEntry, WireError> {
    use wire::simulation_stack_entry::Kind;
    Ok(SimulationStackEntry {
        handle: AnalysisHandle(nonzero(value.handle)?),
        controller: player(value.controller)?,
        kind: match required(value.kind, "simulation.stack.kind")? {
            Kind::Spell(spell) => SimulationStackKind::Spell {
                card: AnalysisHandle(nonzero(spell.card)?),
                targets: decode_stack_targets(spell.targets)?,
            },
            Kind::ActivatedAbility(ability) => SimulationStackKind::ActivatedAbility {
                source: decode_source(required(ability.source, "simulation.stack.source")?)?,
                ability_ordinal: ability.ability_ordinal,
                targets: decode_stack_targets(ability.targets)?,
            },
        },
    })
}

fn encode_source(value: SimulationSourceRef) -> wire::SimulationSourceRef {
    use wire::simulation_source_ref::Kind;
    wire::SimulationSourceRef {
        kind: Some(match value {
            SimulationSourceRef::Present(card) => Kind::Present(card.0),
            SimulationSourceRef::Departed(past) => Kind::Departed(past.0),
        }),
    }
}

fn decode_source(value: wire::SimulationSourceRef) -> Result<SimulationSourceRef, WireError> {
    use wire::simulation_source_ref::Kind;
    Ok(match required(value.kind, "simulation.source.kind")? {
        Kind::Present(card) => SimulationSourceRef::Present(AnalysisHandle(nonzero(card)?)),
        Kind::Departed(past) => SimulationSourceRef::Departed(SimulationPastHandle(nonzero(past)?)),
    })
}

fn encode_stack_target(value: SimulationStackTarget) -> wire::SimulationStackTarget {
    use wire::simulation_stack_target::Kind;
    wire::SimulationStackTarget {
        kind: Some(match value {
            SimulationStackTarget::Player(player) => Kind::Player(player.0),
            SimulationStackTarget::PresentCard(card) => Kind::PresentCard(card.0),
            SimulationStackTarget::DepartedCard(past) => Kind::DepartedCard(past.0),
        }),
    }
}

fn decode_stack_target(
    value: wire::SimulationStackTarget,
) -> Result<SimulationStackTarget, WireError> {
    use wire::simulation_stack_target::Kind;
    Ok(
        match required(value.kind, "simulation.stack_target.kind")? {
            Kind::Player(id) => SimulationStackTarget::Player(player(id)?),
            Kind::PresentCard(card) => {
                SimulationStackTarget::PresentCard(AnalysisHandle(nonzero(card)?))
            }
            Kind::DepartedCard(past) => {
                SimulationStackTarget::DepartedCard(SimulationPastHandle(nonzero(past)?))
            }
        },
    )
}

pub(super) fn encode_stack_targets(
    values: &[SimulationStackTarget],
) -> Vec<wire::SimulationStackTarget> {
    values.iter().copied().map(encode_stack_target).collect()
}

pub(super) fn decode_stack_targets(
    values: Vec<wire::SimulationStackTarget>,
) -> Result<Vec<SimulationStackTarget>, WireError> {
    if values.len() > MAX_SIMULATION_TARGETS {
        return Err(error(WireErrorKind::CollectionTooLarge));
    }
    values.into_iter().map(decode_stack_target).collect()
}

pub(super) fn encode_past(value: &SimulationPastPermanent) -> wire::SimulationPastPermanent {
    wire::SimulationPastPermanent {
        past_handle: value.handle.0,
        // Reuse the existing facts codec, with no physical-card identity. This
        // zero never enters either the observed or hypothetical binding map.
        facts: Some(analysis_observation::encode_permanent(&AnalysisPermanent {
            handle: AnalysisHandle(0),
            facts: value.facts.clone(),
        })),
        controlled_since_turn_start: value.controlled_since_turn_start,
    }
}

pub(super) fn decode_past(
    value: wire::SimulationPastPermanent,
) -> Result<SimulationPastPermanent, WireError> {
    let facts = required(value.facts, "simulation.past.facts")?;
    if facts.handle != 0 {
        return Err(error(WireErrorKind::InvalidId));
    }
    Ok(SimulationPastPermanent {
        handle: SimulationPastHandle(nonzero(value.past_handle)?),
        facts: analysis_facts::decode_permanent(facts)?.facts,
        controlled_since_turn_start: value.controlled_since_turn_start,
    })
}

pub(super) fn encode_past_spell(value: &SimulationPastSpell) -> wire::SimulationPastSpell {
    wire::SimulationPastSpell {
        past_handle: value.handle.0,
        definition: value.definition.index(),
        owner: value.owner.0,
        controller: value.controller.0,
        targets: encode_stack_targets(&value.targets),
    }
}

pub(super) fn decode_past_spell(
    value: wire::SimulationPastSpell,
) -> Result<SimulationPastSpell, WireError> {
    Ok(SimulationPastSpell {
        handle: SimulationPastHandle(nonzero(value.past_handle)?),
        definition: DenseId::from_index(value.definition),
        owner: player(value.owner)?,
        controller: player(value.controller)?,
        targets: decode_stack_targets(value.targets)?,
    })
}

pub(super) fn encode_announcement(value: SimulationAnnouncement) -> wire::SimulationAnnouncement {
    use wire::simulation_announcement::Kind;
    wire::SimulationAnnouncement {
        kind: Some(match value {
            SimulationAnnouncement::Spell { card } => Kind::Spell(card.0),
            SimulationAnnouncement::ActivatedAbility {
                source,
                ability_ordinal,
            } => Kind::ActivatedAbility(wire::AbilityAction {
                source: source.0,
                ordinal: ability_ordinal,
            }),
        }),
    }
}

pub(super) fn decode_announcement(
    value: wire::SimulationAnnouncement,
) -> Result<SimulationAnnouncement, WireError> {
    use wire::simulation_announcement::Kind;
    Ok(
        match required(value.kind, "simulation.announcement.kind")? {
            Kind::Spell(card) => SimulationAnnouncement::Spell {
                card: AnalysisHandle(nonzero(card)?),
            },
            Kind::ActivatedAbility(ability) => SimulationAnnouncement::ActivatedAbility {
                source: AnalysisHandle(nonzero(ability.source)?),
                ability_ordinal: ability.ordinal,
            },
        },
    )
}

pub(super) fn encode_choice(value: &SimulationTargetChoice) -> wire::SimulationTargetChoice {
    wire::SimulationTargetChoice {
        player: value.player.0,
        announcement: Some(encode_announcement(value.announcement)),
        candidates: value.candidates.iter().map(encode_target).collect(),
    }
}

pub(super) fn decode_choice(
    value: wire::SimulationTargetChoice,
) -> Result<SimulationTargetChoice, WireError> {
    if value.candidates.len() > MAX_SIMULATION_TARGET_CANDIDATES {
        return Err(error(WireErrorKind::CollectionTooLarge));
    }
    Ok(SimulationTargetChoice {
        player: player(value.player)?,
        announcement: decode_announcement(required(
            value.announcement,
            "simulation.target_choice.announcement",
        )?)?,
        candidates: value
            .candidates
            .into_iter()
            .map(decode_target)
            .collect::<Result<_, _>>()?,
    })
}

pub(super) fn encode_target(value: &SimulationTarget) -> wire::SimulationTarget {
    use wire::simulation_target::Kind;
    wire::SimulationTarget {
        kind: Some(match value {
            SimulationTarget::Card(card) => Kind::Card(card.0),
            SimulationTarget::Player(player) => Kind::Player(player.0),
        }),
    }
}

pub(super) fn decode_target(value: wire::SimulationTarget) -> Result<SimulationTarget, WireError> {
    use wire::simulation_target::Kind;
    Ok(match required(value.kind, "simulation.target.kind")? {
        Kind::Card(card) => SimulationTarget::Card(AnalysisHandle(nonzero(card)?)),
        Kind::Player(id) => SimulationTarget::Player(player(id)?),
    })
}

fn nonzero(value: u64) -> Result<u64, WireError> {
    if value == 0 {
        Err(error(WireErrorKind::InvalidId))
    } else {
        Ok(value)
    }
}

fn player(value: u32) -> Result<PlayerId, WireError> {
    nonzero(u64::from(value))?;
    Ok(PlayerId(value))
}

fn error(kind: WireErrorKind) -> WireError {
    WireError::new(kind, "simulation.ability")
}
