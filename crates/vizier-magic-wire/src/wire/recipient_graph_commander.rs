//! Explicit recipient-local component positions, with no authoritative inventory IDs.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{WireError, WireErrorKind, nonzero, proto};
use std::collections::BTreeMap;
use vizier_core::PlayerId;
use vizier_magic::state::GameInt;
use vizier_magic::{AnalysisHandle, SemanticCommanderComponent};
type Wired<T> = Result<T, WireError>;

fn validate(rows: &[SemanticCommanderComponent]) -> Wired<()> {
    if rows.len() > vizier_magic::MAX_ENUMERATED_OBJECT_CANDIDATES
        || rows.iter().any(|row| {
            row.object.0 == 0
                || row.player.0 == 0
                || row.component_index as usize >= vizier_magic::MAX_ENUMERATED_OBJECT_CANDIDATES
                || row
                    .command_casts
                    .iter()
                    .any(|(caster, count)| caster.0 == 0 || *count == 0)
                || row
                    .combat_damage
                    .iter()
                    .any(|(damaged, amount)| damaged.0 == 0 || *amount <= GameInt::ZERO)
        })
        || rows.windows(2).any(|pair| {
            (pair[0].object, pair[0].component_index) >= (pair[1].object, pair[1].component_index)
        })
    {
        return Err(WireError::new(
            WireErrorKind::InvalidDomain,
            "graph.commanders",
        ));
    }
    Ok(())
}
pub(super) fn encode(rows: &[SemanticCommanderComponent]) -> Wired<Vec<proto::CommanderComponent>> {
    validate(rows)?;
    Ok(rows
        .iter()
        .map(|row| proto::CommanderComponent {
            object: row.object.0,
            component_index: row.component_index,
            player: row.player.0,
            command_casts: row
                .command_casts
                .iter()
                .map(|(&caster, &count)| proto::CommanderCastCount {
                    caster: caster.0,
                    count,
                })
                .collect(),
            combat_damage: row
                .combat_damage
                .iter()
                .map(|(&damaged, &amount)| proto::CommanderCombatDamage {
                    damaged: damaged.0,
                    amount: amount.get(),
                })
                .collect(),
        })
        .collect())
}
pub(super) fn decode(
    rows: Vec<proto::CommanderComponent>,
) -> Wired<Vec<SemanticCommanderComponent>> {
    let rows = rows
        .into_iter()
        .map(|row| {
            Ok(SemanticCommanderComponent {
                object: AnalysisHandle(nonzero(row.object, "graph.commanders.object")?),
                component_index: row.component_index,
                player: PlayerId(row.player),
                command_casts: decode_totals(
                    row.command_casts
                        .into_iter()
                        .map(|row| (row.caster, row.count)),
                )?,
                combat_damage: decode_totals(
                    row.combat_damage
                        .into_iter()
                        .map(|row| (row.damaged, GameInt::new(row.amount))),
                )?,
            })
        })
        .collect::<Wired<Vec<_>>>()?;
    validate(&rows)?;
    Ok(rows)
}

fn decode_totals<T>(rows: impl Iterator<Item = (u32, T)>) -> Wired<BTreeMap<PlayerId, T>> {
    let mut totals = BTreeMap::new();
    for (player, amount) in rows {
        let player = PlayerId(player);
        if totals
            .last_key_value()
            .is_some_and(|(&last, _)| last >= player)
        {
            return Err(WireError::new(
                WireErrorKind::InvalidDomain,
                "graph.commanders.history",
            ));
        }
        totals.insert(player, amount);
    }
    Ok(totals)
}
