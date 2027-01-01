#![forbid(clippy::wildcard_enum_match_arm)]
//! "Cast this spell only <when or if>" as one condition of the spell
//! (rules 601.3 and 601.3a).
//!
//! The ability keeps one typed restriction and a read-only condition program,
//! which the engine runs for the player who would cast the spell, both as it
//! lists legal casts and as a cast is proposed. A conjunction is only a list.
//! A part that names only parts of a turn is read by turn-window queries. The
//! shared condition frame lowers every other part.

use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::visit::{Visitor, Walk};
use vizier_rules::{
    Capability, Operation, Program, ProgramKind, QueryKind, Register, RestrictionKind, TurnWindow,
    ValueType,
};

use super::{Lowered, Lowering, NodeAbility, NodeCapability, NodeStatic, TYPE, restriction, rule};
use crate::oracle_node::bindings::Scope;
use crate::oracle_node::condition_frame::{self, Frame};
use crate::oracle_node::condition_leaf::turn_window;

const SLOT: &str = "casting restriction";

/// The mechanic of the ability. It functions only as its spell is cast, on the
/// card's one face.
pub(crate) const MECHANIC: &str = "casting.condition";

/// A condition that names only parts of a turn.
#[derive(Debug, PartialEq, Eq)]
enum Turn {
    Window(TurnWindow),
    Not(Box<Turn>),
    All(Vec<Turn>),
    Any(Vec<Turn>),
}

pub(super) fn lower(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    condition: &ir::Condition,
) -> Lowered<NodeAbility> {
    let program = caster_program(lowering, ability, condition)?;
    Ok(guarded(
        "static.cast_condition",
        MECHANIC,
        RestrictionKind::CastOnlyIf,
        &program,
    ))
}

/// "You may cast this spell as though it had flash if <condition>." The
/// condition is the one of a casting restriction, and it widens the timing
/// instead of narrowing the permission (rule 601.3b).
pub(super) fn flash(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    condition: &ir::Condition,
) -> Lowered<NodeAbility> {
    if lowering.single_spell_target
        && matches!(
            condition,
            ir::Condition::TargetsMatch {
                object: ir::ObjectRef::Source,
                kind: ir::ObjectKind::Permanent,
                filter: ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(
                    ir::PlayerRef::AbilityController
                )),
            }
        )
    {
        return Ok(super::face_rule(super::NodeDeclaration::Restriction(
            crate::CardCastingRestriction::FlashIfTargetsControlledPermanent,
        )));
    }
    if matches!(condition, ir::Condition::TargetsMatch { .. }) {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Engine("flash that depends on targets"),
        ));
    }
    if matches!(
        condition,
        ir::Condition::Compare {
            left: ir::Expr::AnnouncedX,
            ..
        }
    ) {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Engine("flash that depends on X"),
        ));
    }
    let program = caster_program(lowering, ability, condition)?;
    Ok(guarded(
        "static.conditional_flash",
        "casting.conditional_flash",
        RestrictionKind::FlashIfCondition,
        &program,
    ))
}

/// A casting rule that keeps its condition as the ability's program.
fn guarded(
    syntax: &'static str,
    mechanic: &'static str,
    kind: RestrictionKind,
    program: &Program,
) -> NodeAbility {
    let mut lowered = rule(
        syntax,
        mechanic,
        NodeAbility::Static(NodeStatic {
            contribution: None,
            grant: None,
            effects: Vec::new(),
            program: restriction(kind, &[]),
            zones: None,
            additional_costs: Vec::new(),
            event_body: None,
        }),
    );
    if let NodeAbility::Group(group) = &mut lowered {
        for part in &mut group.parts {
            part.condition = Some(program.clone());
        }
    }
    lowered
}

/// The read-only program that says whether the condition holds for the player
/// who would cast the spell.
pub(in super::super) fn caster_program(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    condition: &ir::Condition,
) -> Lowered<Program> {
    if reads_hidden_cards(condition) {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Slot("casting restriction reads hidden cards"),
        ));
    }
    let mut turn = Vec::new();
    let mut game = Vec::new();
    split(condition, &mut turn, &mut game);
    // The grammar state "being attacked" does not say whether it means "in
    // this step" or "now". The two agree in the declare attackers step only.
    if turn.iter().any(names_attack)
        && !turn.contains(&Turn::Window(TurnWindow::DeclareAttackersStep))
    {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Slot("being attacked outside the declare attackers step"),
        ));
    }
    let mut program = if game.is_empty() {
        let mut scope = Scope::default();
        scope.emitter.read_only();
        scope.controller();
        scope.emitter.finish(ProgramKind::TriggerCondition)
    } else {
        let rest = match game.as_slice() {
            [only] => (*only).clone(),
            several => ir::Condition::AllOf(several.iter().map(|part| (*part).clone()).collect()),
        };
        lowering.field("condition", |lowering| {
            condition_frame::lower_before_cast(
                lowering,
                &rest,
                Frame {
                    slot: SLOT,
                    general: true,
                    source: false,
                    event_object: false,
                    event_object_present: false,
                    subject_is_source: false,
                    step_player: false,
                    live: false,
                    event_spell: false,
                    source_attacked: false,
                },
                false,
            )
        })?
    };
    if !turn.is_empty() && require_turn(&mut program, &turn).is_none() {
        return Err(lowering.refuse(TYPE, ability, NodeCapability::Slot(SLOT)));
    }
    Ok(program)
}

