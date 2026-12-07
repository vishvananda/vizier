//! Spell costs announced before resolution. A separate AST cost node and
//! its matching spell program produce one executable spell definition.

use super::{Lowered, Source, ability, target_move, tokens};
use crate::{
    AbilityAst, AdditionalCostExtension, AdditionalCostSpec, NumberExpr, NumberVariable,
    TargetSpecPredicate,
};
use oracle_ir_grammar::model::ir;

#[path = "compiler_oracle_grammar_damage_payment.rs"]
mod damage_payment;
#[path = "compiler_oracle_grammar_variable_spell_cost.rs"]
mod variable;

#[path = "compiler_oracle_grammar_exile_cost_return.rs"]
mod exile_return;

#[path = "compiler_oracle_grammar_target_count_cost.rs"]
mod target_count;

#[path = "compiler_oracle_grammar_independent_move_cost.rs"]
mod independent_move_cost;
#[path = "compiler_oracle_grammar_sacrificed_power_cards.rs"]
mod sacrificed_power_cards;

fn additional_cost_body(printed: &str) -> Option<&str> {
    let (heading, cost) = printed.split_once(", ")?;
    (heading == "As an additional cost to cast this spell").then_some(cost)
}

pub(in crate::compiler) fn link(
    abilities: &[ir::Ability],
    companions: &mut [Option<usize>],
) -> Vec<bool> {
    let mut shared = vec![false; abilities.len()];
    for (index, pair) in abilities.windows(2).enumerate() {
        if companions[index].is_none()
            && companions[index + 1].is_none()
            && (spell_cost(&pair[0]).is_some()
                || target_count::cost(&pair[0]).is_some()
                || damage_payment::restriction(semantic(&pair[0])).is_some())
            && matches!(semantic(&pair[1]), ir::Ability::Spell { .. })
        {
            companions[index + 1] = Some(index);
            shared[index + 1] = true;
        }
    }
    shared
}

pub(in crate::compiler) fn separate_clause(ability: &ir::Ability, clause: &str) -> bool {
    !clause.contains('\n')
        && (target_count::cost(ability)
            .is_some_and(|cost| target_count::matches_printed_cost(clause, ability, &cost))
            || (damage_payment::restriction(semantic(ability)).is_some()
                && clause.starts_with("Spend only ")))
}

