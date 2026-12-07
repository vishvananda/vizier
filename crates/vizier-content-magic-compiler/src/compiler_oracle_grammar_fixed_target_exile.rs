//! Direct public exile of an announced battlefield target.

use oracle_ir_grammar::model::{
    ir,
    visit::{Visitor, Walk},
};
use vizier_rules::RegionKind;

use crate::{
    AbilityAst, AbilityZone, EffectPrimitive, EffectSpec, ManaColor, NumberExpr,
    TargetSpecComparison, TargetSpecNumericComparison, TargetSpecNumericValue,
    TargetSpecObjectRole, TargetSpecPredicate, ZoneMoveDestination, ZoneMovePlacement,
    ability_spec::{one, spell_effects},
    compiler_triggers,
};

use super::{
    Lowered, activation, color, first_target, is_source_entry, single_target, spell_program,
    target_domain, target_move, without_presentation, zone_triggers,
};

const MECHANIC: &str = "zone.exile_fixed_target";

pub(in crate::compiler::oracle_grammar) fn lower(
    ability: &ir::Ability,
    face_abilities: &[ir::Ability],
) -> Option<Lowered> {
    use ir::{
        Ability, EventZone, ExileVisibility, Instruction, MovementDestination, ObjectKind,
        Operation,
    };

    let ability = without_presentation(ability);
    let (Ability::Spell { announcement, body }
    | Ability::Activated {
        origin: ir::ActivationOrigin::Ordinary,
        announcement,
        body,
        ..
    }
    | Ability::Triggered {
        intervening_if: None,
        limits: ir::TriggerLimits {
            per_turn: None,
            total: None,
        },
        announcement,
        body,
        ..
    }) = ability
    else {
        return None;
    };
    let [
        Instruction::Effect {
            result: ir::ResultId(u32::MAX),
            operation:
                Operation::Move {
                    objects,
                    destination:
                        MovementDestination::Exile {
                            visibility: ExileVisibility::FaceUp,
                            arrival,
                        },
                    qualifiers,
                },
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let target = single_target(announcement)?;
    if !first_target(objects)
        || !target_domain(target, &ObjectKind::Permanent, EventZone::Battlefield)
        || !arrival.counters.is_empty()
        || !arrival.states.is_empty()
        || !qualifiers.is_empty()
    {
        return None;
    }
    let predicate = predicate(target)?;
    let mut links = LinkUse(false);
    face_abilities.walk(&mut links);
    if links.0 {
        return None;
    }
    let targets = vec![one(predicate)];
    let effects = vec![EffectSpec::Primitive(EffectPrimitive::MoveTarget(
        ZoneMoveDestination::SharedRegion {
            region: RegionKind::Exile,
            placement: ZoneMovePlacement::Top,
        }
        .into(),
    ))];
    let (ast, syntax) = match ability {
        Ability::Spell { .. } => (
            spell_effects(targets, effects, None),
            "spell.exile_fixed_target",
        ),
        Ability::Activated { cost, limits, .. } => {
            let (activation, additional) = activation::fixed_cost(cost, limits)?;
            (
                AbilityAst::ActivatedEffects {
                    activation,
                    additional_costs: additional.into_iter().collect(),
                    targets,
                    mode_choice: None,
                    effects,
                    duration: None,
                },
                "activated.exile_fixed_target",
            )
        }
        Ability::Triggered { event, .. } => {
            let (from, to, syntax) = if is_source_entry(event) {
                (
                    None,
                    AbilityZone::Battlefield,
                    "trigger.source_enters_exile_fixed_target",
                )
            } else if zone_triggers::is_source_death(event) {
                (
                    Some(AbilityZone::Battlefield),
                    AbilityZone::Graveyard,
                    "trigger.source_dies_exile_fixed_target",
                )
            } else {
                return None;
            };
            let mut ast =
                compiler_triggers::source_zone_change_effects_ast(from, Some(to), effects);
            let AbilityAst::TriggeredEffects {
                targets: selected, ..
            } = &mut ast
            else {
                return None;
            };
            *selected = targets;
            (ast, syntax)
        }
        _ => return None,
    };
    Some((ast, syntax, MECHANIC))
}

fn predicate(target: &ir::TargetSpec) -> Option<TargetSpecPredicate> {
    use ir::ObjectFilter as Filter;
    match &target.filter {
        property @ Filter::Property { .. } => return numeric(Vec::new(), property),
        Filter::AllOf(terms) => {
            if let [kind, property @ Filter::Property { .. }]
            | [property @ Filter::Property { .. }, kind] = terms.as_slice()
            {
                return numeric(vec![target_move::type_filter(kind)?], property);
            }
        }
        Filter::AnyOf(terms) if terms.len() >= 2 => {
            if let Some(colors) = terms.iter().map(chromatic).collect::<Option<Vec<_>>>() {
                return Some(TargetSpecPredicate::PermanentColors(colors));
            }
            if let Some(union) = types_and_subtypes(terms) {
                return Some(union);
            }
        }
        Filter::Color(_) => {
            return Some(TargetSpecPredicate::PermanentColor(chromatic(
                &target.filter,
            )?));
        }
        _ => {}
    }
    spell_program::creature_filter(target)
        .or_else(|| target_move::destruction_filter(&target.filter))
}

pub(super) fn numeric(
    required_types: Vec<crate::PermanentType>,
    filter: &ir::ObjectFilter,
) -> Option<TargetSpecPredicate> {
    use ir::{Comparison, Expr::Constant, NumberTest, ObjectFilter, Property};
    let ObjectFilter::Property {
        property,
        test:
            NumberTest::Compare {
                comparison,
                value: Constant(operand),
            },
    } = filter
    else {
        return None;
    };
    let value = match property {
        Property::ManaValue => TargetSpecNumericValue::ManaValue,
        Property::Power if required_types.as_slice() == [crate::PermanentType::Creature] => {
            TargetSpecNumericValue::Power
        }
        _ => return None,
    };
    let comparison = match comparison {
        Comparison::Equal => TargetSpecComparison::Equal,
        Comparison::Less => TargetSpecComparison::LessThan,
        Comparison::LessOrEqual => TargetSpecComparison::LessThanOrEqual,
        Comparison::GreaterOrEqual => TargetSpecComparison::GreaterThanOrEqual,
        _ => return None,
    };
    Some(TargetSpecPredicate::ObjectNumericComparison(
        TargetSpecNumericComparison {
            role: TargetSpecObjectRole::Permanent,
            required_types,
            value,
            comparison,
            operand: NumberExpr::Constant(*operand),
        },
    ))
}

fn chromatic(filter: &ir::ObjectFilter) -> Option<ManaColor> {
    let ir::ObjectFilter::Color(value) = filter else {
        return None;
    };
    color(value).filter(|color| *color != ManaColor::Colorless)
}

pub(super) fn types_and_subtypes(terms: &[ir::ObjectFilter]) -> Option<TargetSpecPredicate> {
    let mut card_types = Vec::new();
    let mut subtypes = Vec::new();
    for term in terms {
        match term {
            ir::ObjectFilter::CardType(kind) => card_types.push(target_move::permanent_type(kind)?),
            ir::ObjectFilter::Subtype(kind) => subtypes.push(target_move::permanent_subtype(kind)?),
            _ => return None,
        }
    }
    (!card_types.is_empty() && !subtypes.is_empty()).then_some(
        TargetSpecPredicate::PermanentTypesOrSubtypes {
            card_types,
            subtypes,
        },
    )
}

struct LinkUse(bool);

impl Visitor for LinkUse {
    fn ability(&mut self, _: &ir::Ability) -> bool {
        !self.0
    }

    fn object_ref(&mut self, reference: &ir::ObjectRef) -> bool {
        self.0 |= matches!(reference, ir::ObjectRef::LastLinkedExile { .. });
        !self.0
    }

    fn object_filter(&mut self, filter: &ir::ObjectFilter) -> bool {
        self.0 |= matches!(
            filter,
            ir::ObjectFilter::ExiledWith(_)
                | ir::ObjectFilter::Property {
                    property: ir::Property::ExiledCount,
                    ..
                }
        );
        !self.0
    }

    fn expr(&mut self, value: &ir::Expr) -> bool {
        self.0 |= matches!(
            value,
            ir::Expr::ObjectProperty {
                property: ir::Property::ExiledCount,
                ..
            }
        );
        !self.0
    }
}
