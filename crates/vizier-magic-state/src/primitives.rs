//! Shared primitive types, pure state predicates, and the typed host hook
//! used by `vizier-magic-state` to call cold rules evaluators supplied by
//! `vizier-magic`.

#![forbid(clippy::wildcard_enum_match_arm)]

use std::fmt;

use vizier_content_magic::{
    AbilityDefId, CounterKind, DefinitionCatalog, ManaColor, ProgramId,
    SelectionPredicateDefinition, SubtypeId,
};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{ObjectPredicate, Program};

use crate::graveyard_exile_rule::GraveyardExileRule;
use crate::state::{
    CharacteristicError, CharacteristicRules, Color, CurrentCharacteristics, DiscardCause,
    GameInstanceId, GameInstanceState, HistoryFactKind, HistorySpan, MagicState, ObjectReference,
    ObjectRole, ObjectState, RegionRandomSelectionEvent, TextWordSubstitution, ZoneChangeError,
};

pub const MAX_ENUMERATED_OBJECT_CANDIDATES: usize = 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandOrigin {
    Player,
    System,
    PriorityPolicy {
        profile_revision: u64,
        yield_id: Option<u64>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum DamageAffected {
    Player(PlayerId),
    Object(ObjectId),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RandomDiscardWitness {
    pub player: PlayerId,
    pub count: i64,
    pub cause: DiscardCause,
    pub event: RegionRandomSelectionEvent,
}

/// Cold evaluator and pack-index callbacks provided by the enclosing game
/// engine and attached once per `CharacteristicRules`.
pub trait StateRuleHost: Send + Sync + fmt::Debug {
    fn creature_types(&self) -> &[SubtypeId];
    fn has_goaders(&self) -> bool;
    fn states_goad(&self, ability: AbilityDefId) -> bool;

    /// Evaluates a program-guarded static ability condition.
    ///
    /// # Errors
    ///
    /// Returns `CharacteristicError` if condition evaluation fails.
    fn guard_holds(
        &self,
        state: &MagicState,
        rules: &CharacteristicRules,
        source: ObjectId,
        program: ProgramId,
    ) -> Result<bool, CharacteristicError>;

    /// Evaluates a program-guarded lender/object set for static borrowing.
    ///
    /// # Errors
    ///
    /// Returns `CharacteristicError` if evaluation fails.
    fn guard_objects(
        &self,
        state: &MagicState,
        rules: &CharacteristicRules,
        source: ObjectId,
        program: ProgramId,
        register: u16,
        include_nonlive: bool,
    ) -> Result<Vec<ObjectReference>, CharacteristicError>;

    /// Evaluates a program-guarded static count contribution.
    ///
    /// # Errors
    ///
    /// Returns `CharacteristicError` if evaluation fails.
    fn guard_count(
        &self,
        state: &MagicState,
        rules: &CharacteristicRules,
        source: ObjectId,
        program: ProgramId,
        register: u16,
    ) -> Result<i64, CharacteristicError>;

    /// Evaluates an inline count program for static block restrictions.
    ///
    /// # Errors
    ///
    /// Returns `CharacteristicError` if evaluation fails.
    fn count_inline(
        &self,
        state: &MagicState,
        rules: &CharacteristicRules,
        program: &Program,
        register: u16,
        source: ObjectId,
        controller: PlayerId,
    ) -> Result<i64, CharacteristicError>;

    /// Evaluates a static selector predicate against a candidate object.
    ///
    /// # Errors
    ///
    /// Returns `CharacteristicError` if predicate evaluation fails.
    fn selector_predicate_holds(
        &self,
        state: &MagicState,
        catalog: &DefinitionCatalog,
        rules: &CharacteristicRules,
        subject: (ObjectId, &CurrentCharacteristics),
        source: (ObjectId, PlayerId),
        definition: &SelectionPredicateDefinition,
    ) -> Result<bool, CharacteristicError>;

    /// Evaluates a graveyard-exile replacement predicate against a moving
    /// object. `None` indicates an unavailable fact.
    #[expect(
        clippy::too_many_arguments,
        reason = "mirrors Moving fields across the state/engine crate boundary"
    )]
    fn graveyard_exile_matches(
        &self,
        state: &MagicState,
        catalog: &DefinitionCatalog,
        game: &GameInstanceState,
        rule: &GraveyardExileRule,
        object: ObjectId,
        current: &CurrentCharacteristics,
        on_battlefield: bool,
        is_card: bool,
    ) -> Option<bool>;
}

#[inline]
pub fn has_counter(object: &ObjectState, counter: CounterKind) -> bool {
    !matches!(&object.role, ObjectRole::Permanent(permanent) if permanent.phased_out)
        && object
            .counters
            .get(&crate::counter_kind::kind_id(counter))
            .is_some_and(|amount| amount.get() > 0)
}

pub fn departure_priority_recipient(
    state: &MagicState,
    game: GameInstanceId,
    player: PlayerId,
) -> Option<PlayerId> {
    let instance = state.instances.get(game)?;
    let start = instance
        .player_ring
        .iter()
        .position(|candidate| *candidate == player)?;
    instance
        .player_ring
        .iter()
        .cycle()
        .skip(start)
        .take(instance.player_ring.len())
        .copied()
        .find(|candidate| crate::state::player_is_playing(state, game, *candidate))
}

#[inline]
pub fn infusion_state_active(state: &MagicState, game: GameInstanceId, player: PlayerId) -> bool {
    let Some(context) = state.active_or_enclosing_flow(game) else {
        return false;
    };
    state.instances.get(game).is_some_and(|instance| {
        instance.rules_history.facts.iter().any(|fact| {
            fact.flow == context.address().flow
                && fact.turn == context.flow().turn.turn
                && fact.span == HistorySpan::Turn
                && matches!(
                    fact.kind,
                    HistoryFactKind::LifeGained { player: gained, .. } if gained == player
                )
        })
    })
}

#[inline]
pub const fn color_to_mana(color: Color) -> ManaColor {
    match color {
        Color::White => ManaColor::White,
        Color::Blue => ManaColor::Blue,
        Color::Black => ManaColor::Black,
        Color::Red => ManaColor::Red,
        Color::Green => ManaColor::Green,
    }
}

fn substitute_color_mask(mask: u8, from: Color, to: Color) -> u8 {
    let from = color_to_mana(from).runtime_bit();
    let to = color_to_mana(to).runtime_bit();
    if mask & from == 0 {
        mask
    } else {
        (mask & !from) | to
    }
}

#[inline]
pub fn color_bits(mut mask: u8, substitutions: &[TextWordSubstitution]) -> u8 {
    for substitution in substitutions {
        if let TextWordSubstitution::Color { from, to } = *substitution {
            mask = substitute_color_mask(mask, from, to);
        }
    }
    mask
}

/// Respell the color words of a predicate (rule 612.2).
pub fn respell_colors(predicate: &mut ObjectPredicate, substitutions: &[TextWordSubstitution]) {
    match predicate {
        ObjectPredicate::Colors(mask) => {
            *mask = color_bits(*mask, substitutions);
        }
        ObjectPredicate::All(members) | ObjectPredicate::Any(members) => {
            for member in members {
                respell_colors(member, substitutions);
            }
        }
        ObjectPredicate::Not(member)
        | ObjectPredicate::AttachedTo(member)
        | ObjectPredicate::HasAttached(member)
        | ObjectPredicate::InBlockWith { member, .. }
        | ObjectPredicate::ActedWith {
            partner: member, ..
        }
        | ObjectPredicate::PairedWith(member)
        | ObjectPredicate::TargetsPermanent(member)
        | ObjectPredicate::AbilityOf(member)
        | ObjectPredicate::ManaSpentFrom { source: member, .. }
        | ObjectPredicate::SharesWithPresent { member, .. }
        | ObjectPredicate::ExtremeAmongPresent { member, .. } => {
            respell_colors(member, substitutions);
        }
        ObjectPredicate::SharesWithExiled { .. }
        | ObjectPredicate::CardTypes(_)
        | ObjectPredicate::Supertype(_)
        | ObjectPredicate::Subtype(_)
        | ObjectPredicate::Colorless
        | ObjectPredicate::Keyword(_)
        | ObjectPredicate::ControlledBy(_)
        | ObjectPredicate::ControlledByOpponentOf(_)
        | ObjectPredicate::ControlledByMonarch
        | ObjectPredicate::OwnedBy(_)
        | ObjectPredicate::OwnedByOpponentOf(_)
        | ObjectPredicate::SameObject(_)
        | ObjectPredicate::Compare { .. }
        | ObjectPredicate::CompareInput { .. }
        | ObjectPredicate::ParityInput { .. }
        | ObjectPredicate::Modified
        | ObjectPredicate::HasCounter
        | ObjectPredicate::CounterCount { .. }
        | ObjectPredicate::Token
        | ObjectPredicate::Tapped
        | ObjectPredicate::Attacking
        | ObjectPredicate::Blocking
        | ObjectPredicate::CardName(_)
        | ObjectPredicate::CountsAsNamed(_)
        | ObjectPredicate::State(_)
        | ObjectPredicate::ChosenBySource { .. }
        | ObjectPredicate::HasColorInput(_)
        | ObjectPredicate::CardProperty(_)
        | ObjectPredicate::HasCardNameInput(_)
        | ObjectPredicate::HasCardTypeInput(_)
        | ObjectPredicate::Shares { .. }
        | ObjectPredicate::KeywordFamily(_)
        | ObjectPredicate::AttackingPlayer { .. }
        | ObjectPredicate::BlockRelation { .. }
        | ObjectPredicate::InSet { .. }
        | ObjectPredicate::AttachedToPlayer { .. }
        | ObjectPredicate::TargetsPlayer(_)
        | ObjectPredicate::OnStack(_)
        | ObjectPredicate::CastFrom { .. }
        | ObjectPredicate::DamagedThisTurnBy(_)
        | ObjectPredicate::ConvokedSource(_)
        | ObjectPredicate::DamagedPlayerThisTurn(_)
        | ObjectPredicate::CountersPut { .. }
        | ObjectPredicate::NonManaActivatedAbility
        | ObjectPredicate::HasBasicLandType => {}
    }
}

pub fn graveyard_exile_error_missing_host() -> ZoneChangeError {
    ZoneChangeError::Characteristics(CharacteristicError::ConditionProgram)
}
