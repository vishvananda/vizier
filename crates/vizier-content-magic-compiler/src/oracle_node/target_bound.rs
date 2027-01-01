//! A computed bound of a target's object predicate. The target is chosen
//! before the body has a register, so the bound cannot be a value of the
//! body. It is the X that the ability announces (rules 107.3a and 601.2b), or
//! a read-only program of the source and its controller, or a number that
//! the event keeps. The engine reads it
//! when the target is chosen and again when it checks the target as the
//! ability resolves (rules 601.2c and 608.2b), once for all candidates.
//!
//! Work: one walk of the expression and one lowering of it, linear in its
//! nodes.

use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::visit::{Visitor, Walk};
use vizier_content_magic::StaticContributionValue;
use vizier_rules::{ObjectNumber, ProgramKind};

use super::bindings::{Bindings, Resolution, Scope};
use super::context::{Lowered, Lowering, NodeCapability};
use super::filter_number::Bound;
use super::values;
use crate::gather::Gather as _;

/// A permanent can look back at its own spell's payment (rule 400.7d).
/// Store the measure at entry, before selecting targets. An activation's
/// payment and a cast observer's event subject are different bindings.
pub(super) fn entry_payment(
    lowering: &mut Lowering,
    scope: &Scope,
    test: &ir::NumberTest,
) -> Lowered<Option<Bound>> {
    use ir::SpentManaAggregation::{Count, DistinctColors, MaximumPerColor};
    let ir::NumberTest::Compare {
        comparison: ir::Comparison::LessOrEqual,
        value:
            ir::Expr::ManaSpent {
                object: ir::ObjectRef::Source,
                filter:
                    ir::SpentManaFilter {
                        colors: None,
                        snow: false,
                    },
                aggregation,
            },
    } = test
    else {
        return Ok(None);
    };
    if !scope.source_entry || scope.resolution != Resolution::Triggered {
        return Ok(None);
    }
    let measure = match aggregation {
        Count => crate::TriggerCapture::SpellManaSpent,
        DistinctColors => crate::TriggerCapture::SpellColorsSpent,
        MaximumPerColor => return Ok(None),
    };
    if lowering.spell_measure.is_some_and(|old| old != measure) {
        return Err(lowering.refuse(
            "NumberTest",
            test,
            NodeCapability::Engine("two measures of one entry payment"),
        ));
    }
    lowering.spell_measure = Some(measure);
    Ok(Some(Bound::Captured))
}

/// The bound of a target's comparison with `value`.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    value: &ir::Expr,
) -> Lowered<Bound> {
    if matches!(value, ir::Expr::AnnouncedX) {
        if scope.variable_x {
            return Ok(Bound::Announced);
        }
        return Err(refuse(
            lowering,
            value,
            "target bound by an X that the ability does not announce",
        ));
    }
    // The first captured number of a reflexive ability (rule 603.12).
    if lowering
        .lifting
        .as_ref()
        .is_some_and(|lifting| lifting.numbers.is_empty())
        && super::receipt_value::read(lowering, scope, value).is_some()
    {
        return Ok(Bound::Captured);
    }
    if let Some(value) = lowering.trial(|lowering| counted(lowering, value)) {
        return Ok(Bound::Counted(Box::new(value)));
    }
    if let Some(number) = event_object_number(scope, value) {
        return Ok(Bound::EventObject(number));
    }
    let mut operands = Operands::default();
    value.walk(&mut operands);
    let gap = if operands.announced {
        "arithmetic on the announced X in a target bound"
    } else if operands.event {
        "target bound read from the triggering event"
    } else if operands.target {
        "target bound read from another target"
    } else if operands.earlier {
        "target bound read from an earlier instruction"
    } else {
        "target bound that a read of the source and its controller does not give"
    };
    Err(refuse(lowering, value, gap))
}

/// "That spell's mana value": a number of the object of the event. The read
/// makes the trigger store that object, which the target's check then takes
/// from the ability (rules 603.7c and 608.2h).
fn event_object_number(scope: &mut Scope, value: &ir::Expr) -> Option<ObjectNumber> {
    let ir::Expr::ObjectProperty {
        object,
        property,
        information: ir::Information::CurrentOrLastKnown,
    } = value
    else {
        return None;
    };
    if !matches!(object, ir::ObjectRef::EventSubject) || scope.resolution != Resolution::Triggered {
        return None;
    }
    let number = if matches!(property, ir::Property::ManaValue) {
        ObjectNumber::ManaValue
    } else if matches!(property, ir::Property::Power) {
        ObjectNumber::Power
    } else if matches!(property, ir::Property::Toughness) {
        ObjectNumber::Toughness
    } else {
        return None;
    };
    if scope.subject_role.observes_spell() {
        super::event_subject::cast_spell(scope);
    } else {
        super::object_refs::event_object(scope, object)?;
    }
    Some(number)
}

fn refuse(lowering: &mut Lowering, value: &ir::Expr, gap: &'static str) -> super::context::Refused {
    lowering.field("value", |lowering| {
        lowering.refuse("Expr", value, NodeCapability::Engine(gap))
    })
}

