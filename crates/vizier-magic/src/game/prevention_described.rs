//! The damage effects that one resolution creates (rules 614.1a, 614.9,
//! 615.1, 615.5 and 615.7). Each names the damage, its sources, its
//! recipients, what happens instead, how much of it is left and one rider.
//! Each side is every object, one locked player or object, or a described set.
//! A described set is read when damage would be dealt, because the effect
//! changes no characteristic and no control, so it also covers objects that
//! arrive later (rule 611.2c).
//!
//! What happens instead is prevention, another amount, or another recipient.
//! The work for one damage event is one source test for each assignment and
//! one recipient test for each recipient, for each effect. Nothing scans the
//! battlefield.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeSet;

use vizier_content_magic::BasicLandType;
use vizier_core::{CheckedI64, ObjectId, PlayerId};
use vizier_engine::prevention::Shield;
use vizier_rules::{
    DamageAmountChange, DamageChange, DurationKind, ObjectPredicate, Operation, PreventedDamage,
    PreventionRider, ProposalKind, ProtectedPlayers, REDIRECT_DAMAGE_CHANGE, Register, ValueType,
};

use super::matching::{matches_locked, recipient_amount, set_recipient_amount};
use super::{DamageAffected, DamageInterceptionKind, EngineFault};
use crate::game::evaluator::{PredicateInput, chosen_color, predicate_holds};
use crate::game::query::RulesQuery;
use crate::state::{
    CREATED_DAMAGE_EFFECT_PREDICATE, ChosenSourceFilter, Color,
    DAMAGE_PREVENTION_REPLACEMENT_CLASS, DamageEvent, DamageRecipient, DamageSourceAssignment,
    EffectId, EffectKind, EffectState, MagicEventKind, ObjectReference, PreventionEffect,
    RulesSource, TargetRef, TextWordSubstitution, TypedValue,
};

/// The operand slot of a side that names no object.
const NO_OPERAND: i64 = -1;
/// The destination slot of a redirection to the source's controller.
const SOURCE_CONTROLLER_OPERAND: i64 = -2;

/// One side of the damage as a resolution names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::game) enum SideOperand {
    Any,
    Bound(TargetRef),
    /// The output register of the program's selection that describes the
    /// objects.
    Described(u16),
    /// Such a set of sources, and the value of one input register of its
    /// predicate, which the effect keeps (rule 608.2h).
    DescribedKeeping {
        set: u16,
        register: u16,
        value: TypedValue,
    },
    /// The chosen source and the properties that it must still have when
    /// it would deal damage (rule 609.7b). No object could be chosen: the
    /// effect has nothing to apply to.
    Chosen {
        source: Option<ObjectReference>,
        filter: ChosenSourceFilter,
    },
    /// The controller of the damage's source, as a redirection destination.
    SourceController,
}

/// What happens to the damage instead.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::game) enum DamageOutcome {
    Change(DamageChange),
    Redirect(TargetRef),
    /// The controller of the damage's source takes the damage instead.
    RedirectToSourceController,
}

/// A damage effect that a resolution creates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::game) struct DamageEffectRequest {
    pub damage: PreventedDamage,
    pub outcome: DamageOutcome,
    /// The players among the recipients, relative to the controller.
    pub players: ProtectedPlayers,
    pub source: SideOperand,
    pub recipient: SideOperand,
    /// How much of the damage the effect still applies to. All of it is the
    /// largest integer.
    pub budget: i64,
    /// The effect ends after the first damage that it applies to (rule 615.8).
    pub next_time: bool,
    pub rider: PreventionRider,
    /// The announced target that the event body of the rider names.
    pub rider_target: Option<TargetRef>,
    pub duration: DurationKind,
}

impl DamageEffectRequest {
    /// An effect with nothing to apply to creates nothing.
    pub(in crate::game) fn effect_count(&self) -> usize {
        usize::from(
            self.budget > 0 && !matches!(self.source, SideOperand::Chosen { source: None, .. }),
        )
    }

    /// The colors that the chosen source must have, as the text states them.
    pub(in crate::game) fn chosen_colors_mut(&mut self) -> Option<&mut u8> {
        if let SideOperand::Chosen {
            filter: ChosenSourceFilter::Color(colors),
            ..
        } = &mut self.source
        {
            Some(colors)
        } else {
            None
        }
    }
}

/// The word changes of the source when the effect was made (rule 612), six
/// bits for each in order.
fn pack_substitutions(changes: &[TextWordSubstitution]) -> Result<i64, EngineFault> {
    if changes.len() > 10 {
        return Err(EngineFault::ProgramEvaluation);
    }
    changes.iter().rev().try_fold(0_i64, |packed, change| {
        let (domain, from, to) = match change {
            TextWordSubstitution::Color { from, to } => (0, color_index(*from), color_index(*to)),
            TextWordSubstitution::BasicLandType { from, to } => {
                (1, land_index(*from), land_index(*to))
            }
        };
        Ok((packed << 6) | (1 + domain * 25 + from * 5 + to))
    })
}

