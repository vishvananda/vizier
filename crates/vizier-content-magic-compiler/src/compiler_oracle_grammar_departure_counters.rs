//! Fixed source placement after a permanent dies or is sacrificed.

use oracle_ir_grammar::model::ir::{
    self, EventZone, ObjectFilter as Filter, PlayerRef::AbilityController, PlayerSet,
};

use super::super::{
    Lowered, Source, single_operation, target_move, unannounced, without_presentation,
};
use crate::{
    AbilityAst, AbilityZone, EffectRecipient, EffectSpec, TargetSpecPredicate,
    TriggerControllerScope, TriggerSubject, ZoneChangeReasonFilter,
};

pub(in crate::compiler::oracle_grammar::lowering) fn lower(
    ability: &ir::Ability,
    source: Source<'_>,
) -> Option<Lowered> {
    let ir::Ability::Triggered {
        event,
        intervening_if: None,
        limits: ir::TriggerLimits {
            per_turn: None,
            total: None,
        },
        announcement,
        body,
    } = without_presentation(ability)
    else {
        return None;
    };
    if !unannounced(announcement) {
        return None;
    }
    place_counters(event, single_operation(body)?, source)
}

pub(in crate::compiler::oracle_grammar::lowering) fn place_counters(
    event: &ir::EventSpec,
    operation: &ir::Operation,
    source: Source<'_>,
) -> Option<Lowered> {
    if source.label.is_some() {
        return None;
    }
    let (objects, kind, amount) = super::fixed_object_placement_operands(operation)?;
    if !matches!(objects, ir::ObjectSet::One(ir::ObjectRef::Source)) {
        return None;
    }
    let kind = super::counter(kind).or_else(|| super::layer_six_keyword_counter(kind))?;
    let ast = observe(event, super::effect(kind, amount, EffectRecipient::Source))?;
    let syntax = match super::source_name_style(source) {
        super::SourceNameStyle::Generic => "trigger.departure_source_counter",
        super::SourceNameStyle::Full => "trigger.departure_source_counter_named",
        super::SourceNameStyle::Short => "trigger.departure_source_counter_short_named",
    };
    Some((ast, syntax, "trigger.departure_source_counters"))
}

pub(in crate::compiler::oracle_grammar::lowering) fn draw(
    event: &ir::EventSpec,
    operation: &ir::Operation,
) -> Option<Lowered> {
    let effect = super::super::draw_triggers::mandatory_controller_draw(operation)?;
    let ast = observe(event, effect)?;
    Some((
        ast,
        "trigger.death_observer_draw",
        "trigger.death_observer_draw",
    ))
}

fn observe(event: &ir::EventSpec, effect: EffectSpec) -> Option<AbilityAst> {
    let observation = Observation::from_event(event)?;
    let mut ast = crate::compiler_triggers::source_zone_change_effect_ast(
        Some(AbilityZone::Battlefield),
        observation.destination,
        effect,
    );
    let AbilityAst::TriggeredEffects { trigger, .. } = &mut ast else {
        return None;
    };
    trigger.subject = TriggerSubject::Any;
    trigger.zone_change_reason = observation.reason;
    trigger.controller_scope = observation.controller;
    trigger.exclude_source = observation.exclude_source;
    trigger.object_filter = Some(observation.filter);
    Some(ast)
}

struct Observation {
    destination: Option<AbilityZone>,
    reason: ZoneChangeReasonFilter,
    controller: TriggerControllerScope,
    exclude_source: bool,
    filter: TargetSpecPredicate,
}

impl Observation {
    fn from_event(event: &ir::EventSpec) -> Option<Self> {
        use TriggerControllerScope::{Any, OpponentOfSourceController, SourceController};

        let (objects, destination, reason, mut controller) = match event {
            ir::EventSpec::ZoneChange {
                from: Some(EventZone::Battlefield),
                to: EventZone::Graveyard,
                objects,
            } => (
                objects,
                Some(AbilityZone::Graveyard),
                ZoneChangeReasonFilter::Any,
                Any,
            ),
            ir::EventSpec::Player {
                event: ir::PlayerEvent::Sacrifices,
                players: PlayerSet::One(AbilityController),
                objects: Some(objects),
            } => {
                // The departure reason survives a replacement of the graveyard destination.
                (
                    objects,
                    None,
                    ZoneChangeReasonFilter::Sacrifice,
                    SourceController,
                )
            }
            _ => return None,
        };
        let filters = match objects {
            Filter::AllOf(filters) => filters.as_slice(),
            object => std::slice::from_ref(object),
        };
        let mut exclude_source = false;
        let mut object_filter = None;
        for filter in filters {
            match filter {
                Filter::OwnedBy(PlayerSet::All) if destination.is_some() => {}
                Filter::ControlledBy(players) if controller == Any => {
                    controller = match players {
                        PlayerSet::One(AbilityController) => SourceController,
                        PlayerSet::OpponentsOf(AbilityController) => OpponentOfSourceController,
                        _ => return None,
                    };
                }
                Filter::Not(excluded)
                    if !exclude_source
                        && matches!(
                            excluded.as_ref(),
                            Filter::SameObject(ir::ObjectRef::Source)
                        ) =>
                {
                    exclude_source = true;
                }
                filter if object_filter.is_none() => {
                    object_filter = Some(match filter {
                        Filter::Any => TargetSpecPredicate::Permanent,
                        Filter::Subtype(subtype) => TargetSpecPredicate::PermanentSubtype(
                            target_move::permanent_subtype(subtype)?,
                        ),
                        filter => TargetSpecPredicate::PermanentTypes(
                            target_move::permanent_type_alternatives(filter)?,
                        ),
                    });
                }
                _ => return None,
            }
        }
        Some(Self {
            destination,
            reason,
            controller,
            exclude_source,
            filter: object_filter.unwrap_or(TargetSpecPredicate::Permanent),
        })
    }
}
