//! Shared count-scaled continuous modifiers and mana production.
use crate::{AbilityAst, CharacteristicCount, EffectSpec, StaticPermanentSelector};
use std::collections::BTreeSet;
use vizier_content_text::effect::CountBasis;
use vizier_core::CanonicalHasher;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, ContributionKind, IR_VERSION, Operation, Program,
    ProgramKind, QueryKind, Register, ValueType,
};

#[path = "compiler_count_scaled_attached.rs"]
pub(crate) mod attached;

pub(super) fn power_toughness_ast(
    selector: StaticPermanentSelector,
    count: CountBasis<CharacteristicCount, StaticPermanentSelector>,
    power: i64,
    toughness: i64,
) -> AbilityAst {
    crate::ability_spec::static_effect_ast(EffectSpec::Primitive(
        crate::EffectPrimitive::ScaleCharacteristics {
            changes: crate::CharacteristicValues {
                values: [power, toughness],
                keys: std::marker::PhantomData,
            },
            count,
            selector,
        },
    ))
}

pub(super) fn lower_mana(effect: &EffectSpec) -> Option<Program> {
    let crate::EffectSpec::Primitive(crate::EffectPrimitive::ProduceResources {
        choices,
        recipient: crate::ResourceRecipient::ActivatingPlayer,
        stored_kind: None,
        dynamic_count: Some(crate::ResolutionNumberExpression::SourceCharacteristicCount { count }),
        validation: false,
    }) = effect
    else {
        return None;
    };
    let (colors, amount) = crate::ability_spec::uniform_mana_outputs(choices)?;
    let [color] = colors.as_slice() else {
        return None;
    };
    (amount == 1).then_some(())?;
    Some(characteristic_mana(*count, *color))
}

pub(crate) fn characteristic_mana(count: CharacteristicCount, color: crate::ManaColor) -> Program {
    let player = Register::new(0, ValueType::Player);
    let source = Register::new(1, ValueType::Object);
    let selector = Register::new(2, ValueType::Int);
    let amount = Register::new(3, ValueType::Int);
    let resource = Register::new(4, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ActivatedCost,
        parameters: vec![player, source],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::StateQuery,
            Capability::CoreAction(ActionKind::AddResource),
        ]),
        operations: vec![
            Operation::ConstInt {
                out: selector,
                value: count.runtime_tag(),
            },
            Operation::Query {
                out: amount,
                kind: QueryKind::ObjectCharacteristicCount,
                inputs: vec![source, selector],
            },
            Operation::ConstInt {
                out: resource,
                value: color as i64,
            },
            Operation::ApplyAction {
                kind: ActionKind::AddResource,
                inputs: vec![player, resource, amount],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

pub(super) fn hash_effect(hash: &mut CanonicalHasher, effect: &EffectSpec) -> bool {
    match effect {
        EffectSpec::Primitive(crate::EffectPrimitive::ScaleCharacteristics {
            changes:
                crate::CharacteristicValues {
                    values: [power, toughness],
                    keys: std::marker::PhantomData,
                },
            count: CountBasis::Measure(count),
            selector,
        }) => {
            hash.extended_tag(crate::semantic_tag::continuous::EFFECT_COUNT_SCALED_POWER_TOUGHNESS);
            hash.i64(count.runtime_tag());
            hash.i64(*power);
            hash.i64(*toughness);
            crate::hash::hash_static_selector(hash, selector);
        }
        _ => return false,
    }
    true
}

pub(super) fn lower_static(effect: &EffectSpec) -> Option<Program> {
    let (count, power, toughness) = match effect {
        EffectSpec::Primitive(crate::EffectPrimitive::ScaleCharacteristics {
            changes:
                crate::CharacteristicValues {
                    values: [power, toughness],
                    keys: std::marker::PhantomData,
                },
            count: CountBasis::Measure(count),
            ..
        }) => (*count, *power, *toughness),
        EffectSpec::DistinctLandTypePowerToughness {
            power, toughness, ..
        } => (
            CharacteristicCount::SourceControllerBasicLandTypes,
            *power,
            *toughness,
        ),
        _ => return None,
    };
    Some(static_power_toughness_program(count, power, toughness))
}

pub(super) fn static_power_toughness_program(
    count_kind: CharacteristicCount,
    power: i64,
    toughness: i64,
) -> Program {
    counted_pump(&Measure::Source(count_kind), power, toughness)
}

/// The object whose characteristic is read is independent of the object
/// receiving the contribution. A subtype query always excludes the source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Measure {
    Source(CharacteristicCount),
    Subject(CharacteristicCount),
    OtherControlledSubtype(String),
}

pub(super) fn counted_pump(measure: &Measure, power: i64, toughness: i64) -> Program {
    let source = Register::new(0, ValueType::Object);
    let mut parameters = vec![source];
    let object = if matches!(measure, Measure::Subject(_)) {
        let subject = Register::new(7, ValueType::Object);
        parameters.push(subject);
        subject
    } else {
        source
    };
    let (selector, operand, kind) = match measure {
        Measure::Source(count) | Measure::Subject(count) => {
            let out = Register::new(1, ValueType::Int);
            (
                out,
                Operation::ConstInt {
                    out,
                    value: count.runtime_tag(),
                },
                QueryKind::ObjectCharacteristicCount,
            )
        }
        Measure::OtherControlledSubtype(subtype) => {
            let out = Register::new(1, ValueType::Subtype);
            (
                out,
                Operation::ConstSubtype {
                    out,
                    value: subtype.clone(),
                },
                QueryKind::ObjectOtherControlledSubtypeCount,
            )
        }
    };
    let count = Register::new(2, ValueType::Int);
    let power_factor = Register::new(3, ValueType::Int);
    let toughness_factor = Register::new(4, ValueType::Int);
    let power_amount = Register::new(5, ValueType::Int);
    let toughness_amount = Register::new(6, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters,
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::StateQuery]),
        operations: vec![
            operand,
            Operation::Query {
                out: count,
                kind,
                inputs: vec![object, selector],
            },
            Operation::ConstInt {
                out: power_factor,
                value: power,
            },
            Operation::ConstInt {
                out: toughness_factor,
                value: toughness,
            },
            Operation::CheckedMultiply {
                out: power_amount,
                left: count,
                right: power_factor,
            },
            Operation::CheckedMultiply {
                out: toughness_amount,
                left: count,
                right: toughness_factor,
            },
            Operation::EmitContribution {
                kind: ContributionKind::ModifyPowerToughness,
                inputs: vec![power_amount, toughness_amount],
            },
            Operation::Return,
        ],
    }
}