fn unpack_substitutions(mut packed: i64) -> Result<Vec<TextWordSubstitution>, EngineFault> {
    let mut changes = Vec::new();
    while packed > 0 {
        let code = (packed & 63) - 1;
        if !(0..50).contains(&code) {
            return Err(EngineFault::ProgramEvaluation);
        }
        let (domain, from, to) = (code / 25, (code / 5) % 5, code % 5);
        changes.push(if domain == 0 {
            TextWordSubstitution::Color {
                from: color(from)?,
                to: color(to)?,
            }
        } else {
            TextWordSubstitution::BasicLandType {
                from: land(from)?,
                to: land(to)?,
            }
        });
        packed >>= 6;
    }
    Ok(changes)
}

const fn color_index(color: Color) -> i64 {
    match color {
        Color::White => 0,
        Color::Blue => 1,
        Color::Black => 2,
        Color::Red => 3,
        Color::Green => 4,
    }
}

fn color(index: i64) -> Result<Color, EngineFault> {
    usize::try_from(index)
        .ok()
        .and_then(|index| Color::ALL.get(index).copied())
        .ok_or(EngineFault::ProgramEvaluation)
}

const fn land_index(land: BasicLandType) -> i64 {
    match land {
        BasicLandType::Plains => 0,
        BasicLandType::Island => 1,
        BasicLandType::Swamp => 2,
        BasicLandType::Mountain => 3,
        BasicLandType::Forest => 4,
    }
}

fn land(index: i64) -> Result<BasicLandType, EngineFault> {
    Ok(match index {
        0 => BasicLandType::Plains,
        1 => BasicLandType::Island,
        2 => BasicLandType::Swamp,
        3 => BasicLandType::Mountain,
        4 => BasicLandType::Forest,
        _ => return Err(EngineFault::ProgramEvaluation),
    })
}

/// The captured value of one locked operand, or nothing for a bound object
/// that no longer exists.
fn locked(query: RulesQuery<'_>, target: &TargetRef) -> Result<Option<TypedValue>, EngineFault> {
    Ok(match target {
        TargetRef::Player(player) => Some(TypedValue::Player(*player)),
        TargetRef::Object(object) => query
            .object(*object)
            .map(|_| TypedValue::Object(ObjectReference::Live(*object))),
        TargetRef::Team(_) => return Err(EngineFault::UnsupportedTeamTarget),
    })
}

/// The created effect, or nothing for an empty budget or a bound object that
/// no longer exists.
pub(in crate::game) fn creation_event(
    query: RulesQuery<'_>,
    effect_ids: &mut std::vec::IntoIter<EffectId>,
    source: &ObjectReference,
    controller: PlayerId,
    (program, definition): (
        vizier_content_magic::ProgramId,
        Option<vizier_content_magic::AbilityDefId>,
    ),
    request: &DamageEffectRequest,
) -> Result<Option<MagicEventKind>, EngineFault> {
    if request.budget < 0 {
        return Err(EngineFault::ProgramEvaluation);
    }
    if request.budget == 0 {
        return Ok(None);
    }
    let integer = |value| TypedValue::Integer(CheckedI64::new(value));
    let side = |operand: &SideOperand| -> Result<Option<TypedValue>, EngineFault> {
        match operand {
            SideOperand::Any => Ok(Some(integer(NO_OPERAND))),
            SideOperand::Bound(target) => locked(query, target),
            SideOperand::Described(register)
            | SideOperand::DescribedKeeping { set: register, .. } => {
                query
                    .pack
                    .catalog()
                    .program(program)
                    .and_then(|program| selection_operation(&program.operations, *register))
                    .ok_or(EngineFault::ProgramEvaluation)?;
                Ok(Some(integer(i64::from(*register))))
            }
            SideOperand::Chosen { source, filter: _ } => Ok(source.clone().map(TypedValue::Object)),
            SideOperand::SourceController => Err(EngineFault::ProgramEvaluation),
        }
    };
    let (change, value, destination) = match &request.outcome {
        DamageOutcome::Change(change) => {
            let (tag, value) = change.tags();
            // The slot of a redirection recipient holds the target of the
            // rider. A target that is gone takes nothing later.
            let target = match &request.rider_target {
                Some(target) => locked(query, target)?,
                None => None,
            };
            let target = target.unwrap_or_else(|| integer(NO_OPERAND));
            (i64::from(tag), i64::from(value), Some(target))
        }
        DamageOutcome::Redirect(target) => (REDIRECT_DAMAGE_CHANGE, 0, locked(query, target)?),
        DamageOutcome::RedirectToSourceController => (
            REDIRECT_DAMAGE_CHANGE,
            0,
            Some(integer(SOURCE_CONTROLLER_OPERAND)),
        ),
    };
    // Named players stay recipients when the one named object is gone.
    let named = side(&request.recipient)?
        .or_else(|| (request.players != ProtectedPlayers::None).then(|| integer(NO_OPERAND)));
    let (Some(damage_source), Some(recipient), Some(destination)) =
        (side(&request.source)?, named, destination)
    else {
        return Ok(None);
    };
    // Only the source of the damage is a chosen one. One side keeps a value.
    let two_values = matches!(
        request.source,
        SideOperand::Chosen { .. } | SideOperand::DescribedKeeping { .. }
    ) && matches!(request.recipient, SideOperand::DescribedKeeping { .. });
    if two_values || matches!(request.recipient, SideOperand::Chosen { .. }) {
        return Err(EngineFault::ProgramEvaluation);
    }
    let substitutions = crate::game::text_words::substitutions(query, source);
    let mut captured = vec![
        integer(request.damage.tag()),
        integer(change),
        integer(value),
        integer(request.players.tag()),
        damage_source,
        recipient,
        destination,
        TypedValue::Bool(request.next_time),
        integer(request.rider.tag()),
        integer(pack_substitutions(&substitutions)?),
    ];
    if let SideOperand::Chosen { filter, .. } = &request.source
        && *filter != ChosenSourceFilter::Any
    {
        let (kind, mask) = filter.operands();
        captured.extend([integer(kind), integer(mask)]);
    }
    let keeping = if matches!(request.recipient, SideOperand::DescribedKeeping { .. }) {
        &request.recipient
    } else {
        &request.source
    };
    if let SideOperand::DescribedKeeping {
        register, value, ..
    } = keeping
    {
        captured.extend([integer(i64::from(*register)), value.clone()]);
    }
    if request.rider == PreventionRider::Body {
        // The ability owns the body, so it is stored with the effect.
        captured.push(TypedValue::AbilityDefinition(
            definition.ok_or(EngineFault::ProgramEvaluation)?,
        ));
    }
    let id = effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
    let duration = crate::game::effect_creation::effect_duration(
        query,
        request.duration.clone(),
        source,
        controller,
    );
    Ok(Some(MagicEventKind::EffectCreated(Box::new(EffectState {
        id,
        game: query.address().game,
        flow: Some(query.active_flow_id()),
        source: RulesSource::Object(source.clone()),
        controller: Some(controller),
        created_at: query.next_timestamp(),
        duration,
        program,
        kind: EffectKind::Prevention(PreventionEffect {
            proposal_kind: ProposalKind::Damage,
            predicate: Some(CREATED_DAMAGE_EFFECT_PREDICATE),
            priority: DAMAGE_PREVENTION_REPLACEMENT_CLASS,
            shield: CheckedI64::new(request.budget),
        }),
        captured,
    }))))
}

