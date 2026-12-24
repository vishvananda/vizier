//! Companion conditions describe the starting deck (rule 702.139a).
use super::context::{Lowered, Lowering, NodeCapability};
use super::frame::NodeAbility;
use super::static_ability::NodeStatic;
use oracle_ir_grammar::model::{
    ir,
    mtg_types::{CardType, SubType},
};
use vizier_content_magic::CompanionCondition as Condition;

pub(super) fn lower(lowering: &mut Lowering, condition: &ir::Operand) -> Lowered<NodeAbility> {
    let condition = decode(condition).ok_or_else(|| {
        lowering.refuse(
            "Ability::Companion",
            condition,
            NodeCapability::Slot("companion deck condition"),
        )
    })?;
    Ok(NodeAbility::Static(NodeStatic {
        contribution: None,
        effects: Vec::new(),
        program: vizier_content_magic::companion_program(condition),
        zones: Some(vec![crate::AbilityZone::Sideboard]),
        grant: None,
        additional_costs: Vec::new(),
        event_body: None,
    }))
}

fn decode(condition: &ir::Operand) -> Option<Condition> {
    use ir::{ObjectFilter as F, Operand as O};
    let O::Term {
        family,
        form,
        operands,
    } = condition
    else {
        return None;
    };
    if family != "Companion" {
        return None;
    }
    match (form.as_str(), operands.as_slice()) {
        ("AllCardsPassFilter", [O::Filter(filter)]) => all_cards(filter),
        ("NoCardPassesFilter", [O::Filter(F::State(ir::ObjectState::RepeatedManaSymbol))]) => {
            Some(Condition::NoRepeatedManaSymbol)
        }
        ("EachCardPassesFilter", [O::Filter(domain), O::Filter(test)]) => each_card(domain, test),
        (
            "EachCardPassesGroupFilter",
            [
                O::Filter(F::Not(domain)),
                O::Term {
                    family,
                    form,
                    operands,
                },
            ],
        ) if matches!(domain.as_ref(), F::CardType(CardType::Land))
            && family == "GroupFilter"
            && operands.is_empty() =>
        {
            match form.as_str() {
                "DifferentNames" => Some(Condition::DistinctNonlandNames),
                "ShareACardType" => Some(Condition::CommonNonlandCardType),
                _ => None,
            }
        }
        ("IncreaseStartingDeckSize", [O::Number(ir::Expr::Constant(amount))]) => Some(
            Condition::AdditionalStartingCards(u32::try_from(*amount).ok()?),
        ),
        _ => None,
    }
}

fn all_cards(filter: &ir::ObjectFilter) -> Option<Condition> {
    use ir::{Comparison as C, ObjectFilter as F};
    if let F::AnyOf(filters) = filter {
        let ([F::CardType(CardType::Land), other] | [other, F::CardType(CardType::Land)]) =
            filters.as_slice()
        else {
            return None;
        };
        return match mana_value(other)? {
            (C::SameParity, 1) => Some(Condition::OddNonlandManaValues),
            (C::GreaterOrEqual, amount) => Some(Condition::MinimumNonlandManaValue(amount)),
            _ => None,
        };
    }
    matches!(mana_value(filter)?, (C::SameParity, 0)).then_some(Condition::EvenManaValues)
}

fn each_card(domain: &ir::ObjectFilter, test: &ir::ObjectFilter) -> Option<Condition> {
    use ir::ObjectFilter as F;
    match (domain, test) {
        (F::CardType(CardType::Creature), F::AnyOf(types)) => {
            let expected = [
                SubType::Cat,
                SubType::Elemental,
                SubType::Nightmare,
                SubType::Dinosaur,
                SubType::Beast,
            ];
            (types.len() == expected.len()
                && expected.iter().all(|kind| {
                    types
                        .iter()
                        .any(|item| matches!(item, F::Subtype(actual) if std::mem::discriminant(actual) == std::mem::discriminant(kind)))
                }))
            .then_some(Condition::CreatureSubtypes)
        }
        (F::AnyOf(types), test) if permanent_types(types) => {
            if matches!(test, F::HasActivatedAbility(ir::ActivationFilter::Any)) {
                return Some(Condition::PermanentsHaveActivatedAbilities);
            }
            match mana_value(test)? {
                (ir::Comparison::LessOrEqual, amount) => {
                    Some(Condition::MaximumPermanentManaValue(amount))
                }
                _ => None,
            }
        }
        _ => None,
    }
}