pub(in crate::compiler) fn lower(
    prefix: &ir::Ability,
    spell: &ir::Ability,
    cost_ordinal: usize,
    source: Source<'_>,
) -> Option<Vec<Lowered>> {
    if let Some(cost) = target_count::cost(prefix) {
        target_count::matches_printed_cost(source.clause?, prefix, &cost).then_some(())?;
        return Some(vec![target_count::spell(semantic(spell), cost)?]);
    }
    if let Some(requirement) = damage_payment::restriction(semantic(prefix)) {
        if !separate_clause(prefix, source.clause?) {
            return None;
        }
        return Some(vec![damage_payment::spell(requirement, semantic(spell))?]);
    }
    let cost = spell_cost(prefix)?;
    let printed = source.clause?;
    let source = match &cost {
        AdditionalCostSpec::Extension(AdditionalCostExtension::Flash(cost)) => {
            let (lead, body) = printed.split_once('\n')?;
            matches_paid_flash(lead, cost).then_some(())?;
            Source {
                clause: Some(body),
                ..source
            }
        }
        AdditionalCostSpec::Extension(AdditionalCostExtension::Behold { grants_flash, .. }) => {
            let (lead, body) = printed.split_once('\n')?;
            if behold_prefix(lead) != Some(*grants_flash) {
                return None;
            }
            Source {
                clause: Some(body),
                ..source
            }
        }
        AdditionalCostSpec::Extension(AdditionalCostExtension::Waterbend(amount)) => {
            let (lead, body) = printed.split_once('\n')?;
            matches_waterbend(lead, *amount).then_some(())?;
            Source {
                clause: Some(body),
                ..source
            }
        }
        AdditionalCostSpec::Extension(AdditionalCostExtension::DiscardChosenCard) => {
            let (lead, body) = printed.split_once('\n')?;
            if lead.trim_end() != "As an additional cost to cast this spell, discard a card." {
                return None;
            }
            Source {
                clause: Some(body),
                ..source
            }
        }
        _ => {
            additional_cost_body(printed)?;
            source
        }
    };
    if let Some(lowered) = exile_return::spell(&cost, semantic(spell), cost_ordinal) {
        return Some(vec![lowered]);
    }
    if let Some(lowered) = sacrifice_mana_value(&cost, semantic(spell), cost_ordinal) {
        return Some(vec![lowered]);
    }
    if let AdditionalCostSpec::Sacrifice(predicate @ TargetSpecPredicate::PermanentTypes(types)) =
        &cost
        && types.as_slice() == [crate::PermanentType::Creature]
        && let Some((AbilityAst::SpellEffects(mut spell), syntax, mechanic)) =
            super::damage::sacrificed_power_spell(semantic(spell), cost_ordinal).or_else(|| {
                let (lead, _) = printed.split_once('\n')?;
                matches_sacrifice(lead, predicate).then_some(())?;
                sacrificed_power_cards::spell(semantic(spell), cost_ordinal)
            })
    {
        spell.additional_costs.push(cost);
        return Some(vec![(AbilityAst::SpellEffects(spell), syntax, mechanic)]);
    }
    let [(AbilityAst::SpellEffects(mut spell), syntax, mechanic)] =
        <[_; 1]>::try_from(ability(spell, false, None, None, source)?).ok()?
    else {
        return None;
    };
    if !spell.additional_costs.is_empty() {
        return None;
    }
    let (syntax, mechanic) = if mechanic == "library.search_creature_to_hand"
        && matches!(&cost,
            AdditionalCostSpec::Sacrifice(TargetSpecPredicate::PermanentTypes(types))
                if types.as_slice() == [crate::PermanentType::Creature])
    {
        (
            "library.search_controller_creature_to_hand_with_sacrifice",
            "cost.additional_payment_and_library.search_creature",
        )
    } else if mechanic == "zone.destroy"
        && matches!(cost, AdditionalCostSpec::PayLife(NumberExpr::Constant(amount)) if amount > 0)
    {
        ("spell.additional_pay_life", "cost.pay_life")
    } else {
        (syntax, mechanic)
    };
    spell.additional_costs.push(cost);
    Some(vec![(AbilityAst::SpellEffects(spell), syntax, mechanic)])
}

