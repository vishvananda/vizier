//! What an optional entry copy does besides the copy: it enters tapped or
//! with counters (CR 614.1c), or the copy and its haste end at the cleanup
//! step (CR 514.2, 611.2a). Both entry paths read the changes here.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeMap;

use vizier_content_magic::{EntryCopyChanges, EntryCopyCondition, ProgramId};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::DurationKind;

use super::{EngineFault, MagicEngine};
use crate::state::{
    CopiableValues, CopyState, CounterKindId, GameInt, MagicEventKind, ObjectReference, ObjectRole,
    VariableId,
};

/// The changes of the copy that an entrant made.
pub(super) struct Applied {
    changes: EntryCopyChanges,
    /// The provenance of the effects that the copy creates.
    program: ProgramId,
}

/// The changes of the copy effect that made `copy` from `original`, if it has
/// any. One characteristic derivation of the copied object.
pub(super) fn applied(
    engine: &MagicEngine,
    entrant: ObjectId,
    controller: PlayerId,
    original: &CopiableValues,
    copy: &CopyState,
) -> Result<Option<Applied>, EngineFault> {
    let ObjectReference::Live(source) = copy.copied_from else {
        return Ok(None);
    };
    let Some((rule, program)) =
        super::copy_entry::applied_rule(engine, entrant, controller, original, source, copy)?
    else {
        return Ok(None);
    };
    Ok(
        (rule.changes != EntryCopyChanges::default()).then_some(Applied {
            changes: rule.changes,
            program,
        }),
    )
}

impl Applied {
    pub(super) fn tapped(&self) -> bool {
        self.changes.tapped
    }

    /// Whether effects begin with the arrival.
    pub(super) fn has_effects(&self) -> bool {
        self.changes.until_end_of_turn || self.changes.haste_until_end_of_turn
    }

    /// The counters that the permanent enters with over its copied values.
    pub(super) fn counters(
        &self,
        engine: &MagicEngine,
        entrant: ObjectId,
        controller: PlayerId,
        copy: &CopyState,
    ) -> Result<BTreeMap<CounterKindId, GameInt>, EngineFault> {
        let mut counters = BTreeMap::new();
        let ObjectReference::Live(source) = copy.copied_from else {
            return Ok(counters);
        };
        if self.changes.copied_counters {
            let copied = engine
                .state
                .objects()
                .get(source)
                .ok_or(EngineFault::Characteristics)?;
            counters.extend(copied.counters.iter().map(|(kind, count)| (*kind, *count)));
        }
        // A permanent that was not cast has X of 0 (CR 107.3m).
        let chosen_x = engine
            .state
            .objects()
            .get(entrant)
            .and_then(|state| {
                if let ObjectRole::Spell(spell) = &state.role {
                    spell.cost.chosen_variables.get(&VariableId(0)).copied()
                } else {
                    None
                }
            })
            .unwrap_or(GameInt::ZERO);
        let card_types = &engine.pack.catalog().registries.card_types;
        let is = |name: &str| {
            card_types
                .id_for(name)
                .is_some_and(|kind| copy.copiable.type_line.card_types.contains(&kind))
        };
        for counter in &self.changes.counters {
            let admitted = match counter.when {
                EntryCopyCondition::Always => true,
                EntryCopyCondition::ControlledCopied => {
                    engine.rules_query().controller(source) == Some(controller)
                }
                EntryCopyCondition::Creature => is("Creature"),
                EntryCopyCondition::Planeswalker => is("Planeswalker"),
            };
            if !admitted {
                continue;
            }
            let amount = counter
                .amount
                .map_or(chosen_x, |amount| GameInt::new(i64::from(amount)));
            if amount <= GameInt::ZERO {
                continue;
            }
            let kind = super::counter_kind::kind_id(counter.kind);
            let total = counters.entry(kind).or_insert(GameInt::ZERO);
            *total = total
                .checked_add(amount)
                .map_err(|_| EngineFault::ProgramEvaluation)?;
        }
        Ok(counters)
    }

    /// Add the effects that begin with the arrival `successor`. `effects` are
    /// the effects that exist when the events apply.
    pub(super) fn append_effects(
        &self,
        engine: &MagicEngine,
        effects: &crate::state::MagicState,
        successor: ObjectId,
        controller: PlayerId,
        copy: &CopyState,
        mutations: &mut Vec<MagicEventKind>,
    ) -> Result<(), EngineFault> {
        let count = usize::from(self.changes.until_end_of_turn)
            + usize::from(self.changes.haste_until_end_of_turn);
        if count == 0 {
            return Ok(());
        }
        let created = mutations
            .iter()
            .filter(|event| matches!(event, MagicEventKind::EffectCreated(_)))
            .count();
        let mut ids = effects
            .effects()
            .next_ids_with_limit(created + count, super::MAXIMUM_LIVE_ARENA_ENTRIES)
            .map_err(|_| EngineFault::EffectIdentity)?
            .into_iter()
            .skip(created);
        let reference = ObjectReference::Live(successor);
        let until_end_of_turn = super::effect_creation::effect_duration(
            engine.rules_query(),
            DurationKind::UntilEndOfTurn,
            &reference,
            controller,
        );
        if self.changes.until_end_of_turn {
            let id = ids.next().ok_or(EngineFault::EffectIdentity)?;
            mutations.push(super::copy_effect::layer_effect(
                engine.rules_query(),
                &super::copy_effect::LayerEffect {
                    id,
                    affected: reference.clone(),
                    source: reference.clone(),
                    controller,
                    duration: until_end_of_turn.clone(),
                    timestamp: copy.established_at,
                    program: self.program,
                },
            ));
        }
        if self.changes.haste_until_end_of_turn {
            let id = ids.next().ok_or(EngineFault::EffectIdentity)?;
            let haste = engine
                .pack
                .catalog()
                .registries
                .keywords
                .id_for("Haste")
                .ok_or(EngineFault::Characteristics)?;
            let MagicEventKind::EffectCreated(mut grant) = engine.rules_query().keyword_effect(
                id,
                &reference,
                controller,
                self.program,
                successor,
                haste,
            ) else {
                return Err(EngineFault::EffectIdentity);
            };
            grant.duration = until_end_of_turn;
            mutations.push(MagicEventKind::EffectCreated(grant));
        }
        Ok(())
    }
}
