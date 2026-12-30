//! Count operands of static power and toughness contributions.
//!
//! The count is independent of the affected selector. These measures use the
//! existing continuous-program contracts, which require one shared count for
//! both axes and bind either the ability source or the affected object.
use crate::compiler_count_scaled::{Measure, counted_pump};
use oracle_ir_grammar::model::ir;
use vizier_content_magic::CharacteristicExpression;

use super::super::context::{Lowered, Lowering, NodeCapability};
use super::{Affected, Atoms, NodeStatic, PermanentType, StaticObjectRelation, selector};
use crate::CharacteristicCount;

#[derive(Clone)]
pub(super) struct Pump {
    measure: PumpMeasure,
    power: i64,
    toughness: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum PumpMeasure {
    Count(Measure),
    Counters(crate::CounterKind, crate::ability_spec::CounterCountSource),
    /// The counters of each affected object itself (rule 613.4c).
    OwnCounters(crate::CounterKind),
    HalfBasicLands(crate::BasicLandType),
}

// The deployed static decoder accepts this pair of rounded axes. Each
// operand still validates its complete selection independently.
fn half_basic_lands(expr: &ir::Expr, expected: ir::Rounding) -> Option<crate::BasicLandType> {
    let ir::Expr::Divide {
        numerator,
        denominator,
        rounding,
    } = expr
    else {
        return None;
    };
    if !matches!(
        (rounding, expected),
        (ir::Rounding::Down, ir::Rounding::Down) | (ir::Rounding::Up, ir::Rounding::Up)
    ) || !matches!(denominator.as_ref(), ir::Expr::Constant(2))
    {
        return None;
    }
    let ir::Expr::CountObjects(objects) = numerator.as_ref() else {
        return None;
    };
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: ir::ObjectFilter::AllOf(filters),
    } = objects.as_ref()
    else {
        return None;
    };
    if filters.len() != 2
        || !filters.iter().any(|filter| {
            matches!(
                filter,
                ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(
                    ir::PlayerRef::AbilityController
                ))
            )
        })
    {
        return None;
    }
    let subtype = filters.iter().find_map(|filter| {
        if let ir::ObjectFilter::Subtype(subtype) = filter {
            Some(subtype)
        } else {
            None
        }
    })?;
    let name = super::super::vocabulary::basic_land_type_name(subtype)?;
    crate::BasicLandType::ALL
        .into_iter()
        .find(|kind| kind.oracle_name() == name)
}

fn measure(expr: &ir::Expr) -> Option<PumpMeasure> {
    if let ir::Expr::CountManaSymbols { objects, colors } = expr
        && matches!(
            objects.as_ref(),
            ir::ObjectSet::One(ir::ObjectRef::Affected)
        )
        && let [color] = colors.as_slice()
        && let Some(color) = super::super::vocabulary::fixed_color(color)
        && color != crate::ManaColor::Colorless
    {
        return Some(PumpMeasure::Count(Measure::Subject(
            CharacteristicCount::OwnManaSymbols(color),
        )));
    }
    if matches!(
        expr,
        ir::Expr::ObjectProperty {
            object: ir::ObjectRef::Affected,
            property: ir::Property::ColorCount,
            information: ir::Information::CurrentOrLastKnown,
        }
    ) {
        return Some(PumpMeasure::Count(Measure::Subject(
            CharacteristicCount::OwnColors,
        )));
    }
    if matches!(
        expr,
        ir::Expr::ObjectProperty {
            object: ir::ObjectRef::Affected,
            property: ir::Property::BushidoValue,
            information: ir::Information::CurrentOrLastKnown,
        }
    ) {
        return Some(PumpMeasure::Count(Measure::Subject(
            CharacteristicCount::OwnBushidoValue,
        )));
    }
    if let ir::Expr::CountCounters {
        recipients,
        kind: Some(kind),
        information: ir::Information::CurrentOrLastKnown,
    } = expr
        && matches!(
            recipients.as_ref(),
            ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Affected))
        )
    {
        return super::super::vocabulary::resolved_counter(kind).map(PumpMeasure::OwnCounters);
    }
    if let Some((counter, source)) = super::super::values::static_counter_measure(expr) {
        return Some(PumpMeasure::Counters(counter, source));
    }
    ordinary_measure(expr).map(PumpMeasure::Count)
}