fn sacrifice_mana_value(
    cost: &AdditionalCostSpec,
    spell: &ir::Ability,
    cost_ordinal: usize,
) -> Option<Lowered> {
    use crate::compiler_costs;
    use ir::{Expr, ManaChoiceTiming, ManaProduction, ObjectFilter};

    let AdditionalCostSpec::Sacrifice(TargetSpecPredicate::PermanentTypes(types)) = cost else {
        return None;
    };
    let [sacrificed_type] = types.as_slice() else {
        return None;
    };
    let ir::Ability::Spell { announcement, body } = spell else {
        return None;
    };
    if !super::unannounced(announcement) {
        return None;
    }
    let ir::Operation::AddMana {
        players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        mana:
            ManaProduction::Repeat {
                amount,
                choice,
                production,
            },
        restriction,
    } = super::single_operation(body)?
    else {
        return None;
    };
    let (amount, added) = match amount {
        Expr::Add(left, right) => match left.as_ref() {
            Expr::Constant(extra) => (right.as_ref(), Some(u32::try_from(*extra).ok()?)),
            _ => return None,
        },
        amount => (amount, None),
    };
    if !matches!(
        casting_cost_object_property(amount, cost_ordinal),
        Some(ir::Property::ManaValue)
    ) {
        return None;
    }
    match (choice, production.as_ref(), added, restriction) {
        (ManaChoiceTiming::EachUnit, ManaProduction::ChooseOne(choices), None, None) => {
            let [first, second] = choices.as_slice() else {
                return None;
            };
            let first = colored_mana_unit(first)?;
            let second = colored_mana_unit(second)?;
            (first != second).then(|| {
                compiler_costs::mana_value_combination_ast(*sacrificed_type, [first, second])
            })
        }
        (
            ManaChoiceTiming::Once,
            ManaProduction::ChooseOne(choices),
            Some(added),
            Some(ir::ManaUse::CastSpell(ObjectFilter::CardType(kind))),
        ) => {
            let colors = choices
                .iter()
                .map(colored_mana_unit)
                .collect::<Option<Vec<_>>>()?;
            if colors != crate::ManaColor::ALL {
                return None;
            }
            Some(compiler_costs::chosen_color_mana_value_spell(
                *sacrificed_type,
                added,
                crate::ManaSpendRestrictionSpec::CastSpellWithPermanentType(
                    target_move::permanent_type(kind)?,
                ),
            ))
        }
        (ManaChoiceTiming::Once, production, None, None) => {
            Some(compiler_costs::fixed_mana_value_spell(
                *sacrificed_type,
                colored_mana_unit(production)?,
            ))
        }
        _ => None,
    }
}

pub(super) fn casting_cost_object_property(
    amount: &ir::Expr,
    cost_ordinal: usize,
) -> Option<&ir::Property> {
    let ir::Expr::ObjectProperty {
        object: ir::ObjectRef::Query { objects, index: 0 },
        property,
        information: ir::Information::CurrentOrLastKnown,
    } = amount
    else {
        return None;
    };
    let ir::ObjectSet::CostObjects {
        payment: ir::PaymentRef::Casting { ability },
        component,
        view: ir::CostObjectView::Inputs,
        phase: ir::ObjectPhase::Before,
    } = objects.as_ref()
    else {
        return None;
    };
    (usize::try_from(*ability).ok()? == cost_ordinal && component.as_slice() == [0])
        .then_some(property)
}

fn colored_mana_unit(production: &ir::ManaProduction) -> Option<crate::ManaColor> {
    super::mana::fixed_mana_unit(production).filter(|color| *color != crate::ManaColor::Colorless)
}