#[cfg(test)]
#[path = "compiler_count_scaled_tests.rs"]
pub(crate) mod tests;

#[cfg(test)]
mod printed_keruga_tests {
    const TEXT: &str = "Companion — Your starting deck contains only cards with mana value 3 or greater and land cards. (If this card is your chosen companion, you may put it into your hand from outside the game for {3} as a sorcery.)\nWhen Keruga enters, draw a card for each other permanent you control with mana value 3 or greater.";
    fn source(text: &str) -> String {
        serde_json::json!({"oracle_id":"ca5121b2-e6d9-40bc-a2d2-05852c4efbe8", "name":"Keruga, the Macrosage", "layout":"normal", "mana_cost":"{3}{G/U}{G/U}", "type_line":"Legendary Creature — Dinosaur Hippo", "oracle_text":text, "power":"5", "toughness":"4", "keywords":["Companion"]}).to_string()
    }
    #[test]
    fn printed_keruga_compiles_and_renders_both_clauses() {
        let source = source(TEXT);
        let card = crate::compile_oracle_fixture(&source, &crate::default_ruleset().unwrap())
            .expect("complete printed Keruga");
        let evidence = crate::draft_evidence(std::slice::from_ref(&card)).expect("evidence");
        let artifact =
            crate::compile_oracle_fixture_artifact(&source, &evidence).expect("artifact");
        let pack = crate::load_cardpack(&artifact).expect("pack");
        let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(&pack.catalog).unwrap(),
            "Companion — Your starting deck contains only cards with mana value 3 or greater and land cards.\nWhen Keruga enters, draw a card for each other permanent you control with mana value 3 or greater."
        );
    }
    #[test]
    fn keruga_counted_draw_retains_changed_set_qualifiers() {
        use vizier_rules::{
            IntegerComparison, ObjectNumber, ObjectPredicate as P, Operation as Op,
        };
        let rules = crate::default_ruleset().unwrap();
        let compiled = crate::compile_oracle_fixture(&source(TEXT), &rules).unwrap();
        let original = &compiled
            .abilities
            .iter()
            .find(|ability| ability.program.kind == vizier_rules::ProgramKind::TriggerResolution)
            .expect("printed object count")
            .program;
        let required = P::All(vec![
            P::ControlledBy(0),
            P::Not(Box::new(P::SameObject(1))),
            P::Compare {
                number: ObjectNumber::ManaValue,
                comparison: IntegerComparison::GreaterThanOrEqual,
                value: 3,
            },
        ]);
        assert!(matches!(original.operations.as_slice(), [
            Op::ResolveRegion { kind: vizier_rules::RegionKind::Battlefield, .. },
            Op::Select { out: all, .. },
            Op::SelectMatching { predicate, objects, out: selected, inputs, .. },
            Op::Query { kind: vizier_rules::QueryKind::ObjectSetSize, inputs: counted, out: count },
            Op::ProposeEvent { kind: vizier_rules::ProposalKind::Draw, inputs: drawn },
            Op::Return,
        ] if *predicate == required && objects == all && inputs == &original.parameters
            && counted.as_slice() == [*selected] && drawn.as_slice() == [original.parameters[0], *count]));
        for mutation in [
            TEXT.replace("each other permanent", "each permanent"),
            TEXT.replace("permanent you control", "permanent an opponent controls"),
            TEXT.replace("other permanent", "other creature"),
            TEXT.replace(
                "permanent you control with mana value 3 or greater",
                "permanent you control with mana value 3 or less",
            ),
        ] {
            if let Ok(card) = crate::compile_oracle_fixture(&source(&mutation), &rules) {
                assert!(
                    card.abilities
                        .iter()
                        .all(|ability| &ability.program != original),
                    "{mutation}"
                );
            }
        }
    }
}