fn permanent_types(types: &[ir::ObjectFilter]) -> bool {
    use ir::ObjectFilter as F;
    let expected = [
        CardType::Artifact,
        CardType::Battle,
        CardType::Creature,
        CardType::Enchantment,
        CardType::Land,
        CardType::Planeswalker,
    ];
    types.len() == expected.len()
        && expected.iter().all(|kind| {
            types
                .iter()
                .any(|item| matches!(item, F::CardType(actual) if std::mem::discriminant(actual) == std::mem::discriminant(kind)))
        })
}

fn mana_value(filter: &ir::ObjectFilter) -> Option<(&ir::Comparison, u32)> {
    let ir::ObjectFilter::Property {
        property: ir::Property::ManaValue,
        test:
            ir::NumberTest::Compare {
                comparison,
                value: ir::Expr::Constant(value),
            },
    } = filter
    else {
        return None;
    };
    Some((comparison, u32::try_from(*value).ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::oracle_node::CompilePath;
    fn source(text: &str) -> crate::CardSource {
        serde_json::from_value(serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000cbd1","name":"Companion Deck Witness","layout":"normal","mana_cost":"{3}","type_line":"Creature — Cat","power":"3","toughness":"3","oracle_text":text,"keywords":["Companion"]})).unwrap()
    }
    #[test]
    fn supported_printed_conditions_use_verified_outside_game_programs() {
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        for expected in Condition::PRINTED {
            let text = format!("Companion — {}", expected.rules_text());
            let (path, card) = compiler.compile_with_path(&source(&text), &rules);
            assert_eq!(path, CompilePath::Node, "{text}: {card:?}");
            let card = card.unwrap();
            let ability = &card.abilities[0];
            assert!(ability.spec.effects.is_empty(), "{text}");
            assert_eq!(
                vizier_content_magic::decode_companion(&ability.program),
                Some(expected),
                "{text}"
            );
            assert_eq!(
                ability.spec.active_zones,
                vec![crate::AbilityZone::Sideboard]
            );
            let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
            let catalog = crate::build_catalog(vec![card], &linked).unwrap();
            vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        }
    }
    #[test]
    fn unknown_terms_and_invalid_operands_are_refused() {
        for condition in [
            ir::Operand::Term {
                family: "Wrong".into(),
                form: "IncreaseStartingDeckSize".into(),
                operands: vec![ir::Operand::Number(ir::Expr::Constant(20))],
            },
            ir::Operand::Term {
                family: "Companion".into(),
                form: "IncreaseStartingDeckSize".into(),
                operands: vec![ir::Operand::Number(ir::Expr::Constant(-1))],
            },
            ir::Operand::Term {
                family: "Companion".into(),
                form: "IncreaseStartingDeckSize".into(),
                operands: vec![ir::Operand::Number(ir::Expr::AnnouncedX)],
            },
            ir::Operand::Term {
                family: "Companion".into(),
                form: "NoCardPassesFilter".into(),
                operands: vec![ir::Operand::Filter(ir::ObjectFilter::Any)],
            },
            ir::Operand::Term {
                family: "Companion".into(),
                form: "Unknown".into(),
                operands: vec![],
            },
        ] {
            let mut lowering = Lowering::default();
            assert!(lower(&mut lowering, &condition).is_err());
            assert_eq!(
                lowering.into_refusals()[0].capability,
                NodeCapability::Slot("companion deck condition")
            );
        }
    }
}