/// The positions of the source and the rider among the captured operands.
const SOURCE_CAPTURE: usize = 4;
const RIDER_CAPTURE: usize = 8;
const DESTINATION_CAPTURE: usize = 6;

pub(super) fn is_general(effect: &EffectState) -> bool {
    matches!(
        &effect.kind,
        EffectKind::Prevention(prevention)
            if prevention.predicate == Some(CREATED_DAMAGE_EFFECT_PREDICATE)
    )
}

/// The program's selection with this output register. A compiled program
/// numbers each register once.
fn selection_operation(
    operations: &[Operation],
    register: u16,
) -> Option<(&ObjectPredicate, &[Register])> {
    find_operation(operations, &|operation| {
        if let Operation::SelectMatching {
            out,
            predicate,
            inputs,
            ..
        } = operation
            && out.index == register
        {
            Some((predicate, inputs.as_slice()))
        } else {
            None
        }
    })
}

fn subtype_constant(operations: &[Operation], register: u16) -> Option<&str> {
    find_operation(operations, &|operation| {
        if let Operation::ConstSubtype { out, value } = operation
            && out.index == register
        {
            Some(value.as_str())
        } else {
            None
        }
    })
}

fn find_operation<'a, T>(
    operations: &'a [Operation],
    pick: &impl Fn(&'a Operation) -> Option<T>,
) -> Option<T> {
    operations.iter().find_map(|operation| {
        if let Some(found) = pick(operation) {
            return Some(found);
        }
        if let Operation::If {
            then_operations,
            else_operations,
            ..
        } = operation
        {
            find_operation(then_operations, pick).or_else(|| find_operation(else_operations, pick))
        } else if let Operation::ForEach { operations, .. }
        | Operation::Simultaneous { operations, .. }
        | Operation::ProposeZoneMoveThen { operations, .. } = operation
        {
            find_operation(operations, pick)
        } else {
            None
        }
    })
}

/// A described set of objects, with what its atoms read.
pub(super) struct Selection<'a> {
    pub(super) predicate: &'a ObjectPredicate,
    pub(super) inputs: Vec<PredicateInput<'a>>,
}

/// One side of the damage of a stored effect.
enum Side<'a> {
    Any,
    Bound(&'a TypedValue),
    Described(Selection<'a>),
}

enum Outcome<'a> {
    Change(DamageChange),
    Redirect(&'a TypedValue),
    RedirectToSourceController,
}

/// The decoded operands of one stored effect.
struct Coverage<'a> {
    damage: PreventedDamage,
    outcome: Outcome<'a>,
    players: ProtectedPlayers,
    controller: PlayerId,
    source: Side<'a>,
    /// The kind and the mask of a chosen source's filter, or nothing.
    source_filter: &'a [TypedValue],
    recipient: Side<'a>,
    next_time: bool,
    rider: PreventionRider,
    /// The ability whose event body the rider runs.
    body: Option<vizier_content_magic::AbilityDefId>,
    substitutions: Vec<TextWordSubstitution>,
}

