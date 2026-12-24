use vizier_content_magic::DefinitionCatalog;

use super::EngineFault;
use crate::state::{
    AffectedSetPolicy, ContinuousEffect, Duration, EffectKind, EffectKindId, EffectState,
    MagicEventKind, MagicState, ObjectReference, ObjectRole, RulesSource, TurnIdRef,
    ZoneChangeBatch, retained_static,
};

pub(super) const SET_POWER_TOUGHNESS_TO_MANA_VALUE_EFFECT: EffectKindId = EffectKindId(18);

pub(super) fn events(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    batch: &ZoneChangeBatch,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let mut programs = Vec::new();
    for transition in &batch.transitions {
        let source = &transition.last_known;
        if !matches!(&source.object.role, ObjectRole::Permanent(permanent) if !permanent.phased_out)
        {
            continue;
        }
        let Some(controller) = source.characteristics.controller else {
            continue;
        };
        for ability_id in &source.characteristics.abilities {
            let ability = catalog
                .ability(*ability_id)
                .ok_or(EngineFault::Characteristics)?;
            if !retained_static::functions_on_battlefield(ability) {
                continue;
            }
            for contribution in &ability.static_contributions {
                let operations = catalog
                    .static_operations(contribution.program)
                    .map_err(|_| EngineFault::Characteristics)?;
                if operations
                    .iter()
                    .any(retained_static::continues_after_departure)
                {
                    programs.push((source.id, controller, contribution.program));
                }
            }
        }
    }
    if programs.is_empty() {
        return Ok(Vec::new());
    }
    let context = state
        .active_or_enclosing_flow(batch.game)
        .ok_or(EngineFault::UnsupportedTurnBoundary)?;
    let flow = context.address().flow;
    let duration = Duration::UntilEndOfTurn(TurnIdRef {
        game: batch.game,
        flow,
        turn: context.flow().turn.turn,
    });
    let ids = state
        .effects()
        .next_ids_with_limit(programs.len(), super::MAXIMUM_LIVE_ARENA_ENTRIES)
        .map_err(|_| EngineFault::EffectIdentity)?;
    Ok(programs
        .into_iter()
        .zip(ids)
        .map(|((source, controller, program), id)| {
            MagicEventKind::EffectCreated(Box::new(EffectState {
                id,
                game: batch.game,
                flow: Some(flow),
                source: RulesSource::Object(ObjectReference::LastKnown(source)),
                controller: Some(controller),
                created_at: state.next_timestamp,
                duration: duration.clone(),
                program,
                kind: EffectKind::Continuous(ContinuousEffect {
                    affected: AffectedSetPolicy::Dynamic(retained_static::SELECTOR),
                    duration_conditions: Vec::new(),
                    parts: Vec::new(),
                }),
                captured: Vec::new(),
            }))
        })
        .collect())
}
