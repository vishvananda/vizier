//! Select independently lowered spell bodies by the recorded kicker payment.
use oracle_ir_grammar::model::ir;
use vizier_rules::{ObjectPredicate, ObjectStateFact, QueryKind};

use super::context::{Lowered, Lowering, NodeCapability};
use super::frame::{self, NodeAbility};
use super::group::{GroupKind, NodeGroup, NodePart};
use super::mechanic::Parameters;
use super::mechanic_cast::NodeDeclaration;
use crate::gather::Gather as _;
use crate::{AdditionalCostExtension as Extension, AdditionalCostSpec, ManaCostExpr};

pub(super) fn lower(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    cost: &ir::Cost,
    paid: &ir::Ability,
    unpaid: &ir::Ability,
) -> Lowered<NodeAbility> {
    let gap = |lowering: &mut Lowering, gap: &'static str| {
        lowering.refuse("Ability", ability, NodeCapability::Engine(gap))
    };
    let (
        ir::Ability::Spell { announcement, .. },
        ir::Ability::Spell {
            announcement: kicked,
            ..
        },
    ) = (unpaid, paid)
    else {
        return Err(gap(lowering, "casting branch outside a spell"));
    };
    // A kicked spell that may choose more of its printed modes keeps them.
    let opens_modes = announcement.modes.is_some() && kicked.modes.is_some();
    if !opens_modes && (announcement.modes.is_some() || kicked.modes.is_some()) {
        return Err(gap(
            lowering,
            "mode choice that depends on a casting branch",
        ));
    }
    let (mana, components) = declared(lowering, ability, cost)?;
    if mana.symbols.iter().any(|symbol| {
        matches!(
            symbol,
            crate::ManaSymbol::Variable | crate::ManaSymbol::Generic(0)
        )
    }) {
        return Err(gap(
            lowering,
            "kicker cost with X or zero in a casting branch",
        ));
    }
    let body = if opens_modes {
        crate::oracle_node::entwine::kicker_modes(lowering, ability, paid, unpaid)?
    } else {
        let NodeAbility::Spell(ordinary) = frame::lower_ability(lowering, unpaid)? else {
            return Err(gap(lowering, "casting branch beside another ability"));
        };
        let NodeAbility::Spell(other) = frame::lower_ability(lowering, paid)? else {
            return Err(gap(lowering, "casting branch beside another ability"));
        };
        // Rule 601.2c: an additional target of the kicked spell is announced only
        // if the spell was kicked.
        // The divided total is read as the shares are announced, so the
        // kicker is elected before the targets (rules 601.2b and 601.2d).
        let divided = |spec: &ir::Announcement| {
            spec.targets
                .iter()
                .map(|target| target.distribute.clone())
                .collect::<Vec<_>>()
        };
        let branch = crate::CastingBranchSpec::Kicker;
        let mut body = if format!("{:?}", divided(announcement)) == format!("{:?}", divided(kicked))
        {
            let fact = QueryKind::SpellWasKicked;
            super::cast_branch::select(lowering, ability, ordinary, other, fact, branch)?
        } else {
            super::cast_branch::forms(lowering, ability, ordinary, other, branch)?
        };
        if body.modes.is_none() {
            super::cast_branch::admit(lowering, paid, &mut body.program)?;
        }
        body
    };
    // A shared scheduled payload belongs beside the spell. It needs its
    // own link and internal ordinal, without the spell's kicker identity.
    let mut body = body;
    let counted = body
        .scheduled
        .take_if(|_| vizier_content_magic::scheduled_count::schedule(&body.program).is_some());
    let mut parts = vec![NodePart::new(
        NodeAbility::Spell(body),
        "spell.kicker",
        "spell.kicker",
    )];
    if let Some(child) = counted {
        parts.push(*child);
    }
    Ok(NodeAbility::Group(Box::new(NodeGroup {
        kind: GroupKind::Mechanic,
        keyword: "Kicker",
        listed: false,
        declaration: Some(NodeDeclaration::Kicker(
            crate::KickerCost::once(mana),
            components,
        )),
        parts,
        catalog: None,
    })))
}

