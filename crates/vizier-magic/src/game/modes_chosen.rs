//! The record of the modes that an ability of an object has chosen
//! (rule 700.2). The offer, its validation and the reconstructed decision
//! read one list; the choice that puts the ability on the stack writes it.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::actions::{TargetOfferBindings, target_groups_have_completion};
use super::{MagicEngine, query::RulesQuery};
use crate::state::{
    DesignationKindId, DesignationOccurrenceId, DesignationState, Duration, MagicEventKind, ModeId,
    ObjectReference, RulesSource, TurnIdRef, TypedValue,
};
use vizier_content_magic::{AbilityDefId, AbilityDefinition, ModeHistory};
use vizier_core::PlayerId;

/// One chosen mode: the slot holds its ordinal and the value the ability that
/// holds the record of its printed line.
pub(in crate::game) const MARKER: DesignationKindId = DesignationKindId(700_002);

fn chosen(
    query: RulesQuery<'_>,
    source: &ObjectReference,
    ability: &AbilityDefinition,
) -> Vec<u16> {
    let ObjectReference::Live(source) = source else {
        return Vec::new();
    };
    let key = record_key(query, ability);
    query.object(*source).map_or_else(Vec::new, |object| {
        object
            .designations
            .iter()
            .filter(|record| {
                record.kind == MARKER
                    && record.value == TypedValue::AbilityDefinition(key)
                    && query.duration_active(&record.duration)
            })
            .map(|record| record.slot)
            .collect()
    })
}

/// The ability that holds the record of the modes that `ability` chose.
fn record_key(query: RulesQuery<'_>, ability: &AbilityDefinition) -> AbilityDefId {
    super::trigger_once_each_turn::line_key(query.pack.catalog(), ability.id, |line| {
        let choice = line.mode_choice.as_ref()?;
        Some((choice.unchosen?, choice.modes.len()))
    })
}

/// Whether a triggered ability that is about to be put on the stack can choose
/// its modes (rules 603.3c and 700.2b). The offer of a stack object answers the
/// same question with `modal_ability_has_completion`.
pub(in crate::game) fn trigger_can_choose(
    query: RulesQuery<'_>,
    ability: &AbilityDefinition,
    controller: PlayerId,
    source: &ObjectReference,
    captured: &[TypedValue],
) -> bool {
    let Some(choice) = ability.announcement_mode_choice() else {
        return true;
    };
    let spent = if choice.unchosen.is_some() {
        chosen(query, source, ability)
    } else {
        Vec::new()
    };
    let completing = choice
        .modes
        .iter()
        .filter(|mode| spent.iter().all(|slot| u32::from(*slot) != mode.ordinal))
        .filter(|mode| {
            target_groups_have_completion(&query.legal_target_groups_for_ability(
                ability,
                controller,
                source,
                TargetOfferBindings {
                    observation: super::query::TargetObservation::for_ability(
                        ability, captured, query,
                    ),
                    variables: None,
                    modes: Some(&[ModeId(mode.ordinal)]),
                    choices: None,
                    source_colors: None,
                },
            ))
        })
        .count();
    if choice.allow_repetition {
        completing > 0
    } else {
        completing >= usize::from(choice.minimum)
    }
}

/// The event that records `modes` on the source of a choice. A source that
/// left has no later use of its ability, so it keeps no record. `pending`
/// holds the events that this transaction applies first.
pub(in crate::game) fn record(
    query: RulesQuery<'_>,
    ability: &AbilityDefinition,
    source: &ObjectReference,
    modes: &[ModeId],
    pending: &[MagicEventKind],
) -> Option<MagicEventKind> {
    let history = ability.mode_choice.as_ref()?.unchosen?;
    let ObjectReference::Live(source) = source else {
        return None;
    };
    let object = query.object(*source)?;
    let duration = match history {
        ModeHistory::ThisTurn => Duration::UntilEndOfTurn(TurnIdRef {
            game: query.address().game,
            flow: query.address().flow,
            turn: query.active_flow().turn.turn,
        }),
        ModeHistory::ThisGame => Duration::Permanent,
    };
    let before = pending
        .iter()
        .rev()
        .find_map(|event| {
            if let MagicEventKind::ObjectDesignationsChanged { object, after, .. } = event
                && object == source
            {
                Some(after)
            } else {
                None
            }
        })
        .unwrap_or(&object.designations);
    let mut next = before
        .iter()
        .map(|value| value.id.0)
        .max()
        .unwrap_or(0)
        .max(query.next_transaction().0);
    let mut after = before.clone();
    let key = record_key(query, ability);
    for mode in modes {
        next = next.checked_add(1)?;
        after.push(DesignationState {
            id: DesignationOccurrenceId(next),
            kind: MARKER,
            slot: u16::try_from(mode.0).ok()?,
            value: TypedValue::AbilityDefinition(key),
            source: RulesSource::Object(ObjectReference::Live(*source)),
            created_at: query.next_timestamp(),
            duration: duration.clone(),
        });
    }
    (!modes.is_empty()).then(|| MagicEventKind::ObjectDesignationsChanged {
        object: *source,
        before: before.clone(),
        after,
    })
}

impl MagicEngine {
    /// The modes that this subject may still choose, in printed order.
    pub(in crate::game) fn offered_modes(
        &self,
        subject: super::in_flight::InFlightSubject,
        ability: &AbilityDefinition,
    ) -> Vec<ModeId> {
        use super::in_flight::InFlightSubject;
        let Some(choice) = ability.mode_choice.as_ref() else {
            return Vec::new();
        };
        let all = choice.modes.iter().map(|mode| ModeId(mode.ordinal));
        if choice.maximum_condition.is_some_and(|count| {
            matches!(
                count.test,
                vizier_content_magic::ModeCountTest::PaidTimes(_)
            )
        }) {
            // A paid count grants no permission to choose a mode without
            // legal targets (rules 603.3c and 700.2b).
            return all
                .filter(|mode| {
                    let mut local = crate::state::StackChoices::default();
                    local.modes.push(*mode);
                    target_groups_have_completion(
                        &self.legal_target_groups_for_subject_with_choices(subject, &local),
                    )
                })
                .collect();
        }
        if choice.unchosen.is_none() {
            return all.collect();
        }
        let source = match subject {
            InFlightSubject::ActivatedAbility(activation) => {
                Some(ObjectReference::Live(activation.source))
            }
            InFlightSubject::ResolutionAbility(object) => self
                .rules_query()
                .resolution_ability(object)
                .map(|stack| stack.source.clone()),
            InFlightSubject::Cast(_)
            | InFlightSubject::CastBack(_)
            | InFlightSubject::ResolutionSpell(_)
            | InFlightSubject::SpecialAction(_)
            | InFlightSubject::PlayLand(_)
            | InFlightSubject::TurnUntap(_)
            | InFlightSubject::TriggerPlacement(_)
            | InFlightSubject::ReturnEntry(_)
            | InFlightSubject::TurnBoundary
            | InFlightSubject::OpeningHand
            | InFlightSubject::CombatDamage
            | InFlightSubject::CombatDamageAssignment
            | InFlightSubject::CombatDeclaration => None,
        };
        let spent = source.map_or_else(Vec::new, |source| {
            chosen(self.rules_query(), &source, ability)
        });
        all.filter(|mode| spent.iter().all(|slot| u32::from(*slot) != mode.0))
            .collect()
    }
}
