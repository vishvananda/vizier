//! Actual payment of the resolving spell or activation (rules 601.2h, 602.2b and 609.4b).
use oracle_ir_grammar::model::ir;
use vizier_rules::{
    CONVOKERS_SELECTOR, Capability, MAXIMUM_BOUNDED_ITEMS, Operation,
    PERMANENT_DISTINCT_COLORS_SELECTOR, QueryKind, Register, SNOW_MANA_SPENT_SELECTOR,
    SelectorKind, TOTAL_MANA_SPENT_SELECTOR, ValueType,
};

use super::bindings::{Resolution, Scope};
use super::context::{Lowered, Lowering, NodeCapability};

pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    expr: &ir::Expr,
) -> Lowered<Register> {
    use ir::SpentManaAggregation::{Count, DistinctColors, MaximumPerColor};
    let ir::Expr::ManaSpent {
        object,
        filter: ir::SpentManaFilter { colors, snow },
        aggregation,
    } = expr
    else {
        return Err(lowering.refuse("Expr", expr, NodeCapability::Slot("spent mana")));
    };
    if matches!(object, ir::ObjectRef::Target { .. })
        && matches!(aggregation, Count)
        && colors.is_none()
        && !*snow
    {
        return target_total(lowering, scope, expr, object);
    }
    if !matches!(object, ir::ObjectRef::Source) {
        return Err(lowering.refuse(
            "Expr",
            expr,
            NodeCapability::Binding("spell payment of another object"),
        ));
    }
    // A permanent reads the record of the spell that it was (rule 400.7d). As
    // it enters, that spell is still resolving (rule 614.12), also for a
    // condition of the entry.
    let permanent = match scope.resolution {
        Resolution::Other if scope.entering_source => false,
        Resolution::Spell => false,
        Resolution::Triggered => true,
        Resolution::Activated
            if matches!(aggregation, DistinctColors) && colors.is_none() && !*snow =>
        {
            scope.emitter.require(Capability::StateQuery);
            let out = scope.emitter.register(ValueType::Int);
            scope.emitter.push(Operation::Query {
                out,
                kind: QueryKind::ActivationManaColorsSpent,
                inputs: Vec::new(),
            });
            return Ok(out);
        }
        Resolution::Activated => {
            return Err(lowering.refuse(
                "Expr",
                expr,
                NodeCapability::Engine("mana spent to activate an ability"),
            ));
        }
        Resolution::Other => {
            return Err(lowering.refuse(
                "Expr",
                expr,
                NodeCapability::Engine("casting payment outside a frame of one ability"),
            ));
        }
    };
    let (kind, inputs) = match (aggregation, colors.as_deref()) {
        // "For each {S} spent to cast this spell" (rule 107.4h).
        (Count, None) if *snow => (
            QueryKind::SpellManaSpent,
            vec![scope.emitter.constant(SNOW_MANA_SPENT_SELECTOR)],
        ),
        (Count | DistinctColors | MaximumPerColor, _) if *snow => {
            return Err(lowering.refuse("Expr", expr, NodeCapability::Slot("snow mana filter")));
        }
        (DistinctColors, None) => (QueryKind::SpellManaColorsSpent, Vec::new()),
        (MaximumPerColor, None) => (QueryKind::SpellManaSpent, vec![scope.emitter.constant(0)]),
        (Count, None) => (
            QueryKind::SpellManaSpent,
            vec![scope.emitter.constant(TOTAL_MANA_SPENT_SELECTOR)],
        ),
        (Count, Some([color])) => {
            // A zero mask requests the maximum of the five colors. It
            // cannot encode either colorless mana or a total of all types.
            let Some(color) = lowering.field("filter", |lowering| {
                super::vocabulary::color(lowering, color)
            })?
            else {
                return Err(lowering.refuse(
                    "Expr",
                    expr,
                    NodeCapability::Slot("colorless payment"),
                ));
            };
            let mask = scope.emitter.constant(i64::from(color.runtime_bit()));
            (QueryKind::SpellManaSpent, vec![mask])
        }
        (Count | DistinctColors | MaximumPerColor, _) => {
            return Err(lowering.refuse("Expr", expr, NodeCapability::Slot("spent mana filter")));
        }
    };
    let (kind, inputs) = if !permanent {
        (kind, inputs)
    } else if kind == QueryKind::SpellManaColorsSpent {
        let colors = scope.emitter.constant(PERMANENT_DISTINCT_COLORS_SELECTOR);
        (QueryKind::PermanentCastingMana, vec![colors])
    } else {
        (QueryKind::PermanentCastingMana, inputs)
    };
    scope.emitter.require(Capability::StateQuery);
    let out = scope.emitter.register(ValueType::Int);
    scope.emitter.push(Operation::Query { out, kind, inputs });
    Ok(out)
}