fn ordinary_measure(expr: &ir::Expr) -> Option<Measure> {
    if let Some(CharacteristicExpression::Count(count)) =
        super::super::characteristic::expression(expr)
    {
        return matches!(
            count,
            CharacteristicCount::SourceControllerBasicLandTypes
                | CharacteristicCount::AllGraveyardCreatureCards
                | CharacteristicCount::SourceControllerSwamps
                | CharacteristicCount::SourceControllerArtifacts
                | CharacteristicCount::SourceControllerCreatures
                | CharacteristicCount::SourceControllerEnchantments
                | CharacteristicCount::SourceControllerHandSize
                | CharacteristicCount::SourceControllerGraveyardCards
                | CharacteristicCount::SourceControllerGraveyardCreatureCards
        )
        .then_some(Measure::Source(count));
    }
    let ir::Expr::CountObjects(objects) = expr else {
        return None;
    };
    if let ir::ObjectSet::Zone {
        scope:
            ir::ZoneScope::Players {
                zone,
                players: ir::PlayerSet::One(ir::PlayerRef::ControllerOf(object)),
            },
        kind: ir::ObjectKind::Card,
        filter,
    } = objects.as_ref()
        && matches!(object.as_ref(), ir::ObjectRef::AttachedTo(source) if matches!(source.as_ref(), ir::ObjectRef::Source))
    {
        return match (zone, filter) {
            (ir::EventZone::Hand, ir::ObjectFilter::Any) => Some(Measure::Subject(
                CharacteristicCount::SourceControllerHandSize,
            )),
            (
                ir::EventZone::Graveyard,
                ir::ObjectFilter::CardType(oracle_ir_grammar::model::mtg_types::CardType::Creature),
            ) => Some(Measure::Subject(
                CharacteristicCount::SourceControllerGraveyardCreatureCards,
            )),
            _ => None,
        };
    }
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: ir::ObjectFilter::AllOf(filters),
    } = objects.as_ref()
    else {
        return None;
    };
    // The deployed characteristic count reads attachments of the affected
    // object, including the source Aura itself. Every predicate is required.
    if filters.len() == 2
        && filters.iter().any(|filter| matches!(filter,
            ir::ObjectFilter::AttachedTo(inner)
                if matches!(inner.as_ref(), ir::ObjectFilter::SameObject(
                    ir::ObjectRef::AttachedTo(source))
                    if matches!(source.as_ref(), ir::ObjectRef::Source))))
        && filters.iter().any(|filter| matches!(filter,
            ir::ObjectFilter::AnyOf(kinds)
                if kinds.len() == 2
                    && kinds.iter().any(|kind| matches!(kind, ir::ObjectFilter::Subtype(oracle_ir_grammar::model::mtg_types::SubType::Aura)))
                    && kinds.iter().any(|kind| matches!(kind, ir::ObjectFilter::Subtype(oracle_ir_grammar::model::mtg_types::SubType::Equipment)))))
    {
        return Some(Measure::Subject(CharacteristicCount::AttachedAurasAndEquipment));
    }
    // Equipment attached to the affected creature or to the source itself.
    if filters.len() == 2
        && filters.iter().any(|filter| {
            matches!(
                filter,
                ir::ObjectFilter::Subtype(oracle_ir_grammar::model::mtg_types::SubType::Equipment)
            )
        })
    {
        if filters.iter().any(|filter| {
            matches!(
                filter,
                ir::ObjectFilter::AttachedTo(inner)
                    if matches!(inner.as_ref(), ir::ObjectFilter::SameObject(ir::ObjectRef::Affected))
            )
        }) {
            return Some(Measure::Subject(CharacteristicCount::AttachedEquipment));
        }
        if filters.iter().any(|filter| {
            matches!(
                filter,
                ir::ObjectFilter::AttachedTo(inner)
                    if matches!(inner.as_ref(), ir::ObjectFilter::SameObject(ir::ObjectRef::Source))
            )
        }) {
            return Some(Measure::Source(CharacteristicCount::AttachedEquipment));
        }
    }
    // Other creatures on the battlefield sharing a creature type with the
    // affected creature (Coat of Arms, Velis Vel).
    if filters.len() == 3
        && filters.iter().any(|filter| {
            matches!(
                filter,
                ir::ObjectFilter::CardType(oracle_ir_grammar::model::mtg_types::CardType::Creature)
            )
        }) && filters.iter().any(|filter| {
        matches!(
            filter,
            ir::ObjectFilter::Not(inner)
                if matches!(inner.as_ref(), ir::ObjectFilter::SameObject(ir::ObjectRef::Affected))
        )
    }) && filters.iter().any(|filter| {
        matches!(
            filter,
            ir::ObjectFilter::Shares {
                property: ir::DistinctProperty::CreatureTypes,
                with: ir::ObjectRef::Affected,
            }
        ) || matches!(
            filter,
            ir::ObjectFilter::SharesWithAny {
                property: ir::DistinctProperty::CreatureTypes,
                with,
            } if matches!(with.as_ref(), ir::ObjectSet::One(ir::ObjectRef::Affected))
        )
    }) {
        return Some(Measure::Subject(
            CharacteristicCount::OtherCreaturesSharingCreatureType,
        ));
    }
    // Other creatures controlled by the source's controller sharing a name
    // with the affected creature (Mirror Box).
    if filters.len() == 4
        && filters.iter().any(|filter| {
            matches!(
                filter,
                ir::ObjectFilter::CardType(oracle_ir_grammar::model::mtg_types::CardType::Creature)
            )
        })
        && filters.iter().any(|filter| {
            matches!(
                filter,
                ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(
                    ir::PlayerRef::AbilityController
                ))
            )
        }) && filters.iter().any(|filter| {
        matches!(
            filter,
            ir::ObjectFilter::Not(inner)
                if matches!(inner.as_ref(), ir::ObjectFilter::SameObject(ir::ObjectRef::Affected))
        )
    }) && filters.iter().any(|filter| {
        matches!(
            filter,
            ir::ObjectFilter::SharesNameWith(ir::ObjectRef::Affected)
                | ir::ObjectFilter::Shares {
                    property: ir::DistinctProperty::Names,
                    with: ir::ObjectRef::Affected,
                }
        )
    }) {
        return Some(Measure::Subject(
            CharacteristicCount::OtherControlledCreaturesSharingName,
        ));
    }
    if filters.len() != 3 {
        return None;
    }
    // Three independent, disjoint requirements. No extra predicate can be discarded.
    if !filters.iter().any(|filter| matches!(filter,ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController))))
        || !filters.iter().any(|filter| matches!(filter,ir::ObjectFilter::Not(inner) if matches!(inner.as_ref(),ir::ObjectFilter::SameObject(ir::ObjectRef::Source)))) {
        return None;
    }
    filters.iter().find_map(|filter| {
        let ir::ObjectFilter::Subtype(kind) = filter else {
            return None;
        };
        Some(Measure::OtherControlledSubtype(
            super::super::vocabulary::permanent_subtype_name(kind)?.to_owned(),
        ))
    })
}