fn tag(value: &TypedValue) -> Result<i64, EngineFault> {
    if let TypedValue::Integer(value) = value {
        Ok(value.get())
    } else {
        Err(EngineFault::ProgramEvaluation)
    }
}

/// One side as its captured value names it.
fn side<'a, 'q: 'a>(
    query: &RulesQuery<'q>,
    effect: &'a EffectState,
    controller: PlayerId,
    value: &'a TypedValue,
    kept: &'a [TypedValue],
) -> Result<Side<'a>, EngineFault> {
    let TypedValue::Integer(register) = value else {
        return Ok(Side::Bound(value));
    };
    if register.get() == NO_OPERAND {
        return Ok(Side::Any);
    }
    let register = u16::try_from(register.get()).map_err(|_| EngineFault::ProgramEvaluation)?;
    let program = query
        .pack
        .catalog()
        .program(effect.program)
        .ok_or(EngineFault::AbilityProgram)?;
    let (predicate, registers) =
        selection_operation(&program.operations, register).ok_or(EngineFault::ProgramEvaluation)?;
    let inputs = registers
        .iter()
        .map(|register| {
            if let [TypedValue::Integer(index), value] = kept
                && index.get() == i64::from(register.index)
            {
                kept_input(value)
            } else if register.value_type == ValueType::Player {
                Some(PredicateInput::Player(controller))
            } else if register.value_type == ValueType::Subtype {
                subtype_constant(&program.operations, register.index)
                    .map(PredicateInput::SubtypeName)
            } else if register.value_type == ValueType::Object
                && let RulesSource::Object(source) = &effect.source
            {
                Some(PredicateInput::Object(source))
            } else {
                None
            }
        })
        .collect::<Option<Vec<_>>>()
        .ok_or(EngineFault::ProgramEvaluation)?;
    Ok(Side::Described(Selection { predicate, inputs }))
}

/// The predicate input of a value that the effect keeps.
fn kept_input<'a>(value: &TypedValue) -> Option<PredicateInput<'a>> {
    match value {
        TypedValue::Player(player) => Some(PredicateInput::Player(*player)),
        TypedValue::Color(color) => Some(PredicateInput::Color(chosen_color(*color))),
        TypedValue::Bool(_)
        | TypedValue::Integer(_)
        | TypedValue::Object(_)
        | TypedValue::Component(_)
        | TypedValue::AbilityDefinition(_)
        | TypedValue::BasicLandType(_)
        | TypedValue::CardDefinition(_)
        | TypedValue::CardName(_)
        | TypedValue::CreatureType(_)
        | TypedValue::CardType(_)
        | TypedValue::KeywordAbility(_)
        | TypedValue::Rule(_) => None,
    }
}

fn decode<'a, 'q: 'a>(
    query: &RulesQuery<'q>,
    effect: &'a EffectState,
) -> Result<Coverage<'a>, EngineFault> {
    let (captured, body) = match effect.captured.as_slice() {
        [captured @ .., TypedValue::AbilityDefinition(body)] => (captured, Some(*body)),
        captured => (captured, None),
    };
    let [
        damage,
        change,
        value,
        players,
        source,
        recipient,
        destination,
        TypedValue::Bool(next_time),
        rider,
        substitutions,
        source_filter @ ..,
    ] = captured
    else {
        return Err(EngineFault::ProgramEvaluation);
    };
    let controller = effect.controller.ok_or(EngineFault::ProgramEvaluation)?;
    let change = tag(change)?;
    let outcome = if change == REDIRECT_DAMAGE_CHANGE {
        if matches!(destination, TypedValue::Integer(value) if value.get() == SOURCE_CONTROLLER_OPERAND)
        {
            Outcome::RedirectToSourceController
        } else {
            Outcome::Redirect(destination)
        }
    } else {
        Outcome::Change(
            u8::try_from(change)
                .ok()
                .zip(u32::try_from(tag(value)?).ok())
                .and_then(|(change, value)| DamageChange::from_tags(change, value))
                .ok_or(EngineFault::ProgramEvaluation)?,
        )
    };
    Ok(Coverage {
        damage: PreventedDamage::from_tag(tag(damage)?).ok_or(EngineFault::ProgramEvaluation)?,
        outcome,
        players: ProtectedPlayers::from_tag(tag(players)?).ok_or(EngineFault::ProgramEvaluation)?,
        controller,
        // A chosen source has a filter after it, and a described one has
        // the value that it keeps.
        source: side(query, effect, controller, source, source_filter)?,
        source_filter,
        // The kept value of a described recipient is where that of a source
        // is. A chosen source's filter is two numbers.
        recipient: side(
            query,
            effect,
            controller,
            recipient,
            if matches!(source_filter, [_, TypedValue::Player(_)]) {
                source_filter
            } else {
                &[]
            },
        )?,
        next_time: *next_time,
        rider: match PreventionRider::from_tag(tag(rider)?) {
            Some(rider) if (rider == PreventionRider::Body) == body.is_some() => rider,
            Some(_) | None => return Err(EngineFault::ProgramEvaluation),
        },
        body,
        substitutions: unpack_substitutions(tag(substitutions)?)?,
    })
}