/// "The amount of mana spent to cast that spell", of an announced target
/// spell (rule 601.2h). The spell can have left the stack, as a countered one
/// has; its payment is then last known information (rule 608.2h).
fn target_total(
    lowering: &mut Lowering,
    scope: &mut Scope,
    expr: &ir::Expr,
    object: &ir::ObjectRef,
) -> Lowered<Register> {
    let spell = super::objects::lower_object(lowering, scope, object)?;
    if !scope.bindings.spell_targets.contains(&spell) {
        return Err(lowering.refuse(
            "Expr",
            expr,
            NodeCapability::Binding("spell payment of another object"),
        ));
    }
    scope.emitter.require(Capability::StateQuery);
    let held = scope.emitter.register(ValueType::Object);
    let selector = scope.emitter.register(ValueType::Int);
    let out = scope.emitter.register(ValueType::Int);
    // Read with the properties of the object, before an instruction counters
    // the spell.
    let reads = vec![
        Operation::ConstInt {
            out: selector,
            value: crate::CharacteristicCount::ManaSpentToCast.runtime_tag(),
        },
        Operation::Query {
            out: held,
            kind: QueryKind::TargetObject,
            inputs: vec![spell],
        },
        Operation::Query {
            out,
            kind: QueryKind::ObjectCharacteristicCount,
            inputs: vec![held, selector],
        },
    ];
    scope.emitter.read_properties(spell, reads);
    Ok(out)
}

/// "The number of creatures that convoked this spell" (rule 702.51). A
/// permanent reads the record of the spell that it was, and the number counts
/// a creature that left since.
pub(super) fn convokers(
    lowering: &mut Lowering,
    scope: &mut Scope,
    expr: &ir::Expr,
    object: &ir::ObjectRef,
) -> Lowered<Register> {
    let named = matches!(object, ir::ObjectRef::Source)
        || (matches!(object, ir::ObjectRef::EventSubject) && scope.event_is_source);
    let entering = scope.source_entry && scope.entering_source;
    if !named || (matches!(scope.resolution, Resolution::Other) && !entering) {
        return Err(lowering.refuse(
            "Expr",
            expr,
            NodeCapability::Engine("creatures that convoked another object"),
        ));
    }
    let selector = scope.emitter.constant(CONVOKERS_SELECTOR);
    scope.emitter.require(Capability::StateQuery);
    let out = scope.emitter.register(ValueType::Int);
    scope.emitter.push(Operation::Query {
        out,
        kind: QueryKind::PermanentCastingMana,
        inputs: vec![selector],
    });
    Ok(out)
}

