//! Compose disjoint source events using the ordinary trigger lowerers.

use oracle_ir_grammar::model::ir;

use crate::{
    AbilityAst, AbilityZone, EffectPrimitive, EffectRecipient, EffectSpec, NumberExpr,
    PermanentType, TriggerEventKind, TriggerPlayer, TriggerSubject,
};

use super::{Lowered, Source, aura, zone_triggers};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum SourceEvent {
    Entry,
    Attack,
    Death,
    Departure,
}

impl SourceEvent {
    pub(super) fn classify(event: &ir::EventSpec) -> Option<Self> {
        if super::is_source_entry(event) {
            Some(Self::Entry)
        } else if super::is_source_attack(event) {
            Some(Self::Attack)
        } else if zone_triggers::is_source_death(event) {
            Some(Self::Death)
        } else if matches!(
            event,
            ir::EventSpec::Object {
                event: ir::ObjectEvent::LeavesBattlefield,
                objects: ir::ObjectFilter::SameObject(ir::ObjectRef::Source),
            }
        ) {
            Some(Self::Departure)
        } else {
            None
        }
    }

    pub(super) fn zones(self) -> Option<(Option<AbilityZone>, Option<AbilityZone>)> {
        match self {
            Self::Entry => Some((None, Some(AbilityZone::Battlefield))),
            Self::Death => Some((Some(AbilityZone::Battlefield), Some(AbilityZone::Graveyard))),
            Self::Departure => Some((Some(AbilityZone::Battlefield), None)),
            Self::Attack => None,
        }
    }

    fn observes(self, ast: &AbilityAst) -> bool {
        let AbilityAst::TriggeredEffects { trigger, .. } = ast else {
            return false;
        };
        if trigger.subject != TriggerSubject::Source || !trigger.additional_events.is_empty() {
            return false;
        }
        match self.zones() {
            Some(zones) => {
                trigger.event == TriggerEventKind::ZoneChange
                    && (trigger.from_zone, trigger.to_zone) == zones
            }
            None => {
                trigger.event == TriggerEventKind::AttackersDeclared
                    && trigger.from_zone.is_none()
                    && trigger.to_zone.is_none()
            }
        }
    }
}

pub(in crate::compiler::oracle_grammar) fn lower(
    ability: &ir::Ability,
    equipment: bool,
    aura_host: Option<aura::Host>,
    source_type: Option<PermanentType>,
    source: Source<'_>,
) -> Option<Vec<Lowered>> {
    let ir::Ability::Triggered {
        event: ir::EventSpec::AnyOf(arms),
        limits: ir::TriggerLimits {
            per_turn: None,
            total: None,
        },
        ..
    } = super::without_presentation(ability)
    else {
        return None;
    };
    let mut events = arms
        .iter()
        .map(|event| Some((SourceEvent::classify(event)?, event)))
        .collect::<Option<Vec<_>>>()?;
    events.sort_unstable_by_key(|(kind, _)| *kind);
    if events.len() < 2
        || events.windows(2).any(|pair| {
            let first = pair[0].0;
            let second = pair[1].0;
            first == second || (first == SourceEvent::Death && second == SourceEvent::Departure)
        })
    {
        return None;
    }

    // Each branch goes through the same announcement, event, and body lowering
    // as a standalone trigger. The face retains one printed ability ordinal.
    events
        .into_iter()
        .map(|(kind, arm)| {
            let branch = with_event(ability.clone(), arm.clone())?;
            let [lowered]: [Lowered; 1] =
                super::ability(&branch, equipment, aura_host, source_type, source)?
                    .try_into()
                    .ok()?;
            kind.observes(&lowered.0).then_some(lowered)
        })
        .collect()
}

fn with_event(mut ability: ir::Ability, event: ir::EventSpec) -> Option<ir::Ability> {
    let mut inner = &mut ability;
    while let ir::Ability::WithPresentation { ability, .. } = inner {
        inner = ability.as_mut();
    }
    let ir::Ability::Triggered { event: branch, .. } = inner else {
        return None;
    };
    *branch = event;
    Some(ability)
}

pub(super) fn controller_action(
    event: &ir::EventSpec,
    operation: &ir::Operation,
) -> Option<Lowered> {
    use ir::{Expr::Constant, Operation, PlayerRef::AbilityController, PlayerSet::One};
    let event = SourceEvent::classify(event)?;
    let (effect, mechanic) = match operation {
        Operation::Draw {
            players: One(AbilityController),
            amount: Constant(count),
        } => (
            EffectSpec::TriggerPlayerDraw {
                player: TriggerPlayer::AbilityController,
                count: u32::from(super::spell_program::bounded_count(*count)?),
            },
            "trigger.source_card_flow_draw",
        ),
        Operation::Mill {
            players: One(AbilityController),
            amount: Constant(count),
        } => (
            EffectSpec::Primitive(EffectPrimitive::Mill {
                count: NumberExpr::Constant(i64::from(super::spell_program::bounded_count(
                    *count,
                )?)),
                recipient: EffectRecipient::AbilityController,
            }),
            "trigger.source_card_flow_mill",
        ),
        Operation::Surveil {
            players: One(AbilityController),
            amount: Constant(count),
        } => (
            crate::compiler_ordered_zones::surveil::effect(super::spell_program::bounded_count(
                *count,
            )?),
            "trigger.source_card_flow_surveil",
        ),
        Operation::Scry {
            players: One(AbilityController),
            amount: Constant(count),
        } => (
            crate::compiler_ordered_zones::scry_effect(super::spell_program::bounded_count(
                *count,
            )?),
            "trigger.source_card_flow_scry",
        ),
        Operation::GainLife {
            players: One(AbilityController),
            amount: Constant(count),
        } => (
            EffectSpec::TriggerPlayerChange {
                effect: crate::TriggerEffect::GainLife {
                    player: TriggerPlayer::AbilityController,
                    amount: i64::from(super::spell_program::bounded_count(*count)?),
                },
            },
            "trigger.source_event_gain_life",
        ),
        _ => return None,
    };
    let ability = if let Some((from, to)) = event.zones() {
        crate::compiler_triggers::source_zone_change_effect_ast(from, to, effect)
    } else {
        crate::compiler_ordered_zones::source_attack(effect)
    };
    Some((ability, mechanic, mechanic))
}
