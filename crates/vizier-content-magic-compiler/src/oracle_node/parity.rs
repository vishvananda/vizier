//! A pair of complementary count tests can share one battlefield query
//! when neither branch changes the population (rule 608.2c).
use super::{NodeBody, mana, vocabulary};
use crate::{
    ManaColor, NumberExpr,
    compiler_continuous_effect::{
        combat_set_pump,
        parity::{self, ParityBranch},
    },
};
use oracle_ir_grammar::model::{ir, mtg_types::CardType};
use vizier_rules::{Program, ProgramKind};

pub(crate) fn permanent_count_is_even(condition: &ir::Condition) -> Option<bool> {
    use ir::{Condition, Expr, NumberTest, ObjectFilter};
    let Condition::Compare {
        left: Expr::CountObjects(objects),
        test:
            NumberTest::Compare {
                comparison: ir::Comparison::SameParity,
                value: Expr::Constant(parity @ (0 | 1)),
            },
    } = condition
    else {
        return None;
    };
    matches!(objects.battlefield_filter()?, ObjectFilter::Any).then_some(*parity == 0)
}

pub(super) fn lower(body: &ir::Program) -> Option<NodeBody> {
    let [first, second] = body.instructions.as_slice() else {
        return None;
    };
    let (first_even, first) = branch(first)?;
    let (second_even, second) = branch(second)?;
    if first_even == second_even {
        return None;
    }
    let (odd, even) = if first_even {
        (second, first)
    } else {
        (first, second)
    };
    Some(NodeBody {
        continuous: parity::contributions(&odd, &even),
        ..NodeBody::from_program(parity::resolution(odd.pump, even.pump))
    })
}

fn branch(instruction: &ir::Instruction) -> Option<(bool, ParityBranch<Program>)> {
    let ir::Instruction::If {
        condition,
        then,
        otherwise,
    } = instruction
    else {
        return None;
    };
    if !otherwise.instructions.is_empty() {
        return None;
    }
    let even = permanent_count_is_even(condition)?;
    let [
        ir::Instruction::Effect {
            operation: change, ..
        },
        ir::Instruction::Effect { operation, .. },
    ] = then.instructions.as_slice()
    else {
        return None;
    };
    let pump = creature_change(change)?;
    let (land_type, output, amount) = if even {
        (colorless_instead(operation)?, ManaColor::Colorless, None)
    } else {
        let (land, production) = mana::tap_bonus(operation)?;
        (
            land,
            vocabulary::fixed_color(mana::one_unit(production)?)?,
            Some(1),
        )
    };
    Some((
        even,
        ParityBranch {
            pump,
            land_type,
            output,
            amount,
        },
    ))
}

fn creature_change(operation: &ir::Operation) -> Option<Program> {
    use ir::{Expr::Constant, ObjectFilter as Filter};
    let ir::Operation::CreateContinuousEffect {
        source: ir::ObjectRef::Source,
        affected: ir::EffectSubjects::Objects(objects),
        changes,
        duration: ir::Duration::EndOfTurn,
        evaluation: ir::EffectEvaluation::Snapshot,
    } = operation
    else {
        return None;
    };
    let Filter::AllOf(filters) = objects.battlefield_filter()? else {
        return None;
    };
    let ([Filter::CardType(CardType::Creature), Filter::Color(color)]
    | [Filter::Color(color), Filter::CardType(CardType::Creature)]) = filters.as_slice()
    else {
        return None;
    };
    let color = vocabulary::fixed_color(color).filter(|value| *value != ManaColor::Colorless)?;
    let [
        ir::Change::Pump {
            power: Constant(power),
            toughness: Constant(toughness),
        },
    ] = changes.as_slice()
    else {
        return None;
    };
    let selection = crate::MagicCharacteristicSetSelection {
        color: Some(color),
        attacking: false,
        blocking: false,
        exclude_source: false,
        selector: None,
        relation: crate::MagicCharacteristicSetRelation::Any,
    };
    Some(combat_set_pump(
        &[
            NumberExpr::Constant(*power),
            NumberExpr::Constant(*toughness),
        ],
        &selection,
        false,
        crate::EffectDuration::UntilEndOfTurn,
        ProgramKind::TriggerResolution,
    ))
}

fn colorless_instead(operation: &ir::Operation) -> Option<crate::BasicLandType> {
    use ir::{ObjectFilter, Operand, PlayerSet};
    let ir::Operation::GameEffect {
        until: ir::Duration::EndOfTurn,
        effect,
    } = operation
    else {
        return None;
    };
    let Operand::Term {
        family,
        form,
        operands,
    } = effect.as_ref()
    else {
        return None;
    };
    if family != "GameEffect" || form != "PermanentsTappedByPlayerForManaProduceColorlessInstead" {
        return None;
    }
    let [Operand::Objects(objects), Operand::Players(PlayerSet::All)] = operands.as_slice() else {
        return None;
    };
    let ObjectFilter::Subtype(kind) = objects.battlefield_filter()? else {
        return None;
    };
    crate::compiler_clause_parts::basic_land_subtype(vocabulary::basic_land_type_name(kind)?)
}

#[cfg(test)]
#[test]
fn parity_shares_the_permanent_count_and_preserves_both_mana_changes() {
    use super::{CompilePath, tests::probe_source};
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = probe_source(
        "Enchantment",
        concat!(
            "At the beginning of each upkeep, count the number of permanents. ",
            "If the number is odd, until end of turn, red creatures get +1/+1 and whenever a player taps a Mountain for mana, that player adds an additional {R}. ",
            "If the number is even, until end of turn, red creatures get -1/-1 and if a player taps a Mountain for mana, that Mountain produces colorless mana instead of any other type."
        ),
    );
    let (path, result) = grammar.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node);
    let current = result.unwrap();
    let reference = grammar.compile(&source, &rules).unwrap();
    let ability = &current.abilities[0];
    let expected = &reference.abilities[0];
    assert!(ability.spec.effects.is_empty());
    // Both branches share a power/toughness contribution. The mana
    // addition and replacement each need a distinct contribution.
    assert_eq!(ability.continuous_programs.len(), 3);
    assert_eq!(ability.program, expected.program);
    assert_eq!(ability.continuous_programs, expected.continuous_programs);
}
