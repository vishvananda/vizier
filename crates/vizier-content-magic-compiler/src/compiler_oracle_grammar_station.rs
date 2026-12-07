//! Bind typed Station stages to their printed thresholds and animation box.

use oracle_ir::counter::{CounterKind, CounterName};
use oracle_ir_grammar::model::ir;

use crate::{
    CardCoverage, CompiledAbility, Layout, PermanentType, compiler_station,
    compiler_station_grants, source::NormalizedFace,
};

use super::{LowerRequest, keywords, lower_and_record, lowering};

pub(super) fn is_declaration(ability: &ir::Ability) -> bool {
    matches!(
        lowering::without_presentation(ability),
        ir::Ability::Mechanic {
            mechanic: ir::Mechanic::Station,
            cost: None,
            amount: None,
            filter: None,
        }
    )
}

pub(super) struct Section {
    declaration: usize,
    final_stage: Option<usize>,
    printed_stats: Option<(i32, i32)>,
}

pub(super) struct PrintedStage<'a> {
    pub(super) face: usize,
    pub(super) clause: usize,
    pub(super) source: lowering::Source<'a>,
    pub(super) following: &'a [(usize, &'a str)],
}

struct StageProgram<'a> {
    lowered: lowering::Lowered,
    source: &'a str,
    grant_at: Option<u32>,
    clause_offset: usize,
}

impl Section {
    pub(super) fn bind(
        layout: Layout,
        face: &NormalizedFace,
        abilities: &[ir::Ability],
    ) -> Result<Option<Self>, (usize, &'static str)> {
        let mut declarations = abilities
            .iter()
            .enumerate()
            .filter(|(_, ability)| is_declaration(ability));
        let Some((declaration, _)) = declarations.next() else {
            return Ok(None);
        };
        if declarations.next().is_some()
            || layout != Layout::Normal
            || !(face
                .type_line
                .card_types
                .iter()
                .any(|kind| kind == "Artifact")
                || (face.type_line.card_types.iter().any(|kind| kind == "Land")
                    && face.type_line.subtypes.iter().any(|kind| kind == "Planet")))
        {
            return Err((
                declaration,
                "Station requires one declaration on an artifact or Planet land face",
            ));
        }
        let printed_stats = match (face.power.as_deref(), face.toughness.as_deref()) {
            (None, None) => None,
            (Some(power), Some(toughness)) => {
                Some(power.parse().ok().zip(toughness.parse().ok()).ok_or((
                    declaration,
                    "Station animation needs numeric printed power and toughness",
                ))?)
            }
            _ => {
                return Err((
                    declaration,
                    "Station animation needs a complete printed stat box",
                ));
            }
        };
        let final_stage = abilities
            .iter()
            .rposition(|ability| stages(ability).is_some());
        if final_stage.is_some_and(|stage| stage <= declaration)
            || printed_stats.is_some() && final_stage.is_none()
        {
            return Err((declaration, "Station stages must follow their declaration"));
        }
        Ok(Some(Self {
            declaration,
            final_stage,
            printed_stats,
        }))
    }

    pub(super) fn owns(&self, ordinal: usize, ability: &ir::Ability) -> bool {
        ordinal == self.declaration || stages(ability).is_some()
    }

    pub(super) fn record(
        &self,
        ordinal: usize,
        ability: &ir::Ability,
        PrintedStage {
            face,
            clause,
            source,
            following,
        }: PrintedStage<'_>,
        ruleset: &vizier_rules::Ruleset,
        abilities: &mut Vec<CompiledAbility>,
        coverage: &mut CardCoverage,
    ) -> Option<usize> {
        let printed = source.clause?;
        let (programs, extra_clauses) = self.lower(ordinal, ability, source, following)?;
        for program in programs {
            let first = abilities.len();
            let clause = clause + program.clause_offset;
            let (ast, syntax, mechanic) = program.lowered;
            lower_and_record(
                LowerRequest {
                    ast,
                    syntax,
                    mechanic,
                    source: program.source.to_owned(),
                    face,
                    ability: clause,
                },
                ruleset,
                abilities,
                coverage,
            );
            if let Some(threshold) = program.grant_at {
                for index in first..abilities.len() {
                    let Some(granted_ordinal) =
                        compiler_station_grants::hide_primary(&mut abilities[index], index)
                    else {
                        continue;
                    };
                    lower_and_record(
                        LowerRequest {
                            ast: compiler_station::granted_stage(threshold, granted_ordinal),
                            syntax: if program.clause_offset == 0 {
                                "station.grant"
                            } else {
                                "station.continuation.grant"
                            },
                            mechanic: if program.clause_offset == 0 {
                                "station.grant"
                            } else {
                                "station.continuation.grant"
                            },
                            source: if program.clause_offset == 0 {
                                printed
                            } else {
                                program.source
                            }
                            .to_owned(),
                            face,
                            ability: clause,
                        },
                        ruleset,
                        abilities,
                        coverage,
                    );
                }
            }
        }
        Some(extra_clauses)
    }