/// "For each mana from a Treasure spent to cast it": one for each mana that a
/// source with the quality paid (rule 106.3). In an activated ability the
/// words ask about the activation (rule 602.2b).
pub(super) fn from_sources(
    lowering: &mut Lowering,
    scope: &mut Scope,
    expr: &ir::Expr,
    object: &ir::ObjectRef,
    sources: &ir::ObjectFilter,
) -> Lowered<Register> {
    if !matches!(object, ir::ObjectRef::Source) {
        return Err(lowering.refuse(
            "Expr",
            expr,
            NodeCapability::Binding("spell payment of another object"),
        ));
    }
    let test = lowering.field("sources", |lowering| {
        super::filter::lower_performed(lowering, scope, sources)
    })?;
    if !test
        .predicate
        .as_ref()
        .is_some_and(super::filter::mana_source::is_read)
    {
        return Err(lowering.refuse(
            "Expr",
            expr,
            NodeCapability::Engine("quality of a source of mana"),
        ));
    }
    // The engine reads the payment of the activation with no input, and of
    // the spell or its permanent with one.
    let spent = match scope.resolution {
        Resolution::Activated => Vec::new(),
        Resolution::Spell | Resolution::Triggered => vec![scope.emitter.constant(0)],
        Resolution::Other => {
            return Err(lowering.refuse(
                "Expr",
                expr,
                NodeCapability::Engine("casting payment outside a frame of one ability"),
            ));
        }
    };
    let paid = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::Select {
        out: paid,
        selector: SelectorKind::SpentManaSources,
        inputs: spent,
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    let matching =
        super::objects::select_matching(lowering, scope, paid, MAXIMUM_BOUNDED_ITEMS, test)?;
    scope.emitter.require(Capability::StateQuery);
    let out = scope.emitter.register(ValueType::Int);
    scope.emitter.push(Operation::Query {
        out,
        kind: QueryKind::ObjectSetSize,
        inputs: vec![matching],
    });
    Ok(out)
}

#[test]
fn spent_mana_keeps_count_distinct_and_maximum_separate() {
    use ir::ManaColor::{Blue, Chosen, Colorless, Red};
    use ir::SpentManaAggregation::{Count, DistinctColors, MaximumPerColor};
    let compile = |resolution, aggregation, colors, snow, object| {
        let mut scope = Scope {
            resolution,
            ..Scope::default()
        };
        let expr = ir::Expr::ManaSpent {
            object,
            filter: ir::SpentManaFilter { colors, snow },
            aggregation,
        };
        let result = super::values::lower_int(&mut Lowering::default(), &mut scope, &expr).ok()?;
        let program = scope.emitter.finish(vizier_rules::ProgramKind::Resolution);
        crate::default_ruleset().unwrap().verify(&program).unwrap();
        Some((program.operations, result))
    };
    let spell = |aggregation, colors| {
        compile(
            Resolution::Spell,
            aggregation,
            colors,
            false,
            ir::ObjectRef::Source,
        )
    };
    for (aggregation, colors, mask) in [
        (MaximumPerColor, None, 0),
        (Count, None, TOTAL_MANA_SPENT_SELECTOR),
        (
            Count,
            Some(vec![Blue]),
            i64::from(crate::ManaColor::Blue.runtime_bit()),
        ),
    ] {
        let (ops, result) = spell(aggregation, colors).unwrap();
        assert!(matches!(ops.as_slice(),[
            Operation::ConstInt{out:color,value},
            Operation::Query{kind:QueryKind::SpellManaSpent,out,inputs},
            Operation::Return
        ] if *value==mask && inputs.as_slice()==[*color] && *out==result));
    }
    let (ops, result) = spell(DistinctColors, None).unwrap();
    assert!(matches!(ops.as_slice(),[
        Operation::Query{kind:QueryKind::SpellManaColorsSpent,inputs,out},
        Operation::Return
    ] if inputs.is_empty() && *out==result));
    for colors in [
        Some(vec![]),
        Some(vec![Blue, Red]),
        Some(vec![Colorless]),
        Some(vec![Chosen]),
    ] {
        assert!(spell(Count, colors).is_none());
    }
    assert!(spell(DistinctColors, Some(vec![Red])).is_none());
    assert!(spell(MaximumPerColor, Some(vec![Blue])).is_none());
    let (ops, result) =
        compile(Resolution::Spell, Count, None, true, ir::ObjectRef::Source).unwrap();
    assert!(matches!(ops.as_slice(),[
        Operation::ConstInt{out:selector,value:SNOW_MANA_SPENT_SELECTOR},
        Operation::Query{kind:QueryKind::SpellManaSpent,out,inputs},
        Operation::Return
    ] if inputs.as_slice()==[*selector] && *out==result));
    assert!(
        compile(
            Resolution::Spell,
            DistinctColors,
            None,
            true,
            ir::ObjectRef::Source
        )
        .is_none()
    );
    assert!(
        compile(
            Resolution::Spell,
            DistinctColors,
            None,
            false,
            ir::ObjectRef::EventSubject
        )
        .is_none()
    );
    // A triggered ability of a permanent reads the record of its spell.
    let (ops, result) = compile(
        Resolution::Triggered,
        DistinctColors,
        None,
        false,
        ir::ObjectRef::Source,
    )
    .unwrap();
    assert!(matches!(ops.as_slice(),[
        Operation::ConstInt{out:selector,value:PERMANENT_DISTINCT_COLORS_SELECTOR},
        Operation::Query{kind:QueryKind::PermanentCastingMana,out,inputs},
        Operation::Return
    ] if inputs.as_slice()==[*selector] && *out==result));
    let (ops, result) = compile(
        Resolution::Activated,
        DistinctColors,
        None,
        false,
        ir::ObjectRef::Source,
    )
    .unwrap();
    assert!(matches!(ops.as_slice(), [
        Operation::Query { kind: QueryKind::ActivationManaColorsSpent, inputs, out },
        Operation::Return
    ] if inputs.is_empty() && *out == result));
    for (aggregation, colors, snow, object) in [
        (Count, None, false, ir::ObjectRef::Source),
        (MaximumPerColor, None, false, ir::ObjectRef::Source),
        (
            DistinctColors,
            Some(vec![Red]),
            false,
            ir::ObjectRef::Source,
        ),
        (DistinctColors, None, true, ir::ObjectRef::Source),
        (DistinctColors, None, false, ir::ObjectRef::EventSubject),
    ] {
        assert!(compile(Resolution::Activated, aggregation, colors, snow, object).is_none());
    }
}

#[test]
fn activated_distinct_colors_printed_card_compiles() {
    let source = serde_json::json!({
        "oracle_id": "c1c62704-1f20-48cf-8588-47e7fca85f7b",
        "name": "Paragon of Modernity", "layout": "normal",
        "type_line": "Artifact Creature — Angel Warrior", "mana_cost": "{4}",
        "power": "2", "toughness": "2",
        "oracle_text": "Flying\n{3}: This creature gets +1/+1 until end of turn. If exactly three colors of mana were spent to activate this ability, put a +1/+1 counter on it instead."
    }).to_string();
    let compiled = crate::compile_json_line(&source, &crate::default_ruleset().unwrap()).unwrap();
    assert!(compiled.abilities.iter().any(|ability| ability.program.operations.iter().any(|op|
        matches!(op, Operation::Query { kind: QueryKind::ActivationManaColorsSpent, inputs, .. } if inputs.is_empty())
    )));
}

pub(crate) fn mana_spent_at_least(
    condition: &ir::Condition,
) -> Option<(Option<crate::ManaColor>, u32)> {
    use ir::{Condition, Expr, Expr::Constant, ObjectRef};
    let Condition::Compare {
        left:
            Expr::ManaSpent {
                object: ObjectRef::Source,
                filter:
                    ir::SpentManaFilter {
                        colors,
                        snow: false,
                    },
                aggregation,
            },
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: Constant(minimum),
            },
    } = condition
    else {
        return None;
    };
    let minimum = u32::try_from(*minimum).ok().filter(|count| *count > 0)?;
    let color = match (aggregation, colors.as_deref()) {
        (ir::SpentManaAggregation::MaximumPerColor, None) => None,
        (ir::SpentManaAggregation::Count, Some([color])) => Some(
            super::vocabulary::fixed_color(color)
                .filter(|color| *color != crate::ManaColor::Colorless)?,
        ),
        _ => return None,
    };
    Some((color, minimum))
}

