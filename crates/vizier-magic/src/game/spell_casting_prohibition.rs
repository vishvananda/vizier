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
    MagicEventKind::EffectCreated(Box::new(EffectState {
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
    }))
}

pub(super) fn allowed(query: RulesQuery<'_>) -> bool {
    !query.has_effects()
        || !query.effects().any(|(_, effect)| matches!(&effect.kind, EffectKind::Query(rule) if rule.kind == RuleQueryKind::Restriction && rule.query == CANT_CAST_SPELLS) && query.duration_active(&effect.duration))
}

/// CR 601.2e, 601.2i and 611.3b. Count casts by the prospective caster
/// this turn, including casts before a restriction became active. Removing
/// its source lifts the restriction, but countering a spell never undoes a cast.
pub(super) fn within_spell_limit(engine: &super::MagicEngine, caster: PlayerId) -> bool {
    use vizier_content_magic::{SpellLimitSubject, StaticRestriction};
    if !engine.state.effects().is_empty() && super::epic::cannot_cast(engine.rules_query(), caster)
    {
        return false;
    }
    let Some(minimum) = engine.pack.minimum_spell_limit() else {
        return true;
    };
    let Some(state) = engine.player(caster) else {
        return false;
    };
    let usage = &state.turn_usage;
    let cast = if usage.turn == engine.active_flow().turn.turn {
        usage.spells_cast.get()
    } else {
        0
    };
    if cast < i64::from(minimum) {
        return true;
    }
    let query = engine.rules_query();
    engine.live_static_restrictions().is_ok_and(|live| {
        live.iter().all(|row| {
            let StaticRestriction::SpellLimitPerTurn { subject, maximum } = row.restriction else {
                return true;
            };
            if cast < i64::from(maximum) {
                return true;
            }
            match subject {
                SpellLimitSubject::EachPlayer => false,
                SpellLimitSubject::Controller => {
                    row.you(query).is_some_and(|player| player != caster)
                }
                SpellLimitSubject::EnchantedPlayer => {
                    query.attached_player(row.source) != Some(caster)
                }
            }
        })
    })
}