fn spell_cost(ability: &ir::Ability) -> Option<AdditionalCostSpec> {
    use ir::{CostPart, Expr, ObjectFilter as Filter, ObjectSet, ZoneScope};

    let ir::Ability::Casting(rule) = semantic(ability) else {
        return None;
    };
    if let ir::CastingRule::Flash {
        additional_cost: Some(cost),
    } = rule
    {
        if let Some(subtype) = behold_subtype(cost) {
            return Some(behold(subtype, None, true));
        }
        let mana = super::super::casting::parsed_mana_cost(cost)?;
        return (!mana.symbols.contains(&crate::ManaSymbol::Variable)).then_some(
            AdditionalCostSpec::Extension(AdditionalCostExtension::Flash(mana)),
        );
    }
    let ir::CastingRule::AdditionalCost {
        cost,
        optional: false,
        repetition: ir::CostRepetition::Once,
    } = rule
    else {
        return None;
    };
    if let Some(subtype) = behold_subtype(cost) {
        return Some(behold(subtype, None, false));
    }
    match cost.parts.as_slice() {
        [part]
            if let Some(cost) = variable::extra_cost(part).or_else(|| exile_return::cost(part)) =>
        {
            Some(cost)
        }
        [CostPart::Choice(alternatives)] => {
            let [selection, mana] = alternatives.as_slice() else {
                return None;
            };
            if let Some(amount) = super::generic_cost(mana).and_then(|n| u16::try_from(n).ok()) {
                if let Some(subtype) = behold_subtype(selection) {
                    return Some(behold(subtype, Some(amount), false));
                }
                return Some(AdditionalCostSpec::Extension(
                    AdditionalCostExtension::SacrificePermanentOrPay {
                        predicate: TargetSpecPredicate::PermanentTypes(sacrifice_types(
                            sacrifice_filter(selection)?,
                        )?),
                        amount,
                    },
                ));
            }
            let mana = super::super::casting::parsed_mana_cost(mana)?;
            if mana.symbols.is_empty()
                || mana.symbols.iter().any(|symbol| {
                    !matches!(
                        symbol,
                        crate::ManaSymbol::Generic(_) | crate::ManaSymbol::Kind(_)
                    )
                })
            {
                return None;
            }
            Some(AdditionalCostSpec::Extension(
                AdditionalCostExtension::SacrificePermanentOrPayMana {
                    predicate: TargetSpecPredicate::PermanentTypes(sacrifice_types(
                        sacrifice_filter(selection)?,
                    )?),
                    mana,
                },
            ))
        }
        [CostPart::Life(Expr::Constant(amount))] if *amount >= 0 => {
            Some(AdditionalCostSpec::PayLife(NumberExpr::Constant(*amount)))
        }
        [CostPart::Life(Expr::AnnouncedX)] => Some(AdditionalCostSpec::PayLife(
            NumberExpr::Variable(NumberVariable::ChosenX),
        )),
        [
            CostPart::Discard {
                count: Expr::Constant(1),
                filter: Filter::Any,
                random: false,
            },
        ] => Some(AdditionalCostSpec::Extension(
            AdditionalCostExtension::DiscardChosenCard,
        )),
        [CostPart::Waterbend(symbols)] => {
            let [ir::ManaSymbol::Generic(amount)] = symbols.as_slice() else {
                return None;
            };
            Some(AdditionalCostSpec::Extension(
                AdditionalCostExtension::Waterbend(u16::try_from(*amount).ok()?),
            ))
        }
        [CostPart::Sacrifice { .. }] => Some(AdditionalCostSpec::Sacrifice(
            match sacrifice_filter(cost)? {
                filter @ (Filter::CardType(_) | Filter::AnyOf(_)) => {
                    TargetSpecPredicate::PermanentTypes(sacrifice_types(filter)?)
                }
                Filter::Subtype(kind) => TargetSpecPredicate::PermanentSubtypes(vec![
                    tokens::creature_subtype(kind)?.to_owned(),
                ]),
                _ => return None,
            },
        )),
        [
            CostPart::Move {
                destination:
                    ir::MovementDestination::Exile {
                        visibility: ir::ExileVisibility::FaceUp,
                        arrival,
                    },
                selections,
            },
        ] if arrival.counters.is_empty() && arrival.states.is_empty() => {
            let [
                ir::CostObjectSelection {
                    choose: Some(ir::Count::Exactly(Expr::AnnouncedX)),
                    objects:
                        ObjectSet::Zone {
                            kind: ir::ObjectKind::Card,
                            scope:
                                ZoneScope::Players {
                                    zone: ir::EventZone::Graveyard,
                                    players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                                },
                            filter: Filter::Any,
                        },
                },
            ] = selections.as_slice()
            else {
                return None;
            };
            Some(AdditionalCostSpec::Extension(
                AdditionalCostExtension::ExileXCardsFromYourGraveyard,
            ))
        }
        _ => None,
    }
}

fn sacrifice_types(filter: &ir::ObjectFilter) -> Option<Vec<crate::PermanentType>> {
    use ir::ObjectFilter;
    let alternatives = match filter {
        ObjectFilter::CardType(_) => std::slice::from_ref(filter),
        ObjectFilter::AnyOf(alternatives) if !alternatives.is_empty() => alternatives.as_slice(),
        _ => return None,
    };
    alternatives
        .iter()
        .map(|filter| {
            let ObjectFilter::CardType(kind) = filter else {
                return None;
            };
            target_move::permanent_type(kind)
        })
        .collect()
}