    fn lower<'a>(
        &self,
        ordinal: usize,
        ability: &ir::Ability,
        source: lowering::Source<'a>,
        following: &[(usize, &'a str)],
    ) -> Option<(Vec<StageProgram<'a>>, usize)> {
        let printed = source.clause?;
        if ordinal == self.declaration {
            return (printed == "Station").then(|| {
                (
                    vec![StageProgram {
                        lowered: (
                            compiler_station::activation(),
                            "keyword.station",
                            "keyword.station",
                        ),
                        source: printed,
                        grant_at: None,
                        clause_offset: 0,
                    }],
                    0,
                )
            });
        }
        let [stage] = stages(ability)? else {
            return None;
        };
        let (threshold, clause) = compiler_station::symbol(printed)?;
        let stats = self
            .final_stage
            .filter(|stage| *stage == ordinal)
            .and(self.printed_stats);
        if ordinal <= self.declaration
            || u32::try_from(stage.minimum).ok()? != threshold
            || stage.maximum.is_some()
            || stage.animates != stats.is_some()
            || stage.power_toughness != stats
        {
            return None;
        }
        let mut programs = Vec::new();
        if let Some((power, toughness)) = stats {
            programs.push(StageProgram {
                lowered: (
                    compiler_station::animation(threshold, power.into(), toughness.into()),
                    "station.creature",
                    "station.creature",
                ),
                source: printed,
                grant_at: None,
                clause_offset: 0,
            });
        }
        let mut children = stage.abilities.as_slice();
        let mut extra_clauses = 0;
        let mut text = clause;
        let source_type = stage.animates.then_some(PermanentType::Creature);
        loop {
            if !text.is_empty() {
                let (program, remaining) = stage_ability(
                    children,
                    threshold,
                    source_type,
                    extra_clauses,
                    lowering::Source {
                        clause: Some(text),
                        ..source
                    },
                )?;
                programs.push(program);
                children = remaining;
            }
            if children.is_empty() {
                break;
            }
            text = following.get(extra_clauses)?.1;
            if text.is_empty() || compiler_station::symbol(text).is_some() {
                return None;
            }
            extra_clauses += 1;
        }
        (!programs.is_empty()).then_some((programs, extra_clauses))
    }
}

fn stages(ability: &ir::Ability) -> Option<&[ir::CounterStage]> {
    match lowering::without_presentation(ability) {
        ir::Ability::CounterStages {
            counter: CounterKind::Named(CounterName::ChargeCounter),
            level_up: None,
            stages,
        } => Some(stages),
        _ => None,
    }
}

fn stage_ability<'a, 'b>(
    children: &'b [ir::Ability],
    threshold: u32,
    source_type: Option<PermanentType>,
    clause_offset: usize,
    source: lowering::Source<'a>,
) -> Option<(StageProgram<'a>, &'b [ir::Ability])> {
    let clause = source.clause?;
    let printed = clause
        .split(',')
        .map(|part| {
            crate::compiler_static::parse_granted_keyword(
                &part.trim().trim_end_matches('.').to_ascii_lowercase(),
            )
        })
        .collect::<Option<Vec<_>>>();
    if let Some(printed) = printed {
        let (nodes, remaining) = children.split_at_checked(printed.len())?;
        if nodes
            .iter()
            .map(|ability| match lowering::without_presentation(ability) {
                ir::Ability::Keyword(keyword) => keywords::granted_flag(keyword),
                _ => None,
            })
            .ne(printed.iter().copied().map(Some))
        {
            return None;
        }
        return Some((
            StageProgram {
                lowered: (
                    compiler_station::keyword_stage(threshold, printed),
                    "station.abilities",
                    "station.abilities",
                ),
                source: clause,
                grant_at: None,
                clause_offset,
            },
            remaining,
        ));
    }
    let (child, remaining) = children.split_first()?;
    let [(mut ast, syntax, mechanic)]: [lowering::Lowered; 1] =
        lowering::player_access::lower(child, &[(0, clause)], None)
            .or_else(|| lowering::ability(child, false, None, source_type, source))?
            .try_into()
            .ok()?;
    let gated = compiler_station_grants::gate_static(&mut ast, threshold);
    Some((
        StageProgram {
            lowered: (ast, syntax, if gated { "station.static" } else { mechanic }),
            source: clause,
            grant_at: (!gated).then_some(threshold),
            clause_offset,
        },
        remaining,
    ))
}
