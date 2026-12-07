//! Lower printed Level Up stages through the existing level-counter programs.

use oracle_ir::counter::{CounterKind, CounterName};
use oracle_ir_grammar::model::ir;

use crate::{CompiledAbility, GrantedKeyword, ManaSymbol, PermanentType, compiler_leveler};

use super::{LowerRequest, casting, keywords, lower_and_record, lowering};

type LevelRange = (u32, Option<u32>);

pub(super) struct Stages<'a> {
    pub node: usize,
    first_clause: usize,
    clauses: &'a [(usize, &'a str)],
    levels: &'a [ir::CounterStage],
    cost: &'a ir::Cost,
}

impl<'a> Stages<'a> {
    pub(super) fn bind(
        required: bool,
        abilities: &'a [ir::Ability],
        clauses: &'a [(usize, &'a str)],
    ) -> Result<Option<Self>, (usize, &'static str)> {
        let mut candidates = abilities.iter().enumerate().filter_map(|(node, ability)| {
            let ir::Ability::CounterStages {
                counter: CounterKind::Named(CounterName::LevelCounter),
                level_up: Some(cost),
                stages,
            } = semantic(ability)
            else {
                return None;
            };
            Some((node, cost, stages.as_slice()))
        });
        let Some((node, cost, levels)) = candidates.next() else {
            return if required {
                Err((0, "Level Up has no AST counter stages"))
            } else {
                Ok(None)
            };
        };
        if candidates.next().is_some() || levels.is_empty() {
            return Err((node, "expected one set of Level Up counter stages"));
        }
        let first_clause = clauses
            .iter()
            .position(|(_, clause)| clause.starts_with("Level up "))
            .ok_or((node, "Level Up stages have no printed cost"))?;
        Ok(Some(Self {
            node,
            first_clause,
            clauses,
            levels,
            cost,
        }))
    }

    pub(super) fn extra_clauses(&self) -> usize {
        self.clauses.len() - self.first_clause - 1
    }

    pub(super) fn lower(
        &self,
        position: (usize, usize),
        source: lowering::Source<'_>,
        ruleset: &vizier_rules::Ruleset,
        abilities: &mut Vec<CompiledAbility>,
        coverage: &mut crate::CardCoverage,
    ) -> Option<()> {
        let (face, first_clause) = position;
        if first_clause != self.first_clause {
            return None;
        }
        let mut clauses = self
            .clauses
            .iter()
            .enumerate()
            .skip(first_clause)
            .peekable();
        let (index, &(_, level_up)) = clauses.next()?;
        let mut cost = casting::parsed_mana_cost(self.cost)?;
        if !casting::cost_declaration_matches(level_up, "Level up ", &cost) {
            return None;
        }
        if cost.symbols == [ManaSymbol::Generic(0)] {
            cost.symbols.clear();
        }
        let activation = crate::ability_spec::ordinary_activation(cost, false);
        let level_up = (
            compiler_leveler::level_up(activation),
            "keyword.level_up",
            "keyword.level_up",
        );
        let mut lowered = vec![(index, None, level_up)];
        let mut previous: Option<LevelRange> = None;
        for stage in self.levels {
            let range = stage_range(stage)?;
            let (_, &(_, header)) = clauses.next()?;
            if compiler_leveler::symbol(header) != Some(range)
                || previous.is_some_and(|(_, max)| max.is_none_or(|max| max >= range.0))
            {
                return None;
            }
            previous = Some(range);
            let (power, toughness) = stage.power_toughness?;
            let (index, &(_, stats)) = clauses.next()?;
            let (printed_power, printed_toughness) = stats.split_once('/')?;
            if printed_power.parse().ok() != Some(power)
                || printed_toughness.parse().ok() != Some(toughness)
            {
                return None;
            }
            lowered.push((
                index,
                Some(range),
                (
                    compiler_leveler::band_stats(power.into(), toughness.into()),
                    "layout.level_stats",
                    "layout.level_stats",
                ),
            ));
            let mut children = stage.abilities.as_slice();
            while let Some(&(index, &(_, clause))) = clauses.peek() {
                if compiler_leveler::symbol(clause).is_some() {
                    break;
                }
                clauses.next();
                if children.first().and_then(stage_flag).is_some() {
                    let fragments = clause.split(',');
                    let (nodes, remaining) =
                        children.split_at_checked(fragments.clone().count())?;
                    let flags = nodes
                        .iter()
                        .zip(fragments)
                        .map(|(node, text)| {
                            let flag = stage_flag(node)?;
                            text.trim()
                                .eq_ignore_ascii_case(flag.oracle_name())
                                .then_some(flag)
                        })
                        .collect::<Option<Vec<_>>>()?;
                    children = remaining;
                    lowered.push((
                        index,
                        Some(range),
                        (
                            compiler_leveler::band_flags(flags),
                            "layout.level_keywords",
                            "layout.level_keywords",
                        ),
                    ));
                    continue;
                }
                let (child, remaining) = children.split_first()?;
                children = remaining;
                let source = lowering::Source {
                    clause: Some(clause),
                    ..source
                };
                let parts = lowering::single_clause_programs(child, false).or_else(|| {
                    lowering::ability(child, false, None, Some(PermanentType::Creature), source)
                })?;
                lowered.extend(parts.into_iter().map(|part| (index, Some(range), part)));
            }
            if !children.is_empty() {
                return None;
            }
        }
        if clauses.next().is_some() {
            return None;
        }
        for (index, range, (ast, syntax, mechanic)) in lowered {
            let first = abilities.len();
            lower_and_record(
                LowerRequest {
                    ast,
                    syntax,
                    mechanic,
                    source: self.clauses[index].1.to_owned(),
                    face,
                    ability: index,
                },
                ruleset,
                abilities,
                coverage,
            );
            for ability in &mut abilities[first..] {
                if ability.intrinsic {
                    ability.level_range = range;
                }
            }
        }
        Some(())
    }
}

fn stage_range(stage: &ir::CounterStage) -> Option<LevelRange> {
    if stage.animates {
        return None;
    }
    let minimum = u32::try_from(stage.minimum).ok()?;
    let maximum = match stage.maximum {
        Some(maximum) => Some(u32::try_from(maximum).ok().filter(|max| *max >= minimum)?),
        None => None,
    };
    Some((minimum, maximum))
}

fn stage_flag(ability: &ir::Ability) -> Option<GrantedKeyword> {
    let ir::Ability::Keyword(keyword) = semantic(ability) else {
        return None;
    };
    keywords::granted_flag(keyword)
}

fn semantic(mut ability: &ir::Ability) -> &ir::Ability {
    while let ir::Ability::WithPresentation { ability: inner, .. } = ability {
        ability = inner;
    }
    ability
}