/// The read-only program of the source and its controller that leaves the
/// value in one register.
pub(super) fn counted(
    lowering: &mut Lowering,
    value: &ir::Expr,
) -> Lowered<StaticContributionValue<vizier_rules::Program>> {
    read(lowering, value, false)
}

/// The program of the number that a text states for its X.
pub(super) fn stated(
    lowering: &mut Lowering,
    value: &ir::Expr,
) -> Lowered<StaticContributionValue<vizier_rules::Program>> {
    read(lowering, value, true)
}

fn read(
    lowering: &mut Lowering,
    value: &ir::Expr,
    stated_x: bool,
) -> Lowered<StaticContributionValue<vizier_rules::Program>> {
    let mut scope = Scope {
        stated_x,
        ..Scope::default()
    };
    scope.emitter.read_only();
    scope.bindings = Bindings::with_source();
    let source = scope.source_object();
    let controller = scope.controller();
    let register = values::lower_int(lowering, &mut scope, value)?;
    let program = scope.emitter.finish(ProgramKind::TriggerCondition);
    let expected = source.into_iter().chain([controller]).gather::<Vec<_>>();
    // The engine reads the program after every layer, as it does the rules
    // that it asks at a declaration.
    if program.parameters != expected || !vizier_content_magic::guards_declared_rule(&program) {
        return Err(lowering.refuse("Expr", value, NodeCapability::Slot("target bound")));
    }
    Ok(StaticContributionValue {
        program,
        register: register.index,
    })
}

/// What a value reads that the program of a target bound cannot.
#[derive(Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is one kind of value that the program cannot read"
)]
struct Operands {
    announced: bool,
    event: bool,
    target: bool,
    earlier: bool,
}

impl Visitor for Operands {
    fn expr(&mut self, expr: &ir::Expr) -> bool {
        self.announced |= matches!(expr, ir::Expr::AnnouncedX);
        self.event |= matches!(expr, ir::Expr::EventAmount);
        self.earlier |= matches!(expr, ir::Expr::BoundValue(..) | ir::Expr::Performed(..));
        true
    }

    fn object_ref(&mut self, object: &ir::ObjectRef) -> bool {
        self.event |= matches!(
            object,
            ir::ObjectRef::EventSubject
                | ir::ObjectRef::EventOther
                | ir::ObjectRef::EventStackObject
                | ir::ObjectRef::EventDestination
        );
        self.target |= matches!(object, ir::ObjectRef::Target { .. });
        self.earlier |= matches!(object, ir::ObjectRef::Result { .. });
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{TargetSpecPredicate, TargetSpecPredicateInput, TriggerCapture};

    fn target(aggregation: &str) -> ir::Announcement {
        serde_json::from_value(serde_json::json!({
            "modes":null, "targets":[{
                "chooser":null, "constraints":[], "distribute":null, "players":null, "slot":0,
                "count":{"Exactly":{"kind":"Constant","args":1}},
                "kind":{"Object":{"kind":"Permanent","zones":["Battlefield"]}},
                "filter":{"kind":"Property","args":{
                    "property":"ManaValue","test":{"kind":"Compare","args":{
                        "comparison":"LessOrEqual","value":{"kind":"ManaSpent","args":{
                            "object":{"kind":"Source"},"filter":{"colors":null,"snow":false},
                            "aggregation":aggregation
                        }}
                    }}
                }}
            }]
        }))
        .unwrap()
    }

    #[test]
    fn entry_mana_limits_bind_only_the_requested_measure() {
        for (aggregation, measure) in [
            ("Count", TriggerCapture::SpellManaSpent),
            ("DistinctColors", TriggerCapture::SpellColorsSpent),
        ] {
            let mut lowering = Lowering::default();
            let mut scope = Scope {
                resolution: Resolution::Triggered,
                source_entry: true,
                ..Scope::default()
            };
            let targets = super::super::targets::lower_announcement(
                &mut lowering,
                &mut scope,
                &target(aggregation),
                false,
            )
            .unwrap();
            assert_eq!(lowering.spell_measure, Some(measure));
            assert!(
                matches!(&targets[0].predicate, TargetSpecPredicate::ObjectMatching {
                inputs, ..
            } if inputs == &[TargetSpecPredicateInput::EventAmount])
            );
        }
    }

    #[test]
    fn entry_mana_limit_refuses_another_event_or_mixed_measures() {
        let mut scope = Scope {
            resolution: Resolution::Triggered,
            ..Scope::default()
        };
        let mut lowering = Lowering::default();
        assert!(
            super::super::targets::lower_announcement(
                &mut lowering,
                &mut scope,
                &target("Count"),
                false,
            )
            .is_err()
        );
        assert_eq!(lowering.spell_measure, None);
        let mut scope = Scope {
            resolution: Resolution::Triggered,
            source_entry: true,
            ..Scope::default()
        };
        lowering.spell_measure = Some(TriggerCapture::SpellColorsSpent);
        assert!(
            super::super::targets::lower_announcement(
                &mut lowering,
                &mut scope,
                &target("Count"),
                false,
            )
            .is_err()
        );
        assert_eq!(
            lowering.spell_measure,
            Some(TriggerCapture::SpellColorsSpent)
        );
    }
}