impl Selection<'_> {
    /// Whether the set describes the object that a damage source stands for:
    /// an ability deals damage as its source object does (rule 113.7).
    fn describes_source(
        &self,
        query: &RulesQuery<'_>,
        source: &ObjectReference,
        substitutions: &[TextWordSubstitution],
    ) -> Result<bool, EngineFault> {
        let (source, _) = query.damage_source_reference(source)?;
        self.describes(query, &source, substitutions)
    }

    pub(super) fn describes(
        &self,
        query: &RulesQuery<'_>,
        object: &ObjectReference,
        substitutions: &[TextWordSubstitution],
    ) -> Result<bool, EngineFault> {
        #[cfg(test)]
        tests::record_set_test();
        predicate_holds(query, object, self.predicate, &self.inputs, substitutions)
            .map_err(|_| EngineFault::ProgramEvaluation)
    }
}

/// Whether `players`, relative to `controller`, names this player.
pub(super) fn protects(
    query: &RulesQuery<'_>,
    players: ProtectedPlayers,
    controller: PlayerId,
    player: PlayerId,
) -> bool {
    match players {
        // A player that only the reader of a static rule knows.
        ProtectedPlayers::None | ProtectedPlayers::Chosen | ProtectedPlayers::Enchanted => false,
        ProtectedPlayers::Controller => player == controller,
        ProtectedPlayers::Each => true,
        ProtectedPlayers::Opponents => query.players_are_opponents(controller, player),
    }
}

impl Coverage<'_> {
    fn covers_source(
        &self,
        query: &RulesQuery<'_>,
        source: &ObjectReference,
    ) -> Result<bool, EngineFault> {
        match &self.source {
            Side::Any => Ok(true),
            Side::Bound(bound) => Ok(
                matches!(bound, TypedValue::Object(bound) if bound == source)
                    && query.chosen_source_filter_matches(source, self.source_filter)?,
            ),
            Side::Described(selection) => {
                selection.describes_source(query, source, &self.substitutions)
            }
        }
    }

    fn covers_recipient(
        &self,
        query: &RulesQuery<'_>,
        recipient: &DamageRecipient,
    ) -> Result<bool, EngineFault> {
        if let Side::Bound(operand) = &self.recipient {
            return Ok(matches_locked(recipient, operand)
                || matches!(recipient, DamageRecipient::Player { player, .. }
                    if protects(query, self.players, self.controller, *player)));
        }
        // With no named player and no described object, every recipient is one.
        let every = self.players == ProtectedPlayers::None && matches!(self.recipient, Side::Any);
        match recipient {
            DamageRecipient::Player { player, .. } => {
                Ok(every || protects(query, self.players, self.controller, *player))
            }
            DamageRecipient::Object { object, .. } => {
                if let Side::Described(selection) = &self.recipient {
                    selection.describes(query, &ObjectReference::Live(*object), &self.substitutions)
                } else {
                    Ok(every)
                }
            }
        }
    }

    /// The recipient of redirected damage, while it can be dealt damage (rule
    /// 614.9). Otherwise the effect does nothing.
    fn destination(
        &self,
        query: &RulesQuery<'_>,
        dealt: &ObjectReference,
    ) -> Result<Option<TargetRef>, EngineFault> {
        let destination = match &self.outcome {
            Outcome::Change(_) => return Ok(None),
            Outcome::Redirect(destination) => *destination,
            Outcome::RedirectToSourceController => {
                // The controller of the source of this damage is read as the
                // damage would be dealt.
                let (source, _) = query.damage_source_reference(dealt)?;
                return Ok(
                    crate::game::trigger_reference::reference_controller(*query, &source)
                        .filter(|player| query.player_is_playing(*player))
                        .map(TargetRef::Player),
                );
            }
        };
        Ok(match destination {
            TypedValue::Player(player) => query
                .player_is_playing(*player)
                .then_some(TargetRef::Player(*player)),
            TypedValue::Object(ObjectReference::Live(object)) => {
                super::attached_redirection::can_receive_redirected_damage(query, *object)
                    .then_some(TargetRef::Object(*object))
            }
            TypedValue::Object(ObjectReference::LastKnown(_)) => None,
            TypedValue::Bool(_)
            | TypedValue::Integer(_)
            | TypedValue::Component(_)
            | TypedValue::AbilityDefinition(_)
            | TypedValue::BasicLandType(_)
            | TypedValue::CardDefinition(_)
            | TypedValue::CardName(_)
            | TypedValue::CreatureType(_)
            | TypedValue::CardType(_)
            | TypedValue::Color(_)
            | TypedValue::KeywordAbility(_)
            | TypedValue::Rule(_) => return Err(EngineFault::ProgramEvaluation),
        })
    }

    /// The effect changes damage that this recipient takes.
    fn changes(
        &self,
        query: &RulesQuery<'_>,
        dealt: &ObjectReference,
        recipient: &DamageRecipient,
    ) -> Result<bool, EngineFault> {
        let amount = recipient_amount(recipient);
        if amount <= CheckedI64::ZERO || !self.covers_recipient(query, recipient)? {
            return Ok(false);
        }
        let restricted = || query.damage_interception_restricted(affected_by(recipient));
        Ok(match &self.outcome {
            Outcome::Change(change) if change.prevents() => {
                !restricted()
                    && matches!(
                        change.of(amount.get()),
                        Some(DamageAmountChange::Prevent(count)) if count > 0
                    )
            }
            Outcome::Change(_) => true,
            Outcome::Redirect(_) | Outcome::RedirectToSourceController => {
                !restricted()
                    && self
                        .destination(query, dealt)?
                        .is_some_and(|destination| !is_recipient(&destination, recipient))
            }
        })
    }
}

