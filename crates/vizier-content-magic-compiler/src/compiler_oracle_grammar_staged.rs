//! Bind typed Class levels and Case gates to their printed sections.

use oracle_ir_grammar::model::ir;

use crate::{
    AbilityAst, CompiledAbility, Layout, TriggerControllerScope, TriggerEventKind, TriggerSubject,
    compiler_case, compiler_class,
};

use super::super::{LowerRequest, casting, lower_and_record};
use super::{Lowered, Source, player_access, single_operation, unannounced};

pub(in crate::compiler::oracle_grammar) enum Section<'a> {
    Class(&'a [ir::ClassLevel]),
    Case {
        condition: &'a ir::Condition,
        abilities: &'a [ir::Ability],
    },
}

enum Gate {
    None,
    Class(u32),
    Solved,
}

type Staged = (usize, Gate, Lowered);

impl<'a> Section<'a> {
    pub(in crate::compiler::oracle_grammar) fn from_ability(
        layout: Layout,
        ability: &'a ir::Ability,
    ) -> Option<Self> {
        match (layout, semantic(ability)) {
            (Layout::Class, ir::Ability::Class { levels }) => Some(Self::Class(levels)),
            (
                Layout::Case,
                ir::Ability::Mystery {
                    condition,
                    abilities,
                },
            ) => Some(Self::Case {
                condition,
                abilities,
            }),
            _ => None,
        }
    }

    pub(in crate::compiler::oracle_grammar) fn lower(
        &self,
        (face, first): (usize, usize),
        clauses: &[(usize, &str)],
        source: Source<'_>,
        ruleset: &vizier_rules::Ruleset,
        abilities: &mut Vec<CompiledAbility>,
        coverage: &mut crate::CardCoverage,
    ) -> Option<usize> {
        let clauses = clauses.get(first..)?;
        let staged = match self {
            Self::Class(levels) => class(levels, clauses, source)?,
            Self::Case {
                condition,
                abilities,
            } => case(condition, abilities, clauses, source)?,
        };
        for (index, gate, (ast, syntax, mechanic)) in staged {
            let start = abilities.len();
            lower_and_record(
                LowerRequest {
                    ast,
                    syntax,
                    mechanic,
                    source: clauses[index].1.to_owned(),
                    face,
                    ability: first + index,
                },
                ruleset,
                abilities,
                coverage,
            );
            for ability in &mut abilities[start..] {
                match gate {
                    Gate::None => (),
                    Gate::Class(level) => ability.class_level = Some(level),
                    Gate::Solved => ability.solved = true,
                }
            }
        }
        clauses.len().checked_sub(1)
    }
}

fn class(
    levels: &[ir::ClassLevel],
    clauses: &[(usize, &str)],
    source: Source<'_>,
) -> Option<Vec<Staged>> {
    if levels.is_empty() {
        return None;
    }
    let mut printed = clauses.iter().enumerate();
    let mut staged = Vec::new();
    for (level, stage) in (2..).zip(levels) {
        let (index, &(_, header)) = printed.next()?;
        let mut cost = casting::parsed_mana_cost(&stage.cost)?;
        let expected = format!("{}: Level {level}", casting::printed_mana(&cost));
        if header != expected || stage.abilities.is_empty() {
            return None;
        }
        if cost.symbols == [crate::ManaSymbol::Generic(0)] {
            cost.symbols.clear();
        }
        let activation = crate::ability_spec::ordinary_activation(cost, false);
        staged.push((
            index,
            Gate::None,
            (
                compiler_class::upgrade(level, activation),
                "activated.class_level",
                "layout.class_level",
            ),
        ));
        for child in &stage.abilities {
            let (index, &(start, clause)) = printed.next()?;
            let child_source = Source {
                clause: Some(clause),
                ..source
            };
            let parts = if let Some(level_trigger) = class_trigger(child, level) {
                vec![level_trigger]
            } else {
                ordinary(child, (start, clause), child_source)?
            };
            staged.extend(
                parts
                    .into_iter()
                    .map(|part| (index, Gate::Class(level), part)),
            );
        }
    }
    printed.next().is_none().then_some(staged)
}

