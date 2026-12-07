//! A spell-created prohibition is independent of the source's subsequent zone.
use super::query::RulesQuery;
use crate::state::{
    EffectId, EffectKind, EffectState, MagicEventKind, ObjectReference, RuleQueryEffect,
    RuleQueryKind, RuleTag, RulesSource,
};
use vizier_content_magic::ProgramId;
use vizier_core::PlayerId;

pub(super) const CANT_CAST_SPELLS: RuleTag = RuleTag(66);

pub(super) fn event(
    engine: RulesQuery<'_>,
    id: EffectId,
    source: &ObjectReference,
    controller: PlayerId,
    program: ProgramId,
) -> MagicEventKind {
    let query = engine;
    MagicEventKind::EffectCreated(EffectState {
        id,
        game: query.address().game,
        flow: Some(engine.active_flow_id()),
        source: RulesSource::Object(source.clone()),
        controller: Some(controller),
        created_at: engine.next_timestamp(),
        duration: super::effect_creation::effect_duration(
            query,
            vizier_rules::DurationKind::UntilEndOfTurn,
            source,
            controller,
        ),
        program,
        kind: EffectKind::Query(RuleQueryEffect {
            kind: RuleQueryKind::Restriction,
            query: CANT_CAST_SPELLS,
            predicate: None,
            priority: 0,
        }),
        captured: Vec::new(),
    })
}

pub(super) fn allowed(query: RulesQuery<'_>) -> bool {
    !query.effects().any(|(_, effect)| matches!(&effect.kind, EffectKind::Query(rule) if rule.kind == RuleQueryKind::Restriction && rule.query == CANT_CAST_SPELLS) && query.duration_active(&effect.duration))
}