/// A repeatable mana-only kicker with no X of its own. The spell can
/// announce its multiplicity beside the X of the mana cost (rule 601.2b).
pub(super) fn multikicker(abilities: &[ir::Ability]) -> bool {
    abilities.iter().any(|mut ability| {
        while let ir::Ability::WithPresentation { ability: inner, .. } = ability {
            ability = inner;
        }
        matches!(ability, ir::Ability::Mechanic {
            mechanic: ir::Mechanic::Multikicker,
            cost: Some(cost),
            ..
        } if matches!(cost.parts.as_slice(), [ir::CostPart::Mana(symbols)]
            if !symbols.iter().any(|symbol| matches!(symbol, ir::ManaSymbol::X))))
    })
}

/// The mana of each "Kicker [cost]" that the card prints, in printed order.
pub(super) fn printed_costs(abilities: &[ir::Ability]) -> Vec<Vec<ir::ManaSymbol>> {
    abilities
        .iter()
        .filter_map(|ability| {
            let ability = if let ir::Ability::WithPresentation { ability, .. } = ability {
                ability.as_ref()
            } else {
                ability
            };
            let ir::Ability::Mechanic {
                mechanic: ir::Mechanic::Kicker,
                cost: Some(cost),
                ..
            } = ability
            else {
                return None;
            };
            let [ir::CostPart::Mana(symbols)] = cost.parts.as_slice() else {
                return None;
            };
            Some(symbols.clone())
        })
        .gather()
}

/// The mana of the alternative cost that the face prints as "you may pay ...
/// rather than pay this spell's mana cost" (rule 118.9), with or without a
/// condition.
pub(super) fn printed_alternative(abilities: &[ir::Ability]) -> Option<Vec<ir::ManaSymbol>> {
    abilities.iter().find_map(|mut ability| {
        while let ir::Ability::WithPresentation { ability: inner, .. } = ability {
            ability = inner;
        }
        let ir::Ability::Casting(rule) = ability else {
            return None;
        };
        let mut rule = rule;
        while let ir::CastingRule::If { rule: inner, .. } = rule {
            rule = inner;
        }
        let ir::CastingRule::AlternativeCost(cost) = rule else {
            return None;
        };
        let [ir::CostPart::Mana(symbols)] = cost.parts.as_slice() else {
            return None;
        };
        Some(symbols.clone())
    })
}

/// "Kicked with its [cost] kicker" (rule 702.33e) and "the [cost] cost was
/// paid" (rule 118.9) are facts of the source about a cost that its card
/// prints. `None` is another filter. The comparison is linear in the symbols
/// of the costs.
pub(super) fn named_cost(
    lowering: &mut Lowering,
    filter: &ir::ObjectFilter,
) -> Option<Lowered<ObjectPredicate>> {
    if let ir::ObjectFilter::AlternateCostPaid(cost) = filter {
        return Some(alternative_fact(lowering, filter, cost).map(ObjectPredicate::State));
    }
    let ir::ObjectFilter::KickedWith(cost) = filter else {
        return None;
    };
    Some(named_fact(lowering, filter, cost).map(ObjectPredicate::State))
}

fn alternative_fact(
    lowering: &mut Lowering,
    filter: &ir::ObjectFilter,
    cost: &[ir::Operand],
) -> Lowered<ObjectStateFact> {
    let named: Option<Vec<_>> = cost
        .iter()
        .map(super::craft_vocabulary::mana_symbol)
        .collect();
    if let (Some(symbols), Some(named)) = (lowering.alternative_cost.clone(), named) {
        let mut lowered = Vec::with_capacity(symbols.len());
        for symbol in &symbols {
            lowered.push(super::mechanic_cast::mana_symbol(lowering, symbol)?);
        }
        if lowered == named {
            return Ok(ObjectStateFact::AlternativeCostPaid);
        }
    }
    Err(lowering.refuse(
        "ObjectFilter",
        filter,
        NodeCapability::Slot("alternative cost that a condition names"),
    ))
}