fn sacrifice_filter(cost: &ir::Cost) -> Option<&ir::ObjectFilter> {
    use ir::{CostPart, Expr, ObjectSet, ZoneScope};
    let [
        CostPart::Sacrifice {
            choose: Some(ir::Count::Exactly(Expr::Constant(1))),
            objects:
                ObjectSet::Zone {
                    kind: ir::ObjectKind::Permanent,
                    scope: ZoneScope::Shared(ir::EventZone::Battlefield),
                    filter,
                },
        },
    ] = cost.parts.as_slice()
    else {
        return None;
    };
    Some(filter)
}

fn behold_subtype(cost: &ir::Cost) -> Option<&str> {
    let [
        ir::CostPart::Behold {
            count: ir::Expr::Constant(1),
            what,
        },
    ] = cost.parts.as_slice()
    else {
        return None;
    };
    let ir::Operand::Term {
        family,
        form,
        operands,
    } = what.as_ref()
    else {
        return None;
    };
    let [
        ir::Operand::Vocabulary {
            family: vocabulary,
            form: subtype,
        },
    ] = operands.as_slice()
    else {
        return None;
    };
    (family == "CardsInHand"
        && form == "IsCreatureType"
        && vocabulary == "CreatureType"
        && crate::compiler_clause_parts::recognized_creature_subtype(subtype))
    .then_some(subtype.as_str())
}

fn behold(subtype: &str, or_pay: Option<u16>, grants_flash: bool) -> AdditionalCostSpec {
    AdditionalCostSpec::Extension(AdditionalCostExtension::Behold {
        subtype: subtype.to_owned(),
        or_pay,
        grants_flash,
    })
}

fn behold_prefix(lead: &str) -> Option<bool> {
    if lead.starts_with("As an additional cost to cast this spell, behold ") {
        Some(false)
    } else {
        lead.starts_with("You may cast this spell as though it had flash if you behold ")
            .then_some(true)
    }
}