pub(crate) fn distinct_cast_colors(amount: &ir::Expr) -> bool {
    matches!(
        amount,
        ir::Expr::ManaSpent {
            object: ir::ObjectRef::Source,
            filter: ir::SpentManaFilter {
                colors: None,
                snow: false
            },
            aggregation: ir::SpentManaAggregation::DistinctColors,
        }
    )
}

/// The discard consumes the performed count of this draw, not the
/// requested amount. The decision covers the entire sequence (121.1).
pub(crate) fn conditional_discard(body: &ir::Program) -> Option<u16> {
    use ir::{
        Expr::Constant, Instruction, Operation, PlayerRef::AbilityController, PlayerSet::One,
    };
    let [
        Instruction::Optional {
            decider: AbilityController,
            body,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let [
        Instruction::Effect {
            operation:
                Operation::Draw {
                    players: One(AbilityController),
                    amount,
                },
            result,
        },
        Instruction::If {
            condition:
                ir::Condition::Compare {
                    left: ir::Expr::Performed(drawn),
                    test:
                        ir::NumberTest::Compare {
                            comparison: ir::Comparison::Greater,
                            value: Constant(0),
                        },
                },
            then,
            otherwise,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !distinct_cast_colors(amount) || drawn.0 != result.0 || !otherwise.instructions.is_empty() {
        return None;
    }
    let [
        Instruction::Effect {
            operation:
                Operation::Discard {
                    players: One(AbilityController),
                    amount: Constant(n),
                    random: false,
                },
            ..
        },
    ] = then.instructions.as_slice()
    else {
        return None;
    };
    u16::try_from(*n)
        .ok()
        .filter(|n| (1..=vizier_rules::MAXIMUM_BOUNDED_ITEMS).contains(n))
}