fn named_fact(
    lowering: &mut Lowering,
    filter: &ir::ObjectFilter,
    cost: &[ir::Operand],
) -> Lowered<ObjectStateFact> {
    let named: Option<Vec<_>> = cost
        .iter()
        .map(super::craft_vocabulary::mana_symbol)
        .collect();
    let printed = lowering.kicker_costs.clone();
    let mut matched = Vec::new();
    if let ([_, _], Some(named)) = (printed.as_slice(), named) {
        for (position, symbols) in printed.iter().enumerate() {
            let mut lowered = Vec::with_capacity(symbols.len());
            for symbol in symbols {
                lowered.push(super::mechanic_cast::mana_symbol(lowering, symbol)?);
            }
            if lowered == named {
                matched.push(position);
            }
        }
    }
    match matched.as_slice() {
        [0] => Ok(ObjectStateFact::KickedWithFirst),
        [1] => Ok(ObjectStateFact::KickedWithSecond),
        _ => Err(lowering.refuse(
            "ObjectFilter",
            filter,
            NodeCapability::Slot("kicker cost that a condition names"),
        )),
    }
}

/// The kicker election discloses the paid permanents, not a card that the
/// cost takes from a hidden zone (`semantic_kicker_selection`).
const HIDDEN_CARD: NodeCapability =
    NodeCapability::Engine("a kicker cost that takes a card from a hidden zone");

/// Rule 702.33a: "Kicker [cost]" is mana, or one payment component that the
/// cast pays when its controller announces the kicker (rule 601.2b).
pub(super) fn declared(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    cost: &ir::Cost,
) -> Lowered<(ManaCostExpr, Vec<AdditionalCostSpec>)> {
    let (mana, part) = match cost.parts.as_slice() {
        [ir::CostPart::Mana(_)] | [] => {
            let mana = super::mechanic_cast::declared_cost(
                lowering,
                ability,
                Parameters {
                    cost: Some(cost),
                    amount: None,
                    filter: None,
                },
            )?;
            return Ok((mana, Vec::new()));
        }
        [part] => (
            ManaCostExpr {
                symbols: Vec::new(),
            },
            part,
        ),
        // "Kicker—{2}{R}, Sacrifice a land": the kicked cast pays the mana
        // and the component.
        [ir::CostPart::Mana(symbols), part] => {
            let mut symbols_of = Vec::with_capacity(symbols.len());
            for symbol in symbols {
                symbols_of.push(super::mechanic_cast::mana_symbol(lowering, symbol)?);
            }
            if symbols_of.contains(&crate::ManaSymbol::Variable) {
                return Err(lowering.refuse(
                    "Cost",
                    cost,
                    NodeCapability::Engine("a kicker cost with X beside a component"),
                ));
            }
            (
                ManaCostExpr {
                    symbols: symbols_of,
                },
                part,
            )
        }
        parts @ [_, _, ..] => {
            let gap = if parts
                .iter()
                .any(|part| matches!(part, ir::CostPart::Discard { .. }))
            {
                HIDDEN_CARD
            } else {
                NodeCapability::Engine("a kicker cost of several components")
            };
            return Err(lowering.refuse("Cost", cost, gap));
        }
    };
    let components = super::casting::components::lower(lowering, part)?;
    // The recipient boundary discloses paid permanents. It does not disclose
    // a card that a kicker cost takes from a hidden zone.
    match components {
        Some(components)
            if matches!(
                components.as_slice(),
                [AdditionalCostSpec::Sacrifice(_)
                    | AdditionalCostSpec::PayLife(_)
                    | AdditionalCostSpec::Exhaust(_)
                    | AdditionalCostSpec::Extension(
                        Extension::SacrificePermanents { .. }
                            | Extension::ReturnPermanentsToHand { .. }
                            | Extension::TapPermanentCount { .. }
                    )]
            ) =>
        {
            // The face prints its kicker components from their typed form.
            // A general object predicate has no such form.
            if components.iter().any(unprintable) {
                return Err(lowering.refuse(
                    "Cost",
                    cost,
                    NodeCapability::Engine("a kicker cost that the card face cannot print"),
                ));
            }
            Ok((mana, components))
        }
        Some(_) => Err(lowering.refuse("Cost", cost, HIDDEN_CARD)),
        None => Err(lowering.refuse("Cost", cost, super::cost_gaps::printed(part))),
    }
}