/// Whether the effect also applies to damage that it can't prevent.
pub(super) fn counts_unpreventable(
    query: &RulesQuery<'_>,
    effect: &EffectState,
) -> Result<bool, EngineFault> {
    Ok(decode(query, effect)?.rider.counts_unpreventable())
}

/// The covered damage that a rule keeps this effect from preventing (rule
/// 615.12). It is what the rider counts besides the prevented amount.
pub(super) fn unpreventable_amount(
    query: &RulesQuery<'_>,
    damage: &DamageEvent,
    effect: &EffectState,
) -> Result<CheckedI64, EngineFault> {
    let coverage = decode(query, effect)?;
    let mut total = CheckedI64::ZERO;
    if !coverage.rider.counts_unpreventable() {
        return Ok(total);
    }
    for assignment in &damage.assignments {
        if !coverage.damage.covers(assignment.combat)
            || !coverage.covers_source(query, &assignment.source)?
        {
            continue;
        }
        for recipient in &assignment.recipients {
            if coverage.passes_over(query, assignment, recipient)? {
                total = total
                    .checked_add(recipient_amount(recipient))
                    .map_err(|_| EngineFault::ProgramEvaluation)?;
            }
        }
    }
    Ok(total)
}

impl Coverage<'_> {
    /// The effect names this damage, and a rule of its source or of its
    /// recipient keeps it from being prevented.
    fn passes_over(
        &self,
        query: &RulesQuery<'_>,
        assignment: &DamageSourceAssignment,
        recipient: &DamageRecipient,
    ) -> Result<bool, EngineFault> {
        if recipient_amount(recipient) <= CheckedI64::ZERO
            || !self.covers_recipient(query, recipient)?
        {
            return Ok(false);
        }
        if self.stopped(query, assignment)
            || query.damage_interception_restricted(affected_by(recipient))
        {
            return Ok(true);
        }
        let DamageRecipient::Object { object, .. } = recipient else {
            return Ok(false);
        };
        Ok(!assignment.combat
            && crate::game::damage_interception_policy::forbids_creature_interception(
                query,
                &assignment.source,
            )
            && crate::game::damage_interception_policy::is_creature(query, *object)?)
    }

    /// A prevention passes over damage that can't be prevented (rule 615.12).
    fn stopped(&self, query: &RulesQuery<'_>, assignment: &DamageSourceAssignment) -> bool {
        matches!(&self.outcome, Outcome::Change(change) if change.prevents())
            && crate::game::damage_prevention_prohibition::holds_for(
                query,
                &assignment.source,
                assignment.combat,
            )
    }
}

fn affected_by(recipient: &DamageRecipient) -> DamageAffected {
    match recipient {
        DamageRecipient::Player { player, .. } => DamageAffected::Player(*player),
        DamageRecipient::Object { object, .. } => DamageAffected::Object(*object),
    }
}

fn is_recipient(target: &TargetRef, recipient: &DamageRecipient) -> bool {
    match (target, recipient) {
        (TargetRef::Player(left), DamageRecipient::Player { player, .. }) => left == player,
        (TargetRef::Object(left), DamageRecipient::Object { object, .. }) => left == object,
        (
            TargetRef::Player(_) | TargetRef::Object(_) | TargetRef::Team(_),
            DamageRecipient::Player { .. } | DamageRecipient::Object { .. },
        ) => false,
    }
}

pub(super) fn affected(
    query: &RulesQuery<'_>,
    damage: &DamageEvent,
    effect: &EffectState,
) -> Result<Vec<DamageAffected>, EngineFault> {
    let coverage = decode(query, effect)?;
    let mut affected = BTreeSet::new();
    for assignment in &damage.assignments {
        if !coverage.damage.covers(assignment.combat)
            || !coverage.covers_source(query, &assignment.source)?
        {
            continue;
        }
        let stopped = coverage.stopped(query, assignment);
        if stopped && !coverage.rider.counts_unpreventable() {
            continue;
        }
        for recipient in &assignment.recipients {
            if !stopped && coverage.changes(query, &assignment.source, recipient)?
                || coverage.rider.counts_unpreventable()
                    && coverage.passes_over(query, assignment, recipient)?
            {
                affected.insert(affected_by(recipient));
            }
        }
    }
    Ok(affected.into_iter().collect())
}

/// What kind of interception the effect is.
pub(super) fn kind(
    query: &RulesQuery<'_>,
    effect: &EffectState,
) -> Result<DamageInterceptionKind, EngineFault> {
    Ok(match decode(query, effect)?.outcome {
        Outcome::Change(change) if change.prevents() => DamageInterceptionKind::Prevention,
        Outcome::Change(_) => DamageInterceptionKind::Replacement,
        Outcome::Redirect(_) | Outcome::RedirectToSourceController => {
            DamageInterceptionKind::Redirection
        }
    })
}