fn class_trigger(ability: &ir::Ability, level: u32) -> Option<Lowered> {
    use ir::{EventSpec, Expr, ObjectFilter, ObjectRef, Operation, PlayerRef, PlayerSet};
    let ir::Ability::Triggered {
        event:
            EventSpec::ClassLevel {
                objects: ObjectFilter::SameObject(ObjectRef::Source),
                level: Expr::Constant(observed),
            },
        intervening_if: None,
        limits: ir::TriggerLimits {
            per_turn: None,
            total: None,
        },
        announcement,
        body,
    } = semantic(ability)
    else {
        return None;
    };
    if *observed != i64::from(level) || !unannounced(announcement) {
        return None;
    }
    let Operation::Draw {
        players: PlayerSet::One(PlayerRef::AbilityController),
        amount: Expr::Constant(count),
    } = single_operation(body)?
    else {
        return None;
    };
    let count = u16::try_from(*count).ok().filter(|count| *count > 0)?;
    let (AbilityAst::SpellEffects(spell), _, _) =
        crate::compiler_draw::controller_draw_spell(count)
    else {
        return None;
    };
    let trigger = compiler_class::trigger(
        TriggerEventKind::ClassLevel(level),
        TriggerControllerScope::Any,
        TriggerSubject::Source,
    );
    Some((
        crate::ability_spec::trigger_ast(trigger, spell.effects),
        "trigger.class_level",
        "layout.class_level_trigger",
    ))
}

fn case(
    condition: &ir::Condition,
    abilities: &[ir::Ability],
    clauses: &[(usize, &str)],
    source: Source<'_>,
) -> Option<Vec<Staged>> {
    let [(_, solve), (start, solved)] = clauses else {
        return None;
    };
    super::labelled_body(solve, "To solve")?;
    let text = super::labelled_body(solved, "Solved")?;
    if abilities.is_empty() {
        return None;
    }
    let mut staged = vec![(
        0,
        Gate::None,
        compiler_case::solve(solve_condition(condition)?)?,
    )];
    let source = Source {
        clause: Some(text),
        ..source
    };
    for ability in abilities {
        staged.extend(
            ordinary(ability, (*start, text), source)?
                .into_iter()
                .map(|part| (1, Gate::Solved, part)),
        );
    }
    Some(staged)
}

fn solve_condition(condition: &ir::Condition) -> Option<crate::EffectCondition> {
    use ir::{
        Condition, EventZone, Expr, NumberTest, ObjectFilter, ObjectKind, ObjectSet, PlayerRef,
        PlayerSet, ZoneScope,
    };
    let Condition::Compare {
        left: Expr::CountObjects(objects),
        test:
            NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: Expr::Constant(count),
            },
    } = condition
    else {
        return None;
    };
    let ObjectSet::Zone {
        scope: ZoneScope::Shared(EventZone::Battlefield),
        kind: ObjectKind::Permanent,
        filter: ObjectFilter::AllOf(filters),
    } = objects.as_ref()
    else {
        return None;
    };
    let ([
        filter,
        ObjectFilter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController)),
    ]
    | [
        ObjectFilter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController)),
        filter,
    ]) = filters.as_slice()
    else {
        return None;
    };
    let count = u32::try_from(*count).ok().filter(|count| *count > 0)?;
    Some(compiler_case::type_count(
        count,
        super::target_move::permanent_type_alternatives(filter)?,
    ))
}

fn ordinary(
    ability: &ir::Ability,
    clause: (usize, &str),
    source: Source<'_>,
) -> Option<Vec<Lowered>> {
    super::single_clause_programs(ability, false)
        .or_else(|| player_access::lower(ability, &[clause], None))
        .or_else(|| super::ability(ability, false, None, None, source))
}

fn semantic(mut ability: &ir::Ability) -> &ir::Ability {
    while let ir::Ability::WithPresentation { ability: inner, .. } = ability {
        ability = inner;
    }
    ability
}
