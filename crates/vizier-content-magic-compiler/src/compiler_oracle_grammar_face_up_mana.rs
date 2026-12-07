//! Turn-face-up triggers that add a chosen color of turn-lived mana.
use std::collections::BTreeSet;

use oracle_ir_grammar::model::ir;

use crate::{
    AbilityAst, EffectSpec, ManaColor, SourceTapCondition, TriggerActivationCostFilter,
    TriggerActivationKindFilter, TriggerControllerScope, TriggerEffect, TriggerEventKind,
    TriggerSpec, TriggerSubject, ZoneChangeReasonFilter,
};

use super::{Lowered, single_operation, unannounced};

pub(super) fn lower(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    if !matches!(
        event,
        ir::EventSpec::Object {
            event: ir::ObjectEvent::TurnsFaceUp,
            objects: ir::ObjectFilter::SameObject(ir::ObjectRef::Source),
        }
    ) || !unannounced(announcement)
    {
        return None;
    }
    let ir::Operation::AddMana {
        players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        mana:
            ir::ManaProduction::Repeat {
                amount: ir::Expr::Constant(2),
                choice: ir::ManaChoiceTiming::Once,
                production,
            },
        restriction: Some(ir::ManaUse::Persists(ir::Duration::EndOfTurn)),
    } = single_operation(body)?
    else {
        return None;
    };
    let ir::ManaProduction::ChooseOne(options) = production.as_ref() else {
        return None;
    };
    let colors = options
        .iter()
        .map(|option| {
            let ir::ManaProduction::Amount {
                color,
                amount: ir::Expr::Constant(1),
            } = option
            else {
                return None;
            };
            super::super::color(color)
        })
        .collect::<Option<BTreeSet<_>>>()?;
    let expected = ManaColor::ALL.into_iter().collect::<BTreeSet<_>>();
    if options.len() != ManaColor::ALL.len() || colors != expected {
        return None;
    }
    let trigger = TriggerSpec {
        event: TriggerEventKind::TurnsFaceUp,
        additional_events: Vec::new(),
        step: None,
        source_tap_condition: SourceTapCondition::Any,
        activation_cost_filter: TriggerActivationCostFilter::Any,
        activation_kind_filter: TriggerActivationKindFilter::Any,
        intervening_condition: None,
        from_zone: None,
        to_zone: None,
        zone_change_reason: ZoneChangeReasonFilter::Any,
        object_filter: None,
        controller_scope: TriggerControllerScope::SourceController,
        exclude_source: false,
        subject: TriggerSubject::Source,
        observation_condition: None,
        resolution_payment: None,
        resolution_sacrifice: None,
    };
    Some((
        AbilityAst::TriggeredEffects {
            trigger: Box::new(trigger),
            active_zones: vec![crate::AbilityZone::Battlefield],
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![EffectSpec::TriggerPlayerChange {
                effect: TriggerEffect::AddManaChoosingColorUntilEndOfTurn {
                    player: crate::TriggerPlayer::AbilityController,
                    amount: 2,
                },
            }],
            duration: None,
        },
        "trigger.face_up_turn_lived_mana",
        "trigger.face_up_choose_color_turn_lived_mana",
    ))
}