fn axis(expr: &ir::Expr) -> Option<(i64, Option<PumpMeasure>)> {
    if let ir::Expr::Constant(0) = expr {
        return Some((0, None));
    }
    if let ir::Expr::Multiply(left, right) = expr {
        let ((ir::Expr::Constant(factor), value) | (value, ir::Expr::Constant(factor))) =
            (left.as_ref(), right.as_ref())
        else {
            return None;
        };
        return Some((*factor, Some(measure(value)?)));
    }
    Some((1, Some(measure(expr)?)))
}

pub(super) fn lower(
    lowering: &mut Lowering,
    power: &ir::Expr,
    toughness: &ir::Expr,
) -> Lowered<Pump> {
    if let Some(land) = half_basic_lands(power, ir::Rounding::Down)
        && half_basic_lands(toughness, ir::Rounding::Up) == Some(land)
    {
        return Ok(Pump {
            measure: PumpMeasure::HalfBasicLands(land),
            power: 1,
            toughness: 1,
        });
    }
    let p = lowering.field("power", |lowering| {
        axis(power).ok_or_else(|| {
            lowering.refuse(
                "Expr",
                power,
                NodeCapability::Engine("count that a static value cannot read"),
            )
        })
    });
    let t = lowering.field("toughness", |lowering| {
        axis(toughness).ok_or_else(|| {
            lowering.refuse(
                "Expr",
                toughness,
                NodeCapability::Engine("count that a static value cannot read"),
            )
        })
    });
    let ((power_factor, p), (toughness_factor, t)) = (p?, t?);
    if p.is_some() && t.is_some() && p != t {
        return Err(lowering.refuse(
            "Expr",
            toughness,
            NodeCapability::Slot("shared static count"),
        ));
    }
    let measure = p.or(t).ok_or_else(|| {
        lowering.refuse(
            "Expr",
            toughness,
            NodeCapability::Engine("count that a static value cannot read"),
        )
    })?;
    Ok(Pump {
        measure,
        power: power_factor,
        toughness: toughness_factor,
    })
}

