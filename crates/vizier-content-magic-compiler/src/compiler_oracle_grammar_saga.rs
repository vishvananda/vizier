//! Bind the AST's numbered triggers to printed chapter groups on one face.

use oracle_ir_grammar::model::ir;

use crate::{EffectPrimitive, EffectRecipient, EffectSpec, compiler_saga};

use super::{
    Lowered, Source, actions, activation, animations, search, single_operation, spell_program,
    unannounced,
};

pub(in crate::compiler) struct Chapters<'a> {
    pub node: usize,
    first_clause: usize,
    groups: Vec<(u32, &'a str)>,
    abilities: &'a [ir::Ability],
}

impl<'a> Chapters<'a> {
    pub(in crate::compiler) fn bind(
        is_saga: bool,
        abilities: &'a [ir::Ability],
        clauses: &[(usize, &'a str)],
    ) -> Result<Option<Self>, (usize, &'static str)> {
        let mut saga_nodes = abilities.iter().enumerate().filter_map(|(index, ability)| {
            let ir::Ability::Saga { chapters } = semantic(ability) else {
                return None;
            };
            Some((index, chapters.as_slice()))
        });
        let Some((node, chapters)) = saga_nodes.next() else {
            return if is_saga {
                Err((0, "Saga face has no AST chapters"))
            } else {
                Ok(None)
            };
        };
        if !is_saga || saga_nodes.next().is_some() || chapters.is_empty() {
            return Err((node, "expected one chapter group on a Saga face"));
        }
        let mut printed = clauses
            .iter()
            .enumerate()
            .filter_map(|(index, &(_, clause))| {
                Some((index, compiler_saga::chapter_line(clause)?))
            });
        let Some((first_clause, first)) = printed.next() else {
            return Err((node, "Saga AST has no printed chapters"));
        };
        let mut groups = vec![first];
        for (index, group) in printed {
            if index != first_clause + groups.len() {
                return Err((node, "Saga chapter clauses are interrupted"));
            }
            groups.push(group);
        }
        Ok(Some(Self {
            node,
            first_clause,
            groups,
            abilities: chapters,
        }))
    }

    pub(in crate::compiler) fn extra_clauses(&self) -> usize {
        self.groups.len() - 1
    }

    pub(in crate::compiler) fn read_ahead(
        &self,
        ability: &ir::Ability,
        source: Source<'_>,
    ) -> Option<Lowered> {
        if !matches!(
            semantic(ability),
            ir::Ability::Mechanic {
                mechanic: ir::Mechanic::ReadAhead,
                cost: None,
                amount: None,
                filter: None,
            }
        ) || !source.clause?.eq_ignore_ascii_case("Read ahead")
        {
            return None;
        }
        compiler_saga::read_ahead(
            self.groups
                .iter()
                .map(|(mask, _)| u32::BITS - mask.leading_zeros())
                .max()?,
        )
    }

    pub(in crate::compiler) fn lower(
        &self,
        first_clause: usize,
        source: Source<'_>,
    ) -> Option<Vec<Lowered>> {
        if first_clause != self.first_clause {
            return None;
        }
        let mut chapters = self.abilities.iter();
        let mut result = Vec::with_capacity(self.groups.len());
        for &(mask, text) in &self.groups {
            let mut lowered = None;
            for expected in (1..=u32::BITS).filter(|number| mask & (1 << (number - 1)) != 0) {
                let ir::Ability::Triggered {
                    event: ir::EventSpec::SagaChapter(chapter),
                    intervening_if: None,
                    limits:
                        ir::TriggerLimits {
                            per_turn: None,
                            total: None,
                        },
                    announcement,
                    body,
                } = semantic(chapters.next()?)
                else {
                    return None;
                };
                if *chapter != expected {
                    return None;
                }
                let current = lower_chapter(
                    mask,
                    announcement,
                    body,
                    Source {
                        clause: Some(text),
                        ..source
                    },
                )?;
                if lowered.as_ref().is_some_and(|prior| prior != &current) {
                    return None;
                }
                lowered = Some(current);
            }
            result.push(lowered?);
        }
        chapters.next().is_none().then_some(result)
    }
}

fn lower_chapter(
    mask: u32,
    announcement: &ir::Announcement,
    body: &ir::Program,
    source: Source<'_>,
) -> Option<Lowered> {
    let trigger = compiler_saga::chapter_trigger(mask)?;
    if unannounced(announcement) && returns_transformed(body) {
        return Some((
            compiler_saga::transformed_return(trigger),
            "trigger.saga_chapter",
            "saga.chapter",
        ));
    }
    if let Some((draw, discard)) = activation::draw_discard_counts(announcement, body) {
        return Some((
            crate::ability_spec::trigger_ast(
                trigger,
                vec![EffectSpec::Primitive(
                    EffectPrimitive::draw_then_discard_chosen(
                        draw,
                        discard,
                        EffectRecipient::AbilityController,
                    ),
                )],
            ),
            "trigger.saga_chapter",
            "saga.chapter",
        ));
    }
    if unannounced(announcement)
        && let Some(ir::KeywordAction::Amass {
            creature_type,
            amount: ir::Expr::Constant(amount),
        }) = single_operation(body).and_then(actions::controller_action)
    {
        let amount = u16::try_from(*amount).ok().filter(|amount| *amount > 0)?;
        let effect =
            crate::compiler_amass::amass(animations::creature_type_name(creature_type)?, amount);
        return compiler_saga::chapter_from_spell(
            trigger,
            (
                crate::ability_spec::spell_effects(Vec::new(), vec![effect], None),
                "spell.amass",
                "object.amass",
            ),
        );
    }
    let spell = spell_program::lower(announcement, body, false, source)?;
    compiler_saga::chapter_from_spell(
        trigger,
        search::preserve_choice_presentation(spell, source.clause),
    )
}

fn returns_transformed(body: &ir::Program) -> bool {
    use ir::{
        BattlefieldArrival, BattlefieldState, EntryController, EventZone, ExileArrival,
        ExileVisibility, Instruction, MovementDestination, ObjectPhase, ObjectRef, ObjectSet,
        Operation, PlayerRef,
    };
    let [
        Instruction::Effect {
            result: exiled,
            operation:
                Operation::Move {
                    objects: ObjectSet::One(ObjectRef::Source),
                    destination:
                        MovementDestination::Exile {
                            visibility: ExileVisibility::FaceUp,
                            arrival: ExileArrival { states, counters },
                        },
                    qualifiers: exile_qualifiers,
                },
        },
        Instruction::Effect {
            operation:
                Operation::Move {
                    objects:
                        ObjectSet::InZone {
                            objects,
                            zone: EventZone::Exile,
                        },
                    destination:
                        MovementDestination::Battlefield {
                            controller: EntryController::Player(PlayerRef::AbilityController),
                            arrival:
                                BattlefieldArrival {
                                    controller: None,
                                    tapped: false,
                                    counters: return_counters,
                                    states: return_states,
                                },
                        },
                    qualifiers: return_qualifiers,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return false;
    };
    states.is_empty()
        && counters.is_empty()
        && return_counters.is_empty()
        && exile_qualifiers.is_empty()
        && return_qualifiers.is_empty()
        && matches!(return_states.as_slice(), [BattlefieldState::Transformed])
        && matches!(objects.as_ref(), ObjectSet::Transition { result, phase: ObjectPhase::After } if result.0 == exiled.0)
}

fn semantic(mut ability: &ir::Ability) -> &ir::Ability {
    while let ir::Ability::WithPresentation { ability: inner, .. } = ability {
        ability = inner;
    }
    ability
}