/// The conjuncts of `condition`, those about the turn apart from the others.
/// The work is linear in the condition for each level of nesting.
fn split<'a>(
    condition: &'a ir::Condition,
    turn: &mut Vec<Turn>,
    game: &mut Vec<&'a ir::Condition>,
) {
    if let ir::Condition::AllOf(parts) = condition
        && !parts.is_empty()
    {
        for part in parts {
            split(part, turn, game);
        }
    } else if let Some(part) = turn_part(condition) {
        turn.push(part);
    } else {
        game.push(condition);
    }
}

fn turn_part(condition: &ir::Condition) -> Option<Turn> {
    if let ir::Condition::Window(window) = condition {
        return turn_window(*window).map(Turn::Window);
    }
    if let ir::Condition::PlayerState {
        player: ir::PlayerRef::AbilityController,
        state: ir::PlayerState::BeingAttacked,
    } = condition
    {
        return Some(Turn::Window(TurnWindow::AttackedThisStep));
    }
    if let ir::Condition::Not(inner) = condition {
        return turn_part(inner).map(|inner| Turn::Not(Box::new(inner)));
    }
    let parts = |parts: &[ir::Condition]| {
        if parts.is_empty() {
            None
        } else {
            parts.iter().map(turn_part).collect::<Option<Vec<_>>>()
        }
    };
    if let ir::Condition::AllOf(all) = condition {
        return parts(all).map(Turn::All);
    }
    if let ir::Condition::AnyOf(any) = condition {
        return parts(any).map(Turn::Any);
    }
    None
}

fn names_attack(part: &Turn) -> bool {
    match part {
        Turn::Window(window) => *window == TurnWindow::AttackedThisStep,
        Turn::Not(inner) => names_attack(inner),
        Turn::All(parts) | Turn::Any(parts) => parts.iter().any(names_attack),
    }
}

/// Put the turn tests before `program`, which then reads nothing outside its
/// window. The program's only parameter is the player.
fn require_turn(program: &mut Program, turn: &[Turn]) -> Option<()> {
    let [player] = program.parameters.as_slice() else {
        return None;
    };
    let mut reads = TurnReads {
        player: *player,
        next: crate::compiler_schedule::plan::maximum_register_index(program).checked_add(1)?,
        operations: Vec::new(),
    };
    let mut tests = Vec::new();
    for part in turn {
        tests.extend(reads.branch(part, Vec::new(), vec![Operation::Fail { code: 1 }])?);
    }
    let mut operations = reads.operations;
    operations.append(&mut tests);
    operations.append(&mut program.operations);
    program.operations = operations;
    program.required_capabilities.insert(Capability::StateQuery);
    Some(())
}

struct TurnReads {
    player: Register,
    next: u16,
    /// The queries, which come before each branch that reads them.
    operations: Vec<Operation>,
}

impl TurnReads {
    fn register(&mut self, value_type: ValueType) -> Option<Register> {
        let register = Register::new(self.next, value_type);
        self.next = self.next.checked_add(1)?;
        Some(register)
    }

    /// The operations that run `holds` where `part` holds and `fails` where it
    /// does not.
    fn branch(
        &mut self,
        part: &Turn,
        holds: Vec<Operation>,
        fails: Vec<Operation>,
    ) -> Option<Vec<Operation>> {
        match part {
            Turn::Window(window) => {
                let tag = self.register(ValueType::Int)?;
                let open = self.register(ValueType::Bool)?;
                self.operations.push(Operation::ConstInt {
                    out: tag,
                    value: i64::from(window.tag()),
                });
                self.operations.push(Operation::Query {
                    out: open,
                    kind: QueryKind::TurnWindow,
                    inputs: vec![self.player, tag],
                });
                Some(vec![Operation::If {
                    condition: open,
                    then_operations: holds,
                    else_operations: fails,
                }])
            }
            Turn::Not(inner) => self.branch(inner, fails, holds),
            Turn::All(parts) => parts
                .iter()
                .rev()
                .try_fold(holds, |then, part| self.branch(part, then, fails.clone())),
            Turn::Any(parts) => parts.iter().rev().try_fold(fails, |otherwise, part| {
                self.branch(part, holds.clone(), otherwise)
            }),
        }
    }
}

/// Whether the condition looks for particular cards where the player who casts
/// cannot see them. Counting the cards of a zone is public.
fn reads_hidden_cards(condition: &ir::Condition) -> bool {
    let mut reads = HiddenReads(false);
    condition.walk(&mut reads);
    reads.0
}

struct HiddenReads(bool);

impl Visitor for HiddenReads {
    fn object_set(&mut self, set: &ir::ObjectSet) -> bool {
        if let ir::ObjectSet::Zone { scope, filter, .. } = set
            && !matches!(filter, ir::ObjectFilter::Any)
        {
            let (zone, own) = match scope {
                ir::ZoneScope::Shared(zone) => (zone, false),
                ir::ZoneScope::Players { zone, players } => (
                    zone,
                    matches!(
                        players,
                        ir::PlayerSet::One(ir::PlayerRef::AbilityController)
                    ),
                ),
            };
            self.0 |= match zone {
                ir::EventZone::Library | ir::EventZone::Outside | ir::EventZone::PlanarDeck => true,
                ir::EventZone::Hand => !own,
                ir::EventZone::Battlefield
                | ir::EventZone::Graveyard
                | ir::EventZone::Exile
                | ir::EventZone::Stack
                | ir::EventZone::Command
                | ir::EventZone::Ante => false,
            };
        }
        true
    }
}