pub(super) fn combine(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    affected: Affected,
    pump: &Pump,
) -> Lowered<NodeStatic> {
    let refuse = |lowering: &mut Lowering| {
        lowering.refuse(
            "Ability",
            ability,
            NodeCapability::Engine("count program for this recipient"),
        )
    };
    let selected = match affected {
        Affected::Source if lowering.source_creature || lowering.source_has_power => selector(
            vec![PermanentType::Creature],
            Atoms {
                relation: Some(StaticObjectRelation::Source),
                ..Atoms::default()
            },
        ),
        Affected::Selector(selected)
            if (selected.object_relation == StaticObjectRelation::AttachedToSource
                || matches!(
                    &pump.measure,
                    PumpMeasure::Count(Measure::Subject(
                        CharacteristicCount::OwnManaSymbols(_)
                            | CharacteristicCount::OtherCreaturesSharingCreatureType
                            | CharacteristicCount::OtherControlledCreaturesSharingName
                            | CharacteristicCount::AttachedEquipment
                            | CharacteristicCount::OwnColors
                            | CharacteristicCount::OwnBushidoValue,
                    )) | PumpMeasure::Counters(_, crate::ability_spec::CounterCountSource::Source)
                        | PumpMeasure::OwnCounters(_)
                ))
                && selected.permanent_types == [PermanentType::Creature] =>
        {
            *selected
        }
        Affected::Source
        | Affected::SourceSpell
        | Affected::PreviousAttack
        | Affected::CastSpell(_)
        | Affected::FirstLandType
        | Affected::CreaturePowerBelowSource
        | Affected::LandwalkCreatures
        | Affected::Selector(_) => return Err(refuse(lowering)),
    };
    match &pump.measure {
        PumpMeasure::Count(Measure::Subject(count))
            if !matches!(
                count,
                CharacteristicCount::OwnManaSymbols(_)
                    | CharacteristicCount::OtherCreaturesSharingCreatureType
                    | CharacteristicCount::OtherControlledCreaturesSharingName
                    | CharacteristicCount::AttachedEquipment
                    | CharacteristicCount::OwnColors
                    | CharacteristicCount::OwnBushidoValue
            ) && selected.object_relation != StaticObjectRelation::AttachedToSource =>
        {
            return Err(refuse(lowering));
        }
        PumpMeasure::Count(Measure::Subject(
            CharacteristicCount::OtherControlledCreaturesSharingName,
        )) if selected.controller != crate::StaticControllerScope::SourceController => {
            return Err(refuse(lowering));
        }
        PumpMeasure::HalfBasicLands(_)
            if selected.object_relation != StaticObjectRelation::AttachedToSource =>
        {
            return Err(refuse(lowering));
        }
        // Both contributions read the affected object's controller. The
        // affected object must therefore be the source the AST names.
        PumpMeasure::Count(Measure::OtherControlledSubtype(_))
        | PumpMeasure::Counters(_, crate::ability_spec::CounterCountSource::Opponents)
            if selected.object_relation != StaticObjectRelation::Source =>
        {
            return Err(refuse(lowering));
        }
        PumpMeasure::Count(
            Measure::Source(_) | Measure::Subject(_) | Measure::OtherControlledSubtype(_),
        )
        | PumpMeasure::Counters(..)
        | PumpMeasure::OwnCounters(_)
        | PumpMeasure::HalfBasicLands(_) => {}
    }
    let program = match &pump.measure {
        PumpMeasure::Count(measure) => counted_pump(measure, pump.power, pump.toughness),
        PumpMeasure::Counters(counter, source) => {
            crate::compiler_static::static_power_toughness_by_counter_program(
                pump.power,
                pump.toughness,
                *counter,
                *source,
            )
        }
        PumpMeasure::OwnCounters(counter) => {
            crate::compiler_static::static_power_toughness_by_own_counter_program(
                pump.power,
                pump.toughness,
                *counter,
            )
        }
        PumpMeasure::HalfBasicLands(land) =>
            crate::compiler_static::static_attached_power_toughness_half_controller_basic_lands_program(*land),
    };
    Ok(super::selected_contribution(
        selected,
        program,
        Vec::new(),
        false,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use vizier_content_magic::StaticOperation;

    #[test]
    fn affected_bushido_count_rejects_source_and_mismatched_axes() {
        let affected: ir::Expr = serde_json::from_value(serde_json::json!({
            "kind": "ObjectProperty", "args": {
                "object": {"kind": "Affected"},
                "property": "BushidoValue", "information": "CurrentOrLastKnown"
            }
        }))
        .unwrap();
        let source: ir::Expr = serde_json::from_value(serde_json::json!({
            "kind": "ObjectProperty", "args": {
                "object": {"kind": "Source"},
                "property": "BushidoValue", "information": "CurrentOrLastKnown"
            }
        }))
        .unwrap();
        let colors: ir::Expr = serde_json::from_value(serde_json::json!({
            "kind": "ObjectProperty", "args": {
                "object": {"kind": "Affected"},
                "property": "ColorCount", "information": "CurrentOrLastKnown"
            }
        }))
        .unwrap();
        let pump = lower(&mut Lowering::default(), &affected, &affected).unwrap();
        assert!(matches!(
            pump.measure,
            PumpMeasure::Count(Measure::Subject(CharacteristicCount::OwnBushidoValue))
        ));
        assert_eq!((pump.power, pump.toughness), (1, 1));
        assert!(lower(&mut Lowering::default(), &source, &source).is_err());
        assert!(lower(&mut Lowering::default(), &affected, &source).is_err());
        assert!(lower(&mut Lowering::default(), &affected, &colors).is_err());
    }

    #[test]
    fn takeno_printed_selector_reads_each_affected_samurais_bushido() {
        use super::super::super::CompilePath;
        let source = serde_json::from_str(r#"{"oracle_id":"f995e0cc-b2bd-41c3-8c08-c8873312cebe","name":"Takeno, Samurai General","layout":"normal","mana_cost":"{5}{W}","type_line":"Legendary Creature — Human Samurai","oracle_text":"Bushido 2 (Whenever this creature blocks or becomes blocked, it gets +2/+2 until end of turn.)\nEach other Samurai creature you control gets +1/+1 for each point of bushido it has.","power":"3","toughness":"3","keywords":["Bushido"]}"#).unwrap();
        let rules = crate::default_ruleset().unwrap();
        let (path, result) = crate::OracleGrammarCompiler::shared()
            .unwrap()
            .compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{result:?}");
        let card = result.unwrap();
        let ability = &card.abilities[1];
        let selector = ability.static_selector.as_ref().unwrap();
        assert_eq!(selector.permanent_types, [PermanentType::Creature]);
        assert_eq!(selector.subtypes, ["Samurai"]);
        assert_eq!(
            selector.controller,
            crate::StaticControllerScope::SourceController
        );
        assert_eq!(
            selector.object_relation,
            StaticObjectRelation::OtherThanSource
        );
        assert_eq!(
            vizier_content_magic::decode_static_operation(&ability.program).unwrap(),
            StaticOperation::ModifyPowerToughnessByCount {
                subject_count: true,
                count: CharacteristicCount::OwnBushidoValue,
                power: 1,
                toughness: 1,
            }
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }

    #[test]
    fn attachment_count_uses_affected_creature_and_rejects_extra_predicates() {
        use super::super::super::{CompilePath, tests::probe_source};
        let text = "Enchant creature\nEnchanted creature gets +2/+2 for each Aura and Equipment attached to it.";
        let source = probe_source("Enchantment — Aura", text);
        let rules = crate::default_ruleset().unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{result:?}");
        let card = result.unwrap();
        assert_eq!(
            vizier_content_magic::decode_static_operation(&card.abilities[1].program).unwrap(),
            StaticOperation::ModifyPowerToughnessByCount {
                subject_count: true,
                count: CharacteristicCount::AttachedAurasAndEquipment,
                power: 2,
                toughness: 2,
            }
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();

        let expr: ir::Expr = serde_json::from_value(serde_json::json!({
            "kind":"CountObjects", "args":{"kind":"Zone", "args":{
                "scope":{"Shared":"Battlefield"}, "kind":"Permanent", "filter":{
                    "kind":"AllOf", "args":[
                        {"kind":"AnyOf", "args":[{"kind":"Subtype","args":"Aura"},{"kind":"Subtype","args":"Equipment"}]},
                        {"kind":"AttachedTo", "args":{"kind":"SameObject", "args":{"kind":"AttachedTo", "args":{"kind":"Source"}}}},
                        {"kind":"Color","args":"White"}
                    ]}}}
        })).unwrap();
        assert!(measure(&expr).is_none());
    }

    #[test]
    fn domain_and_subject_symbols_compile_through_normal_path() {
        use super::super::super::{CompilePath, tests::probe_source};
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        for (kind, text, expected) in [
            (
                "Creature — Giant",
                "Domain — This creature gets +1/+1 for each basic land type among lands you control.",
                StaticOperation::ModifyPowerToughnessByCount {
                    subject_count: false,
                    count: CharacteristicCount::SourceControllerBasicLandTypes,
                    power: 1,
                    toughness: 1,
                },
            ),
            (
                "Enchantment",
                "Chroma — Each creature you control gets +1/+1 for each white mana symbol in its mana cost.",
                StaticOperation::ModifyPowerToughnessByCount {
                    subject_count: true,
                    count: CharacteristicCount::OwnManaSymbols(crate::ManaColor::White),
                    power: 1,
                    toughness: 1,
                },
            ),
        ] {
            let mut source = probe_source(kind, text);
            if kind.starts_with("Creature") {
                source.power = Some("2".into());
                source.toughness = Some("2".into());
            }
            let (path, result) = compiler.compile_with_path(&source, &rules);
            assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
            let card = result.unwrap();
            assert_eq!(
                vizier_content_magic::decode_static_operation(&card.abilities[0].program).unwrap(),
                expected
            );
            assert!(card.abilities[0].static_selector.is_some());
            let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
            let catalog = crate::build_catalog(vec![card], &linked).unwrap();
            vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        }
    }

    #[test]
    fn distinct_and_symbol_counts_refuse_changed_operands() {
        let mut distinct: ir::Expr = serde_json::from_value(serde_json::json!({"kind":"CountDistinct","args":{"property":"BasicLandTypes","objects":{"kind":"Zone","args":{"scope":{"Shared":"Battlefield"},"kind":"Permanent","filter":{"kind":"AllOf","args":[{"kind":"CardType","args":"Land"},{"kind":"ControlledBy","args":{"kind":"One","args":{"kind":"AbilityController"}}}]}}}}})).unwrap();
        assert!(measure(&distinct).is_some());
        if let ir::Expr::CountDistinct { objects, .. } = &mut distinct
            && let ir::ObjectSet::Zone {
                filter: ir::ObjectFilter::AllOf(filters),
                ..
            } = objects.as_mut()
        {
            filters.push(ir::ObjectFilter::Tapped);
        }
        assert!(measure(&distinct).is_none());
        let symbols: ir::Expr = serde_json::from_value(serde_json::json!({"kind":"CountManaSymbols","args":{"objects":{"kind":"One","args":{"kind":"Affected"}},"colors":["White","Blue"]}})).unwrap();
        assert!(measure(&symbols).is_none());
    }

    #[test]
    fn half_basic_land_axes_preserve_rounding_and_selection() {
        let half: ir::Expr = serde_json::from_value(serde_json::json!({"kind":"Divide","args":{"numerator":{"kind":"CountObjects","args":{"kind":"Zone","args":{"scope":{"Shared":"Battlefield"},"kind":"Permanent","filter":{"kind":"AllOf","args":[{"kind":"Subtype","args":"Forest"},{"kind":"ControlledBy","args":{"kind":"One","args":{"kind":"AbilityController"}}}]}}}},"denominator":{"kind":"Constant","args":2},"rounding":"Down"}})).unwrap();
        let mut up = half.clone();
        if let ir::Expr::Divide { rounding, .. } = &mut up {
            *rounding = ir::Rounding::Up;
        }
        let pump = lower(&mut Lowering::default(), &half, &up).unwrap();
        assert!(matches!(
            pump.measure,
            PumpMeasure::HalfBasicLands(crate::BasicLandType::Forest)
        ));
        assert!(lower(&mut Lowering::default(), &up, &half).is_err());
        assert!(lower(&mut Lowering::default(), &half, &half).is_err());
        if let ir::Expr::Divide { denominator, .. } = &mut up {
            **denominator = ir::Expr::Constant(3);
        }
        assert!(lower(&mut Lowering::default(), &half, &up).is_err());
    }

    #[test]
    fn half_basic_lands_compile_normal_with_attached_selector() {
        use super::super::super::{CompilePath, tests::probe_source};
        let text = "Enchant creature\nEnchanted creature gets +X/+Y, where X is half the number of Forests you control, rounded down, and Y is half the number of Forests you control, rounded up.";
        let source = probe_source("Enchantment — Aura", text);
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{result:?}");
        let card = result.unwrap();
        assert_eq!(
            card.abilities[1]
                .static_selector
                .as_ref()
                .unwrap()
                .object_relation,
            StaticObjectRelation::AttachedToSource
        );
        assert_eq!(
            vizier_content_magic::decode_static_operation(&card.abilities[1].program).unwrap(),
            StaticOperation::ModifyAttachedPowerToughnessHalfControllerBasicLands(
                crate::BasicLandType::Forest
            )
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }

    #[test]
    fn static_count_pumps_keep_recipient_and_measure_distinct() {
        for (type_line, text, subject_count, count, power, toughness, relation) in [
            (
                "Creature — Zombie",
                "This creature gets +1/+0 for each artifact you control.",
                false,
                CharacteristicCount::SourceControllerArtifacts,
                1,
                0,
                StaticObjectRelation::Source,
            ),
            (
                "Creature — Human Pirate",
                "This creature gets +1/+1 for each artifact you control.",
                false,
                CharacteristicCount::SourceControllerArtifacts,
                1,
                1,
                StaticObjectRelation::Source,
            ),
            (
                "Enchantment — Aura",
                "Enchant creature\nEnchanted creature gets -1/-1 for each Swamp you control.",
                false,
                CharacteristicCount::SourceControllerSwamps,
                -1,
                -1,
                StaticObjectRelation::AttachedToSource,
            ),
            (
                "Enchantment — Aura",
                "Enchant creature\nEnchanted creature gets +1/+1 for each creature you control.",
                false,
                CharacteristicCount::SourceControllerCreatures,
                1,
                1,
                StaticObjectRelation::AttachedToSource,
            ),
            (
                "Artifact — Equipment",
                "Equipped creature gets +1/+1 for each enchantment you control.\nEquip {1}",
                false,
                CharacteristicCount::SourceControllerEnchantments,
                1,
                1,
                StaticObjectRelation::AttachedToSource,
            ),
            (
                "Enchantment — Aura",
                "Enchant creature\nEnchanted creature gets +X/+X, where X is the number of creature cards in all graveyards.",
                false,
                CharacteristicCount::AllGraveyardCreatureCards,
                1,
                1,
                StaticObjectRelation::AttachedToSource,
            ),
            (
                "Enchantment — Aura",
                "Enchant creature\nEnchanted creature gets -X/-X, where X is the number of creature cards in its controller's graveyard.",
                true,
                CharacteristicCount::SourceControllerGraveyardCreatureCards,
                -1,
                -1,
                StaticObjectRelation::AttachedToSource,
            ),
        ] {
            let audits = super::super::super::tests::audit(type_line, text);
            let node = audits
                .iter()
                .find_map(|a| {
                    if let Some(super::super::super::NodeAbility::Static(node)) = &a.lowered
                        && node.contribution.is_some()
                    {
                        return Some(node);
                    }
                    None
                })
                .unwrap_or_else(|| panic!("{text}: {audits:?}"));
            assert_eq!(
                node.contribution.as_ref().unwrap().selector.object_relation,
                relation
            );
            assert_eq!(
                vizier_content_magic::decode_static_operation(&node.program).unwrap(),
                StaticOperation::ModifyPowerToughnessByCount {
                    subject_count,
                    count,
                    power,
                    toughness
                }
            );
        }
    }

    #[test]
    fn static_other_subtype_count_excludes_source_and_retains_type() {
        let audits = super::super::super::tests::audit(
            "Creature — Giant",
            "This creature gets +4/+4 for each other Giant you control.",
        );
        let Some(super::super::super::NodeAbility::Static(node)) = &audits[0].lowered else {
            panic!("{audits:?}")
        };
        assert_eq!(
            node.contribution.as_ref().unwrap().selector.object_relation,
            StaticObjectRelation::Source
        );
        assert_eq!(
            vizier_content_magic::decode_static_operation(&node.program).unwrap(),
            StaticOperation::ModifyPowerToughnessByOtherControlledSubtype {
                subtype: "Giant".into(),
                power: 4,
                toughness: 4
            }
        );
    }

    #[test]
    fn static_count_refuses_different_measures_and_unsupported_filters() {
        let artifact: ir::Expr = serde_json::from_value(serde_json::json!({"kind":"CountObjects","args":{"kind":"Zone","args":{"scope":{"Shared":"Battlefield"},"kind":"Permanent","filter":{"kind":"AllOf","args":[{"kind":"CardType","args":"Artifact"},{"kind":"ControlledBy","args":{"kind":"One","args":{"kind":"AbilityController"}}}]}}}})).unwrap();
        let mut creature = artifact.clone();
        if let ir::Expr::CountObjects(set) = &mut creature
            && let ir::ObjectSet::Zone {
                filter: ir::ObjectFilter::AllOf(filters),
                ..
            } = set.as_mut()
        {
            filters[0] =
                ir::ObjectFilter::CardType(oracle_ir_grammar::model::mtg_types::CardType::Creature);
        }
        assert!(lower(&mut Lowering::default(), &artifact, &creature).is_err());
        let mut unsupported = artifact.clone();
        if let ir::Expr::CountObjects(set) = &mut unsupported
            && let ir::ObjectSet::Zone {
                filter: ir::ObjectFilter::AllOf(filters),
                ..
            } = set.as_mut()
        {
            filters.push(ir::ObjectFilter::Tapped);
        }
        assert!(
            lower(
                &mut Lowering::default(),
                &unsupported,
                &ir::Expr::Constant(0)
            )
            .is_err()
        );
    }
}

#[cfg(test)]
mod counter_tests {
    use super::*;
    use vizier_content_magic::StaticOperation;

    fn counter_expr(recipients: &serde_json::Value, kind: &serde_json::Value) -> ir::Expr {
        serde_json::from_value(serde_json::json!({
            "kind":"CountCounters", "args":{
                "information":"CurrentOrLastKnown", "kind":kind, "recipients":recipients
            }
        }))
        .unwrap()
    }

    #[test]
    fn counter_static_preserves_counter_and_source_relation() {
        for (text, type_line, counter, opponent, relation) in [
            (
                "Equipped creature gets +X/+X, where X is the number of charge counters on this Equipment.\nEquip {2}",
                "Artifact — Equipment",
                crate::CounterKind::Charge,
                false,
                StaticObjectRelation::AttachedToSource,
            ),
            (
                "Enchant creature\nEnchanted creature gets +1/+1 for each +1/+1 counter on this Aura.",
                "Enchantment — Aura",
                crate::CounterKind::PlusOnePlusOne,
                false,
                StaticObjectRelation::AttachedToSource,
            ),
            (
                "This creature gets +1/+1 for each poison counter your opponents have.",
                "Creature — Horror",
                crate::CounterKind::Poison,
                true,
                StaticObjectRelation::Source,
            ),
        ] {
            let audits = super::super::super::tests::audit(type_line, text);
            let node = audits
                .iter()
                .find_map(|a| {
                    if let Some(super::super::super::NodeAbility::Static(node)) = &a.lowered
                        && node.contribution.is_some()
                    {
                        return Some(node);
                    }
                    None
                })
                .unwrap_or_else(|| panic!("{text}: {audits:?}"));
            assert_eq!(
                node.contribution.as_ref().unwrap().selector.object_relation,
                relation
            );
            let expected = if opponent {
                StaticOperation::ModifyPowerToughnessByOpponentCounters {
                    counter,
                    power: 1,
                    toughness: 1,
                }
            } else {
                StaticOperation::ModifyPowerToughnessBySourceCounters {
                    counter,
                    power: 1,
                    toughness: 1,
                }
            };
            assert_eq!(
                vizier_content_magic::decode_static_operation(&node.program).unwrap(),
                expected
            );
        }
    }

    #[test]
    fn counter_static_rejects_other_recipients_and_different_measures() {
        let source =
            serde_json::json!({"kind":"Objects","args":{"kind":"One","args":{"kind":"Source"}}});
        let target = serde_json::json!({"kind":"Objects","args":{"kind":"One","args":{"kind":"Target","args":{"slot":0,"index":0}}}});
        let players = serde_json::json!({"kind":"Players","args":{"kind":"One","args":{"kind":"AbilityController"}}});
        let charge = serde_json::json!({"Named":"ChargeCounter"});
        let plus = serde_json::json!({"PowerToughness":[1,1]});
        let good = counter_expr(&source, &charge);
        let pump = lower(&mut Lowering::default(), &good, &ir::Expr::Constant(0)).unwrap();
        assert!(matches!(
            pump.measure,
            PumpMeasure::Counters(
                crate::CounterKind::Charge,
                crate::ability_spec::CounterCountSource::Source
            )
        ));
        assert_eq!((pump.power, pump.toughness), (1, 0));
        let mut unspecified = good.clone();
        if let ir::Expr::CountCounters { kind, .. } = &mut unspecified {
            *kind = None;
        }
        assert!(
            lower(
                &mut Lowering::default(),
                &unspecified,
                &ir::Expr::Constant(0)
            )
            .is_err()
        );
        for other in [
            counter_expr(&target, &charge),
            counter_expr(&players, &charge),
            counter_expr(&source, &plus),
        ] {
            assert!(lower(&mut Lowering::default(), &good, &other).is_err());
        }
    }

    #[test]
    fn opponent_counter_refuses_attached_recipient_with_distinct_controller() {
        let ability: ir::Ability = serde_json::from_value(serde_json::json!({
            "kind":"Static", "args": {"kind":"Ordinary",
                "affected":{"Objects":{"kind":"One","args":{"kind":"Source"}}},
                "changes":[]}
        }))
        .unwrap();
        let pump = Pump {
            measure: PumpMeasure::Counters(
                crate::CounterKind::Poison,
                crate::ability_spec::CounterCountSource::Opponents,
            ),
            power: 1,
            toughness: 1,
        };
        let affected = Affected::Selector(Box::new(selector(
            vec![PermanentType::Creature],
            Atoms {
                relation: Some(StaticObjectRelation::AttachedToSource),
                ..Atoms::default()
            },
        )));
        assert!(combine(&mut Lowering::default(), &ability, affected, &pump).is_err());
    }

    #[test]
    fn opponent_counter_static_compiles_normal_path_and_links() {
        use super::super::super::{CompilePath, tests::probe_source};
        let mut source = probe_source(
            "Creature — Horror",
            "This creature gets +1/+1 for each poison counter your opponents have.",
        );
        source.power = Some("2".into());
        source.toughness = Some("2".into());
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{result:?}");
        let card = result.unwrap();
        let ability = &card.abilities[0];
        assert_eq!(
            ability.static_selector.as_ref().unwrap().object_relation,
            StaticObjectRelation::Source
        );
        assert_eq!(
            vizier_content_magic::decode_static_operation(&ability.program).unwrap(),
            StaticOperation::ModifyPowerToughnessByOpponentCounters {
                counter: crate::CounterKind::Poison,
                power: 1,
                toughness: 1,
            }
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[cfg(test)]
mod wide_counter_tests {
    use super::super::super::{CompilePath, tests::probe_source};
    use super::*;
    use vizier_content_magic::StaticOperation;

    #[test]
    fn source_counters_scale_all_creatures_through_normal_compilation() {
        let source = probe_source(
            "Artifact",
            "All creatures get +1/+0 for each time counter on this artifact.",
        );
        let rules = crate::default_ruleset().unwrap();
        let (path, result) = crate::OracleGrammarCompiler::shared()
            .unwrap()
            .compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{result:?}");
        let card = result.unwrap();
        let ability = &card.abilities[0];
        let selector = ability.static_selector.as_ref().unwrap();
        assert_eq!(selector.permanent_types, [PermanentType::Creature]);
        assert_eq!(selector.object_relation, StaticObjectRelation::Any);
        assert_eq!(
            vizier_content_magic::decode_static_operation(&ability.program).unwrap(),
            StaticOperation::ModifyPowerToughnessBySourceCounters {
                counter: crate::CounterKind::Time,
                power: 1,
                toughness: 0
            }
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}