#[path = "prevention_split.rs"]
pub(super) mod split;

/// Use up the shield on the covered damage and return the prevented amount.
/// `owed` is the share of each part, if the player divided the shield.
pub(super) fn prevent(
    query: &RulesQuery<'_>,
    damage: &mut DamageEvent,
    effect: &EffectState,
    budget: CheckedI64,
    mut owed: Option<split::Shares>,
) -> Result<CheckedI64, EngineFault> {
    let coverage = decode(query, effect)?;
    let Outcome::Change(change) = coverage.outcome else {
        return Err(EngineFault::ProgramEvaluation);
    };
    let mut remaining = budget;
    let mut prevented = CheckedI64::ZERO;
    for assignment in &mut damage.assignments {
        if remaining != CheckedI64::ZERO
            && coverage.damage.covers(assignment.combat)
            && coverage.covers_source(query, &assignment.source)?
            && !coverage.stopped(query, assignment)
        {
            for recipient in &mut assignment.recipients {
                if !coverage.changes(query, &assignment.source, recipient)? {
                    continue;
                }
                let Some(DamageAmountChange::Prevent(count)) =
                    change.of(recipient_amount(recipient).get())
                else {
                    return Err(EngineFault::ProgramEvaluation);
                };
                let most = CheckedI64::new(count);
                let share = split::take(
                    owed.as_mut(),
                    remaining,
                    &assignment.source,
                    recipient,
                    most,
                )?;
                if share == CheckedI64::ZERO {
                    continue;
                }
                let mut shield = Shield::new(share);
                shield
                    .apply([recipient])
                    .map_err(|_| EngineFault::ProgramEvaluation)?;
                remaining = remaining
                    .checked_sub(shield.prevented())
                    .map_err(|_| EngineFault::ProgramEvaluation)?;
                prevented = prevented
                    .checked_add(shield.prevented())
                    .map_err(|_| EngineFault::ProgramEvaluation)?;
            }
        }
        assignment
            .recipients
            .retain(|recipient| recipient_amount(recipient) > CheckedI64::ZERO);
    }
    Ok(prevented)
}

/// Apply an effect that prevents nothing: the damage has another amount or
/// another recipient.
pub(super) fn alter(
    query: &RulesQuery<'_>,
    damage: &mut DamageEvent,
    before: EffectState,
    mutations: &mut Vec<MagicEventKind>,
    mut owed: Option<split::Shares>,
) -> Result<(), EngineFault> {
    let EffectKind::Prevention(prevention) = &before.kind else {
        return Err(EngineFault::ProgramEvaluation);
    };
    let budget = prevention.shield;
    let coverage = decode(query, &before)?;
    let next_time = coverage.next_time;
    let mut remaining = budget;
    let mut applied = false;
    for assignment in &mut damage.assignments {
        if !coverage.damage.covers(assignment.combat)
            || !coverage.covers_source(query, &assignment.source)?
        {
            continue;
        }
        let mut redirected = CheckedI64::ZERO;
        for recipient in &mut assignment.recipients {
            if remaining == CheckedI64::ZERO
                || !coverage.changes(query, &assignment.source, recipient)?
            {
                continue;
            }
            let amount = recipient_amount(recipient);
            match &coverage.outcome {
                Outcome::Change(change) => {
                    let Some(DamageAmountChange::Replace(replaced)) = change.of(amount.get())
                    else {
                        return Err(EngineFault::ProgramEvaluation);
                    };
                    set_recipient_amount(recipient, CheckedI64::new(replaced));
                }
                Outcome::Redirect(_) | Outcome::RedirectToSourceController => {
                    let moved = split::take(
                        owed.as_mut(),
                        remaining,
                        &assignment.source,
                        recipient,
                        amount,
                    )?;
                    let moved = moved.min(amount);
                    set_recipient_amount(
                        recipient,
                        amount
                            .checked_sub(moved)
                            .map_err(|_| EngineFault::ProgramEvaluation)?,
                    );
                    redirected = redirected
                        .checked_add(moved)
                        .map_err(|_| EngineFault::ProgramEvaluation)?;
                    if budget != CheckedI64::new(i64::MAX) {
                        remaining = remaining
                            .checked_sub(moved)
                            .map_err(|_| EngineFault::ProgramEvaluation)?;
                    }
                }
            }
            applied = true;
        }
        if redirected > CheckedI64::ZERO {
            let destination = coverage.destination(query, &assignment.source)?;
            let destination = destination.as_ref().ok_or(EngineFault::ProgramEvaluation)?;
            add_damage(query, &mut assignment.recipients, destination, redirected)?;
        }
        assignment
            .recipients
            .retain(|recipient| recipient_amount(recipient) > CheckedI64::ZERO);
    }
    if !applied {
        return Err(EngineFault::ProgramEvaluation);
    }
    if next_time || remaining == CheckedI64::ZERO {
        mutations.push(MagicEventKind::EffectRemoved {
            effect: before.id,
            before: Box::new(before),
        });
    } else if remaining != budget {
        let mut after = before.clone();
        let EffectKind::Prevention(after_prevention) = &mut after.kind else {
            return Err(EngineFault::ProgramEvaluation);
        };
        after_prevention.shield = remaining;
        mutations.push(MagicEventKind::EffectChanged {
            effect: before.id,
            before: Box::new(before),
            after: Box::new(after),
        });
    }
    Ok(())
}