fn unprintable(component: &AdditionalCostSpec) -> bool {
    matches!(
        component,
        AdditionalCostSpec::Sacrifice(crate::TargetSpecPredicate::ObjectMatching { .. })
            | AdditionalCostSpec::Extension(
                Extension::SacrificePermanents {
                    predicate: crate::TargetSpecPredicate::ObjectMatching { .. },
                    ..
                } | Extension::ReturnPermanentsToHand {
                    predicate: crate::TargetSpecPredicate::ObjectMatching { .. },
                    ..
                } | Extension::TapPermanentCount {
                    predicate: crate::TargetSpecPredicate::ObjectMatching { .. },
                    ..
                }
            )
    )
}

#[cfg(test)]
#[test]
fn kicked_prefix_and_counted_counter_share_a_resumable_spell() {
    use vizier_rules::{ActionKind, Operation, ProposalKind, choice_prefix};

    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id": "7ccd666a-0d56-4fe3-b16b-d035bf2ad420",
        "name": "Protect the Negotiators", "layout": "normal",
        "mana_cost": "{1}{U}", "type_line": "Instant", "keywords": ["Kicker"],
        "oracle_text": concat!(
            "Kicker {W} (You may pay an additional {W} as you cast this spell.)\n",
            "If this spell was kicked, create a 1/1 white Soldier creature token.\n",
            "Counter target spell unless its controller pays {1} for each creature you control."
        )
    }))
    .unwrap();
    let (path, outcome) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, crate::oracle_node::CompilePath::Node, "{outcome:?}");
    let card = outcome.unwrap();
    assert!(card.kicker_costs[0].is_some());
    let [ability] = card.abilities.as_slice() else {
        panic!("both paragraphs must resolve as one spell");
    };
    assert_eq!(ability.spec.targets.len(), 1);
    let program = &ability.program;
    assert!(choice_prefix::staged_sequence(program));
    let [
        Operation::Query {
            kind: QueryKind::SpellWasKicked,
            out,
            ..
        },
        Operation::If {
            condition,
            then_operations,
            else_operations,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        panic!("expected the recorded kicker election in {program:?}");
    };
    assert_eq!(condition, out);
    for (branch, kicked) in [(then_operations, true), (else_operations, false)] {
        let creation = branch.iter().position(|op| {
            matches!(
                op,
                Operation::ProposeEvent {
                    kind: ProposalKind::CreateToken,
                    ..
                }
            )
        });
        assert_eq!(creation.is_some(), kicked);
        let payment = branch
            .iter()
            .position(|op| matches!(op, Operation::PayCost { .. }))
            .unwrap();
        assert!(creation.is_none_or(|index| index < payment));
        let Operation::PayCost { out, cost, payer } = &branch[payment] else {
            unreachable!();
        };
        assert!(!cost.mandatory);
        let from = creation.map_or(0, |index| index + 1);
        let reads = &branch[from..payment];
        assert!(reads.iter().any(|op| {
            matches!(op, Operation::Query { out, kind: QueryKind::ObjectSetSize, .. }
                if Some(*out) == cost.generic)
        }));
        assert!(reads.iter().any(|op| {
            matches!(op, Operation::Query { out, kind: QueryKind::TargetController, .. }
                if out == payer)
        }));
        assert!(branch[payment + 1..].iter().any(|op| {
            matches!(op, Operation::If { condition, then_operations, else_operations }
                if condition == out && then_operations.is_empty()
                    && else_operations.iter().any(|op| matches!(op,
                        Operation::ApplyAction { kind: ActionKind::CounterStackObject, .. })))
        }));
    }
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}