pub(in crate::compiler) fn split_standalone_costs<'a>(
    clauses: &[(usize, &'a str)],
    abilities: &[ir::Ability],
    spell_cost_bodies: &[bool],
) -> Option<Vec<(usize, &'a str)>> {
    let independent_cost = has_independent_additional_cost(clauses, abilities);
    let standalone = abilities
        .iter()
        .enumerate()
        .filter_map(|(index, ability)| {
            if spell_cost_bodies.get(index + 1) == Some(&true) {
                return None;
            }
            let cost = spell_cost(ability)?;
            (matches!(
                cost,
                AdditionalCostSpec::Extension(
                    AdditionalCostExtension::Flash(_) | AdditionalCostExtension::Waterbend(_)
                )
            ) || matches!(cost, AdditionalCostSpec::Sacrifice(_))
                && !matches!(
                    abilities.get(index + 1).map(semantic),
                    Some(ir::Ability::Spell { .. })
                ))
            .then_some(cost)
        })
        .collect::<Vec<_>>();
    let mut behold_costs = abilities
        .iter()
        .enumerate()
        .filter_map(|(index, ability)| {
            let AdditionalCostSpec::Extension(AdditionalCostExtension::Behold {
                grants_flash, ..
            }) = spell_cost(ability)?
            else {
                return None;
            };
            Some((
                grants_flash,
                spell_cost_bodies.get(index + 1) != Some(&true),
            ))
        })
        .peekable();
    if standalone.is_empty() && behold_costs.peek().is_none() && !independent_cost {
        return None;
    }
    let mut split = Vec::with_capacity(clauses.len());
    for &(start, clause) in clauses {
        let lead = clause.lines().next().unwrap_or_default();
        let independent_heading = independent_cost && additional_cost_body(lead).is_some();
        let standalone_behold = behold_prefix(lead)
            .is_some_and(|grants_flash| behold_costs.next() == Some((grants_flash, true)));
        let standalone_cost = standalone.iter().any(|cost| match cost {
            AdditionalCostSpec::Extension(AdditionalCostExtension::Flash(cost)) => {
                matches_paid_flash(lead, cost)
            }
            AdditionalCostSpec::Extension(AdditionalCostExtension::Waterbend(amount)) => {
                matches_waterbend(lead, *amount)
            }
            AdditionalCostSpec::Sacrifice(predicate) => matches_sacrifice(lead, predicate),
            _ => false,
        });
        if let Some((lead, rest)) = clause.split_once('\n')
            && (standalone_behold || standalone_cost || independent_heading)
        {
            // Reminder removal preserves byte offsets by padding the lead line.
            let body = rest.trim_start();
            split.push((start, lead.trim_end()));
            split.push((start + clause.len() - body.len(), body));
        } else {
            split.push((start, clause));
        }
    }
    Some(split)
}

fn has_independent_additional_cost(clauses: &[(usize, &str)], abilities: &[ir::Ability]) -> bool {
    let mut prefixes = clauses
        .iter()
        .filter(|(_, clause)| additional_cost_body(clause).is_some());
    if prefixes.next().is_none() || prefixes.next().is_some() {
        return false;
    }
    // A single additional cost and heading can stand alone when the AST has
    // no spell body to own them.
    abilities
        .iter()
        .map(semantic)
        .try_fold(false, |found, ability| match ability {
            ir::Ability::Spell { .. } => None,
            ir::Ability::Casting(ir::CastingRule::AdditionalCost { .. }) => {
                (!found).then_some(true)
            }
            _ => Some(found),
        })
        == Some(true)
}

pub(super) fn standalone(ability: &ir::Ability, clause: Option<&str>) -> Option<Lowered> {
    let cost = spell_cost(ability).or_else(|| independent_move_cost::cost(semantic(ability)))?;
    let printed = clause?;
    let mechanic = match &cost {
        AdditionalCostSpec::Extension(AdditionalCostExtension::Waterbend(amount))
            if matches_waterbend(printed, *amount) =>
        {
            "casting.waterbend"
        }
        AdditionalCostSpec::Extension(AdditionalCostExtension::Flash(cost))
            if matches_paid_flash(printed, cost) =>
        {
            "casting.paid_flash"
        }
        AdditionalCostSpec::Extension(AdditionalCostExtension::Behold { grants_flash, .. })
            if !printed.contains('\n') && behold_prefix(printed) == Some(*grants_flash) =>
        {
            "casting.behold"
        }
        AdditionalCostSpec::Sacrifice(predicate) if matches_sacrifice(printed, predicate) => {
            "casting.sacrifice_permanent"
        }
        _ => independent_move_cost::mechanic(&cost, printed)?,
    };
    let AbilityAst::SpellEffects(mut spell) =
        crate::ability_spec::spell_effects(Vec::new(), Vec::new(), None)
    else {
        unreachable!();
    };
    spell.additional_costs.push(cost);
    Some((AbilityAst::SpellEffects(spell), mechanic, mechanic))
}

fn matches_sacrifice(printed: &str, predicate: &TargetSpecPredicate) -> bool {
    let TargetSpecPredicate::PermanentTypes(types) = predicate else {
        return false;
    };
    let Some(noun) = additional_cost_body(printed.trim_end())
        .and_then(|cost| cost.strip_prefix("sacrifice "))
        .and_then(|noun| noun.strip_prefix("a ").or_else(|| noun.strip_prefix("an ")))
        .and_then(|noun| noun.strip_suffix('.'))
    else {
        return false;
    };
    let mut names = noun.split(" or ");
    types.iter().all(|kind| {
        names
            .next()
            .is_some_and(|name| name.eq_ignore_ascii_case(kind.oracle_name()))
    }) && names.next().is_none()
}

fn matches_paid_flash(printed: &str, cost: &crate::ManaCostExpr) -> bool {
    let Some(printed_mana) = crate::compiler_paid_flash::printed_additional_mana(printed) else {
        return false;
    };
    let mana = super::super::casting::printed_mana(cost);
    !mana.is_empty() && printed_mana == mana
}

fn matches_waterbend(printed: &str, amount: u16) -> bool {
    printed.trim_end()
        == format!("As an additional cost to cast this spell, waterbend {{{amount}}}.")
}

pub(super) fn cleanup_flash(rule: &ir::CastingRule) -> Option<Lowered> {
    use ir::{EventSpec, ObjectRef, ObjectSet, Operand, Operation, PlayerRef, PlayerSet};
    let ir::CastingRule::FlashWithRider(rider) = rule else {
        return None;
    };
    let Operand::Program(program) = rider.as_ref() else {
        return None;
    };
    let Operation::CreateDelayedTrigger {
        event,
        start: ir::DelayedStart::Immediately,
        expires: None,
        intervening_if: None,
        body,
    } = super::single_operation(program)?
    else {
        return None;
    };
    if !matches!(
        event.as_ref(),
        EventSpec::Turn {
            point: ir::TurnPoint::CleanupStepBegins,
            players: PlayerSet::All,
        }
    ) {
        return None;
    }
    let is_permanent_the_spell_became = |object: &ObjectRef| {
        matches!(
            object,
            ObjectRef::Earlier {
                what: ir::EarlierObjects::SpellBecame,
                by: None
            }
        )
    };
    matches!(
        super::single_operation(body)?,
        Operation::Sacrifice {
            players: PlayerSet::One(PlayerRef::ControllerOf(controlled)),
            objects: ObjectSet::One(permanent),
            choose: None,
        } if is_permanent_the_spell_became(controlled) && is_permanent_the_spell_became(permanent)
    )
    .then(crate::compiler_flash_cleanup::cleanup_sacrifice)
}

fn semantic(mut ability: &ir::Ability) -> &ir::Ability {
    while let ir::Ability::WithPresentation { ability: inner, .. } = ability {
        ability = inner;
    }
    ability
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn printed_casting_costs_bind_to_the_typed_mana_and_label() {
        let paid_flash =
            "You may cast this spell as though it had flash if you pay {2} more to cast it.";
        let mana = crate::ManaCostExpr {
            symbols: vec![crate::ManaSymbol::Generic(2)],
        };
        assert!(matches_paid_flash(paid_flash, &mana));
        assert!(!matches_paid_flash(
            &paid_flash.replace("{2}", "{3}"),
            &mana
        ));
        assert!(!matches_paid_flash(
            &paid_flash.replace("this spell", "target spell"),
            &mana
        ));

        let open = ir::Ability::Casting(ir::CastingRule::AdditionalCost {
            cost: ir::Cost {
                parts: vec![ir::CostPart::Mana(vec![ir::ManaSymbol::Generic(2)])],
            },
            optional: false,
            repetition: ir::CostRepetition::TargetsBeyond(1),
        });
        let heading = "This spell costs {2} more to cast for each target beyond the first.";
        assert!(separate_clause(&open, heading));
        assert!(!separate_clause(&open, &heading.replace("{2}", "{3}")));
        let labeled = ir::Ability::WithPresentation {
            label: Some("Strive".into()),
            reminder: false,
            ability: Box::new(open),
        };
        let multi_line =
            format!("Strive — {heading}\nAny number of target creatures can't block this turn.");
        assert!(target_count::matches_printed_cost(
            &multi_line,
            &labeled,
            &mana
        ));
        assert!(!separate_clause(&labeled, &multi_line));
        assert!(!target_count::matches_printed_cost(
            &multi_line.replace("Strive", "Ferocious"),
            &labeled,
            &mana
        ));
    }
}
