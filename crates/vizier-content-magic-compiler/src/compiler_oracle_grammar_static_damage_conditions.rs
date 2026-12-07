//! Static replacements gated by the source's combat or tapped state.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use super::super::{Lowered, single_operation};
use super::{any_damage_source, permanent_damage_source};
use crate::{
    EffectSpec, StaticDamageCondition, StaticDamageOutcome, StaticDamageRecipient,
    StaticDamageSource,
};
use ir::{
    DamageRecipients, ObjectFilter as Filter, ObjectRef::Source, Operation,
    PlayerRef::AbilityController, PlayerSet,
};

pub(in super::super) fn conditional_interception(
    condition: &ir::Condition,
    abilities: &[ir::Ability],
) -> Option<Lowered> {
    let ir::Condition::ObjectMatches {
        object: Source,
        filter,
    } = condition
    else {
        return None;
    };
    let [
        ir::Ability::Replacement {
            active: ir::ReplacementActive::Battlefield,
            event: ir::ReplacementEvent::Damage(event),
            body,
        },
    ] = abilities
    else {
        return None;
    };
    if !matches!(event.kind, ir::DamageKind::Any)
        || !matches!(event.grouping, ir::DamageGrouping::SourceRecipient)
        || event.subject != ir::DamageSubject::Recipient
    {
        return None;
    }

    let qualified_source = |filter| match &event.source_kind {
        ir::ObjectKind::Any => any_damage_source(filter),
        ir::ObjectKind::Permanent => permanent_damage_source(filter),
        _ => None,
    };
    let (source, recipient, condition, outcome) =
        match (filter, single_operation(body)?, &event.recipients) {
            (
                Filter::Attacking,
                Operation::ModifyEvent {
                    change: ir::EventChange::PreventDamage(ir::DamagePrevention::All),
                },
                DamageRecipients::Objects(recipients),
            ) if source_or_banded_creature(recipients) => (
                qualified_source(&event.sources)?,
                StaticDamageRecipient::SourceAndCreaturesBandedWithSource,
                StaticDamageCondition::SourceAttacking,
                StaticDamageOutcome::Prevent,
            ),
            (
                Filter::Not(excluded),
                Operation::ModifyEvent {
                    change:
                        ir::EventChange::RedirectDamage {
                            recipients: redirect,
                            amount: ir::DamageRedirectAmount::All,
                        },
                },
                DamageRecipients::Players(PlayerSet::One(AbilityController)),
            ) if matches!(excluded.as_ref(), Filter::Tapped)
                && matches!(
                    redirect,
                    ir::Recipients::Objects(ir::ObjectSet::One(Source))
                ) =>
            {
                (
                    if matches!(event.source_kind, ir::ObjectKind::Permanent)
                        && is_unblocked_creature(&event.sources)
                    {
                        StaticDamageSource::UnblockedCreature
                    } else {
                        qualified_source(&event.sources)?
                    },
                    StaticDamageRecipient::Controller,
                    StaticDamageCondition::SourceUntapped,
                    StaticDamageOutcome::RedirectToSource,
                )
            }
            _ => return None,
        };
    Some(crate::compiler_static_damage::interception(
        EffectSpec::StaticDamageInterception {
            source,
            recipient,
            condition,
            outcome,
        },
    ))
}

fn source_or_banded_creature(recipients: &Filter) -> bool {
    let Filter::AnyOf(parts) = recipients else {
        return false;
    };
    let ([Filter::SameObject(Source), Filter::AllOf(banded)]
    | [Filter::AllOf(banded), Filter::SameObject(Source)]) = parts.as_slice()
    else {
        return false;
    };
    matches!(
        banded.as_slice(),
        [
            Filter::CardType(CardType::Creature),
            Filter::BandedWith(Source)
        ] | [
            Filter::BandedWith(Source),
            Filter::CardType(CardType::Creature)
        ]
    )
}

fn is_unblocked_creature(source: &Filter) -> bool {
    let Filter::AllOf(parts) = source else {
        return false;
    };
    matches!(
        parts.as_slice(),
        [
            Filter::CardType(CardType::Creature),
            Filter::State(ir::ObjectState::Unblocked)
        ] | [
            Filter::State(ir::ObjectState::Unblocked),
            Filter::CardType(CardType::Creature)
        ]
    )
}