/// Add redirected damage to the part that the recipient already takes from
/// this source, or as a new part.
fn add_damage(
    query: &RulesQuery<'_>,
    recipients: &mut Vec<DamageRecipient>,
    destination: &TargetRef,
    amount: CheckedI64,
) -> Result<(), EngineFault> {
    if let Some(recipient) = recipients
        .iter_mut()
        .find(|recipient| is_recipient(destination, recipient))
    {
        let total = recipient_amount(recipient)
            .checked_add(amount)
            .map_err(|_| EngineFault::ProgramEvaluation)?;
        set_recipient_amount(recipient, total);
        return Ok(());
    }
    recipients.push(match destination {
        TargetRef::Player(player) => DamageRecipient::Player {
            game: query.address().game,
            player: *player,
            amount,
        },
        TargetRef::Object(object) => DamageRecipient::Object {
            object: *object,
            amount,
        },
        TargetRef::Team(_) => return Err(EngineFault::UnsupportedTeamTarget),
    });
    Ok(())
}

/// Whether the effect ends after it applies once (rule 615.8).
pub(super) fn ends_after_match(
    query: &RulesQuery<'_>,
    effect: &EffectState,
) -> Result<bool, EngineFault> {
    Ok(decode(query, effect)?.next_time)
}

/// The player who gains life equal to the prevented damage (rule 615.5).
pub(super) fn life_rider(
    query: &RulesQuery<'_>,
    effect: &EffectState,
) -> Result<Option<PlayerId>, EngineFault> {
    Ok(match decode(query, effect)?.rider {
        PreventionRider::ControllerGainsLife => {
            Some(effect.controller.ok_or(EngineFault::ProgramEvaluation)?)
        }
        PreventionRider::None
        | PreventionRider::PlusOneCounters
        | PreventionRider::PlusOneCountersForDamage
        | PreventionRider::Body => None,
    })
}

/// The permanent that gets a +1/+1 counter for each damage that the effect
/// counts (rule 615.5).
pub(super) fn counter_rider(
    query: &RulesQuery<'_>,
    effect: &EffectState,
) -> Result<Option<ObjectId>, EngineFault> {
    let coverage = decode(query, effect)?;
    Ok(match (coverage.rider, coverage.recipient) {
        (
            PreventionRider::PlusOneCounters | PreventionRider::PlusOneCountersForDamage,
            Side::Bound(TypedValue::Object(ObjectReference::Live(object))),
        ) => Some(*object),
        (PreventionRider::PlusOneCounters | PreventionRider::PlusOneCountersForDamage, _) => {
            return Err(EngineFault::ProgramEvaluation);
        }
        (
            PreventionRider::None | PreventionRider::ControllerGainsLife | PreventionRider::Body,
            _,
        ) => None,
    })
}

/// The body that follows the prevention of a created effect, with the values
/// that the effect holds for it.
pub(super) struct BodyRider {
    pub(super) ability: vizier_content_magic::AbilityDefId,
    /// The one source that the effect names, when it names one.
    pub(super) source: Option<ObjectReference>,
    /// The slot of the target that the creating ability announced and the
    /// body names. It is the last value of the record.
    pub(super) target: Option<TypedValue>,
}

pub(super) fn body_rider(
    query: &RulesQuery<'_>,
    effect: &EffectState,
) -> Result<Option<BodyRider>, EngineFault> {
    let coverage = decode(query, effect)?;
    let source = match effect.captured.get(SOURCE_CAPTURE) {
        Some(TypedValue::Object(source)) => Some(source.clone()),
        _ => None,
    };
    // A changed effect has the slot in every record, with no operand when it
    // holds no target. A record must not end with another value in its place.
    let target = match &coverage.outcome {
        Outcome::Change(_) => effect.captured.get(DESTINATION_CAPTURE).cloned(),
        Outcome::Redirect(_) | Outcome::RedirectToSourceController => None,
    };
    Ok(coverage.body.map(|ability| BodyRider {
        ability,
        source,
        target,
    }))
}

/// Whether the effect cancels damage and then runs its body.
pub(super) fn cancels_for_body(
    query: &RulesQuery<'_>,
    effect: &EffectState,
) -> Result<bool, EngineFault> {
    if !has_body(effect) {
        return Ok(false);
    }
    Ok(matches!(
        decode(query, effect)?.outcome,
        Outcome::Change(DamageChange::Cancel)
    ))
}

/// Whether the effect runs a body. It reads only the rider operand.
pub(in crate::game) fn has_body(effect: &EffectState) -> bool {
    is_general(effect)
        && matches!(
            effect.captured.get(RIDER_CAPTURE),
            Some(TypedValue::Integer(rider)) if rider.get() == PreventionRider::Body.tag()
        )
}

#[cfg(test)]
#[path = "prevention_described_tests.rs"]
mod tests;
