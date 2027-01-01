//! Which condition programs can guard a static ability (rule 604.1).
//!
//! The condition is true or false at every moment, and it is read while
//! characteristics are derived. An ability that it guards applies in layer 6
//! or later (rule 613.1), so the program can read only the game state and the
//! characteristics that layers 1 to 5 set. A program that reads a keyword, an
//! ability, power or toughness could depend on the change it guards.

use vizier_rules::{
    KeywordFamilyFact, ObjectMeasure, ObjectNumber, ObjectPredicate, ObjectRelationKind,
    ObjectStateFact, Operation, Program, ProgramKind, QueryKind, RegionKind, Register,
    SelectorKind, ValueType,
};

use crate::StaticOperation;

/// What a guard can read where the engine asks it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Reading {
    /// While layers apply: what layers 1 to 5 settle.
    Settled,
    /// By a value that layer 7 uses: also the keywords that layer 6 set.
    Counting,
    /// A modifier in 7c can compare base values settled through 7b.
    Modifying,
    /// At a declaration, after every layer: also power, toughness and
    /// keywords.
    Declaration,
}

/// Whether `program` can guard a static ability. The scan is linear in the
/// program, and unknown forms are refused.
#[must_use]
pub fn guards_static_ability(program: &Program) -> bool {
    guards(program, Reading::Settled)
}

/// Whether `program` can give a value to a change of power and toughness. It
/// reads what a guard reads and the keywords of objects, which layer 6 sets
/// before layer 7 applies the value (rule 613.1).
#[must_use]
pub fn counts_for_power_toughness(program: &Program) -> bool {
    guards(program, Reading::Counting)
}

/// A layer 7c modifier can count objects by their base power or toughness
/// (rules 208.4b and 613.4c). Defining and setting effects still use
/// [`counts_for_power_toughness`].
#[must_use]
pub fn counts_for_modifier(program: &Program) -> bool {
    guards(program, Reading::Modifying)
}

/// Whether `program` is a static guard that reads nothing that layers 3 to 5
/// set, so it can also guard a change that layer 4 or 5 makes (rule 613.8).
/// The engine answers it with the source's controller alone and derives no
/// characteristic of any object.
#[must_use]
pub fn reads_before_type_layer(program: &Program) -> bool {
    guards_static_ability(program) && before_types(&program.operations)
}

fn before_types(operations: &[Operation]) -> bool {
    operations.iter().all(|operation| match operation {
        Operation::ConstInt { .. }
        | Operation::ConstBool { .. }
        | Operation::AsObjectSet { .. }
        | Operation::AsTarget { .. }
        | Operation::ResolveRegion { .. }
        | Operation::CheckedSubtractFloorZero { .. }
        | Operation::CheckedAdd { .. }
        | Operation::CheckedSubtract { .. }
        | Operation::CheckedNegate { .. }
        | Operation::IntegerFunction { .. }
        | Operation::CheckedMultiply { .. }
        | Operation::CheckedDivide { .. }
        | Operation::CompareInt { .. }
        // A recorded move keeps the characteristics of its own moment.
        | Operation::CountMoves { .. }
        | Operation::Return
        | Operation::Fail { .. } => true,
        // Devotion reads printed costs and controllers (rule 700.5a); the
        // rest is game state.
        Operation::Query { kind, .. } => matches!(
            kind,
            QueryKind::ActivePlayer
                | QueryKind::ChosenPlayer
                | QueryKind::ControllerDevotion
                | QueryKind::ObjectCounterCount
                | QueryKind::ObjectReferenceCounterCount
                | QueryKind::CreatorCounterCount
                | QueryKind::ObjectSetSize
                | QueryKind::PlayerHandSize
                | QueryKind::PlayerLifeTotal
                | QueryKind::RegionObjectCount
                // A casting choice, which no layer changes.
                | QueryKind::SpellAnnouncedX
                | QueryKind::ObjectTimesKicked
                | QueryKind::TurnWindow
        ),
        Operation::Select { selector, .. } => matches!(
            selector,
            SelectorKind::ObjectsInRegion | SelectorKind::ObjectsInGraveyardsOfPlayers
        ),
        Operation::SelectMatching { predicate, .. } => state_predicate(predicate),
        Operation::If {
            then_operations,
            else_operations,
            ..
        } => before_types(then_operations) && before_types(else_operations),
        _ => false,
    })
}

/// A test of counters and token identity, which no layer changes.
fn state_predicate(predicate: &ObjectPredicate) -> bool {
    match predicate {
        ObjectPredicate::All(members) | ObjectPredicate::Any(members) => {
            members.iter().all(state_predicate)
        }
        ObjectPredicate::Not(inner) => state_predicate(inner),
        ObjectPredicate::HasCounter
        | ObjectPredicate::CounterCount { .. }
        | ObjectPredicate::Token => true,
        _ => false,
    }
}

/// Whether `program` can guard a rule that the engine asks only at a
/// declaration (rules 508.1c and 509.1b). Such a rule changes no
/// characteristic, so its guard reads the characteristics that the layers
/// leave and depends on nothing that it guards (rule 613.8).
#[must_use]
pub fn guards_declared_rule(program: &Program) -> bool {
    guards(program, Reading::Declaration)
}

/// The rules that change no characteristic and whose every reader asks the
/// guard of the contribution that states them (rule 611.3a).
#[must_use]
pub const fn asks_guard_where_read(operation: &StaticOperation) -> bool {
    matches!(
        operation,
        StaticOperation::CantAttack
            | StaticOperation::CantBlock
            | StaticOperation::AttacksEachCombatIfAble
            | StaticOperation::Goaded
            | StaticOperation::BlocksEachCombatIfAble
            | StaticOperation::AttacksAttachedControllerEachCombatIfAble
            | StaticOperation::AttacksAlone
            | StaticOperation::CantBeBlockedByMoreThanOne
            | StaticOperation::CantBeBlockedExceptByThreeOrMore
            | StaticOperation::CantBeBlockedByGreaterPower
            | StaticOperation::CantBeBlockedByBlockerPowerAtLeast { .. }
            | StaticOperation::CantBeBlockedByPowerAtLeastIfDefenderControlsSnowLand { .. }
            | StaticOperation::CantBeBlockedByPermanentTypes { .. }
            | StaticOperation::CantBeBlockedByColors(_)
            | StaticOperation::CantBeBlockedByDescribed { .. }
            | StaticOperation::CantBlockDescribed { .. }
            | StaticOperation::AttachOnlyTo { .. }
            | StaticOperation::RequiredBlockers { .. }
            | StaticOperation::DraggedAttackers { .. }
            | StaticOperation::RequiredCompanion { .. }
            | StaticOperation::ByPlayer { .. }
            | StaticOperation::CantBeBlockedUnlessAttackingOwnerOrOwnersPermanent
            | StaticOperation::BlockableOnlyByWalls
            | StaticOperation::BlockableOnlyByPermanentTypesOrColor { .. }
            | StaticOperation::CanBlockAnyNumber
            | StaticOperation::MustBeBlockedIfAble
            | StaticOperation::MustBeBlockedByAllAble
            | StaticOperation::MustBeBlockedByAllFlying
            | StaticOperation::MayAssignCombatDamageAsUnblocked
            | StaticOperation::AdditionalBlockCapacity { .. }
            | StaticOperation::AssignCombatDamageUsingToughness
            | StaticOperation::CantActivateAbilities
            | StaticOperation::Prohibited(_)
            | StaticOperation::CanAttackAsThoughNoDefender
            | StaticOperation::CanAttackAsThoughHaste
            | StaticOperation::CanAttackAsThoughHasteUnlessEnteredThisTurn
            | StaticOperation::CantAttackSourceController
            | StaticOperation::CantAttackSourceControllerOrPlaneswalkers
            | StaticOperation::CantAttackSourceControllerUnlessPaid { .. }
            | StaticOperation::CantBlockSourceControllerUnlessPaid { .. }
            | StaticOperation::CantAttackUnlessControllerPays { .. }
            | StaticOperation::CantBlockUnlessControllerPays { .. }
            | StaticOperation::CantAttackUnlessControllerSacrificesLand
            | StaticOperation::CantAttackUnlessControllerSacrificesBasicLands { .. }
            | StaticOperation::CantAttackUnlessOtherCreaturesAttack { .. }
            | StaticOperation::CantBlockUnlessOtherCreaturesBlock { .. }
            | StaticOperation::CantAttackIfAttackedDuringControllersLastTurn
            | StaticOperation::CantBeTargetedByPermanentTypes { .. }
            | StaticOperation::CantBeTargetedByColor { .. }
            | StaticOperation::CantBeTargetedBy { .. }
            | StaticOperation::CantBeTargetedBySpellsUnlessAttackedOrBlocked
            | StaticOperation::CantCastSpellsWithPermanentType(_)
            | StaticOperation::AuraAttachmentRestriction { .. }
            | StaticOperation::ControllerChangeToOtherPlayerRestriction
            | StaticOperation::LandManaProduction(_)
            | StaticOperation::LandTapManaUnit(_)
            | StaticOperation::ManaMultiplier(_)
    )
}

/// The operations whose guard the engine asks only at a declaration.
#[must_use]
pub const fn asked_only_at_declaration(operation: &StaticOperation) -> bool {
    matches!(
        operation,
        StaticOperation::CantAttack
            | StaticOperation::CantBlock
            | StaticOperation::AttacksEachCombatIfAble
            | StaticOperation::CantBeBlockedByMoreThanOne
            | StaticOperation::CantBeBlockedByBlockerPowerAtLeast { .. }
            | StaticOperation::CanAttackAsThoughNoDefender
    )
}

fn guards(program: &Program, reading: Reading) -> bool {
    let parameters = match program.parameters.as_slice() {
        [controller] => controller.value_type == ValueType::Player,
        [source, controller] => {
            source.value_type == ValueType::Object && controller.value_type == ValueType::Player
        }
        _ => false,
    };
    parameters
        && program.kind == ProgramKind::TriggerCondition
        && program.captures.is_empty()
        && (settled(&program.operations, reading)
            || *program == crate::devour_count::positive_source_guard())
}

/// An operation that changes nothing and asks nothing of a player.
#[must_use]
pub fn reads_only(operation: &Operation) -> bool {
    match operation {
        Operation::If {
            then_operations,
            else_operations,
            ..
        } => then_operations.iter().all(reads_only) && else_operations.iter().all(reads_only),
        Operation::ForEach { operations, .. } => operations.iter().all(reads_only),
        Operation::ConstInt { .. }
        | Operation::ConstBool { .. }
        | Operation::ConstDuration { .. }
        | Operation::ConstScheduleBoundary { .. }
        | Operation::ConstEntryValueDomain { .. }
        | Operation::ConstVoteDomain { .. }
        | Operation::ConstCapturedRule { .. }
        | Operation::ConstCombatMembership { .. }
        | Operation::ConstSubtype { .. }
        | Operation::AsObjectSet { .. }
        | Operation::Query { .. }
        | Operation::ResolveRegion { .. }
        | Operation::Select { .. }
        | Operation::SelectMatching { .. }
        | Operation::CountMoves { .. }
        | Operation::AggregateObjects { .. }
        | Operation::CheckedSubtractFloorZero { .. }
        | Operation::CheckedAdd { .. }
        | Operation::CheckedSubtract { .. }
        | Operation::CheckedDivide { .. }
        | Operation::CheckedNegate { .. }
        | Operation::IntegerFunction { .. }
        | Operation::CheckedMultiply { .. }
        | Operation::CompareInt { .. }
        | Operation::AsTarget { .. }
        | Operation::Return
        | Operation::Fail { .. } => true,
        Operation::ApplyAction { .. }
        | Operation::Simultaneous { .. }
        | Operation::Choose { .. }
        | Operation::PayCost { .. }
        | Operation::ChooseOutsideCard { .. }
        | Operation::SelectEntering { .. }
        | Operation::ProposeEvent { .. }
        | Operation::ProposeEventWithResult { .. }
        | Operation::ProposeZoneMoveThen { .. }
        | Operation::ReplaceDamage { .. }
        | Operation::NativeCall { .. }
        | Operation::EmitContribution { .. }
        | Operation::EmitProtection { .. }
        | Operation::EmitProhibition { .. }
        | Operation::EmitGraveyardExile { .. }
        | Operation::EmitSpellCostAdjustment { .. }
        | Operation::ChangeSpell { .. }
        | Operation::EmitPlayPermission { .. }
        | Operation::EmitDamageRule { .. }
        | Operation::EmitRestriction { .. }
        | Operation::ValidateTarget { .. }
        | Operation::CalculateCost { .. }
        | Operation::LoadCapture { .. }
        | Operation::Capture { .. } => false,
    }
}

fn settled(operations: &[Operation], reading: Reading) -> bool {
    operations.iter().all(|operation| match operation {
        Operation::ConstInt { .. }
        | Operation::ConstBool { .. }
        | Operation::ConstSubtype { .. }
        | Operation::AsObjectSet { .. }
        // A player's counters are read through the common target value.
        | Operation::AsTarget { .. }
        | Operation::ResolveRegion { .. }
        | Operation::CheckedSubtractFloorZero { .. }
        | Operation::CheckedAdd { .. }
        | Operation::CheckedSubtract { .. }
        | Operation::CheckedNegate { .. }
        | Operation::IntegerFunction { .. }
        | Operation::CheckedMultiply { .. }
        | Operation::CheckedDivide { .. }
        | Operation::CompareInt { .. }
        // A recorded move keeps the characteristics of its own moment, so no
        // continuous effect changes the count.
        | Operation::CountMoves { .. }
        | Operation::Return
        | Operation::Fail { .. } => true,
        // A held condition and the election of an optional reveal are
        // historical facts. Do not admit other cast queries that may read
        // characteristics, or a fact code supplied by the caller.
        Operation::Query {
            kind: QueryKind::ObjectCastTest,
            inputs,
            ..
        } => matches!(inputs.as_slice(), [_, code] if operations.iter().any(|op| {
            matches!(op, Operation::ConstInt { out, value }
                if out == code && *value == i64::from(crate::CastTest {
                    fact: crate::CastFact::HeldOrPaid,
                    negated: false,
                }.code()))
        })),
        Operation::Query { kind, .. } => {
            settled_query(*kind) || reading == Reading::Declaration && layered_query(*kind)
        }
        Operation::Select {
            selector: SelectorKind::RelatedObjectsOfObject,
            inputs,
            ..
        } => settled_relation(operations, inputs),
        // "The last card exiled with this": the order of exile is game state.
        Operation::Select {
            selector: SelectorKind::TopObjectsOfSetInRegion,
            inputs,
            ..
        } => inputs
            .first()
            .is_some_and(|set| of_the_record(operations, *set)),
        Operation::Select { selector, .. } => matches!(
            selector,
            SelectorKind::ObjectsInRegion
                // The order of a library is game state. Only the answer of
                // the guard is public, not the card that it reads.
                | SelectorKind::TopObjectsInRegion
                | SelectorKind::ObjectsInGraveyardsOfPlayers
                // A union of sets that the guard already reads.
                | SelectorKind::ObjectSetUnion
                | SelectorKind::PlayersInTurnOrder
                | SelectorKind::PlayersOfTheGame
                // The record of exiled cards is game state.
                | SelectorKind::ObjectsExiledWithObject
        ),
        Operation::SelectMatching { predicate, .. } => settled_predicate(predicate, reading),
        Operation::AggregateObjects {
            objects, measure, ..
        } => match measure {
            ObjectMeasure::Number(number) => {
                *number != ObjectNumber::ControllerGraveyardCardCount
                    && (reading == Reading::Declaration
                    || matches!(number, ObjectNumber::ManaValue | ObjectNumber::ColorCount)
                    // A card outside the battlefield has its power and
                    // toughness whatever the layers of a permanent say.
                    || matches!(number, ObjectNumber::Power | ObjectNumber::Toughness)
                        && (of_the_record(operations, *objects)
                            || in_graveyards(operations, *objects)))
            }
            // Layers 1 to 5 set names, types and colors (rule 613.1), and
            // counters are game state.
            ObjectMeasure::Quality(_) | ObjectMeasure::Counters(_) => true,
        },
        Operation::If {
            then_operations,
            else_operations,
            ..
        } => settled(then_operations, reading) && settled(else_operations, reading),
        Operation::ForEach { operations, .. } => settled(operations, reading),
        _ => false,
    })
}

/// Whether every object of `set` is a card in a graveyard.
fn in_graveyards(operations: &[Operation], set: Register) -> bool {
    operations.iter().any(|operation| match operation {
        Operation::Select {
            out,
            selector,
            inputs,
            ..
        } => {
            *out == set
                && (*selector == SelectorKind::ObjectsInGraveyardsOfPlayers
                    || *selector == SelectorKind::ObjectsInRegion
                        && inputs
                            .first()
                            .is_some_and(|region| is_graveyard(operations, *region)))
        }
        Operation::SelectMatching { out, objects, .. } => {
            *out == set && in_graveyards(operations, *objects)
        }
        _ => false,
    })
}

fn is_graveyard(operations: &[Operation], region: Register) -> bool {
    operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::ResolveRegion {
                out,
                kind: RegionKind::Graveyard,
                ..
            } if *out == region
        )
    })
}

/// Whether every object of `set` is a card of the record of exiled cards.
fn of_the_record(operations: &[Operation], set: Register) -> bool {
    operations.iter().any(|operation| match operation {
        Operation::Select {
            out,
            selector,
            inputs,
            ..
        } => {
            *out == set
                && (*selector == SelectorKind::ObjectsExiledWithObject
                    || *selector == SelectorKind::TopObjectsOfSetInRegion
                        && inputs
                            .first()
                            .is_some_and(|part| of_the_record(operations, *part)))
        }
        Operation::SelectMatching { out, objects, .. } => {
            *out == set
                && (of_the_record(operations, *objects) || in_graveyards(operations, *objects))
        }
        _ => false,
    })
}

/// The relations that the game record states without a characteristic: the
/// blockers of an attacker, the permanents of its defending player and the
/// attachments of an object. The block that selects a relation states it as
/// a constant.
fn settled_relation(operations: &[Operation], inputs: &[Register]) -> bool {
    let [_, relation] = inputs else {
        return false;
    };
    operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::ConstInt { out, value }
                if out == relation
                    && matches!(
                        ObjectRelationKind::from_runtime_tag(*value),
                        Some(
                            ObjectRelationKind::CurrentBlockers
                                | ObjectRelationKind::DefendingPlayerPermanents
                                | ObjectRelationKind::Attachments
                        )
                    )
        )
    })
}

const fn settled_query(kind: QueryKind) -> bool {
    matches!(
        kind,
        QueryKind::ActivePlayer
            // The player that the source records, which no layer changes.
            | QueryKind::ChosenPlayer
            // A designation is game state, not a characteristic.
            | QueryKind::ChosenAnchorWord
            | QueryKind::AttachedObject
            | QueryKind::Controller
            | QueryKind::ControlledBasicLandTypeCount
            | QueryKind::ControlledPermanentColorCount
            // Devotion reads printed costs and controllers (rule 700.5a).
            | QueryKind::ControllerDevotion
            | QueryKind::CreaturesDiedThisTurn
            // Combat records who defends against an attacker (rule 508.5).
            | QueryKind::DefendingPlayer
            // Recorded deaths keep the controller and owner of their moment.
            | QueryKind::FilteredCreatureDeathsThisTurn
            // No continuous effect changes a number of counters (rule 122.1).
            | QueryKind::ObjectCounterCount
            | QueryKind::ObjectInSet
            | QueryKind::ObjectOwner
            | QueryKind::ObjectReferenceCounterCount
            | QueryKind::CreatorCounterCount
            | QueryKind::ObjectSetSize
            // Mutations are a record of the permanent (rule 702.140).
            | QueryKind::ObjectTimesMutated
            | QueryKind::SpellAnnouncedX
            | QueryKind::ObjectTimesKicked
            | QueryKind::OpponentCount
            | QueryKind::OpponentsDamageThisTurn
            | QueryKind::OpponentsCardsDrawnThisTurn
            | QueryKind::PlayerAttackedThisTurn
            | QueryKind::PlayerAttackedPlayerThisTurn
            | QueryKind::PlayerCardsDrawnThisTurn
            | QueryKind::PlayerDamageThisTurn
            | QueryKind::PlayerFact
            | QueryKind::PlayerExtreme
            | QueryKind::PlayerGroupExtreme
            | QueryKind::PlayerCounterExtreme
            | QueryKind::AbilityResolutionsThisTurn
            | QueryKind::AnnouncedShare
            | QueryKind::PermanentCastingMana
            | QueryKind::PlayerGainedLifeThisTurn
            | QueryKind::PlayerGraveyardCardTypeCount
            | QueryKind::PlayerHandSize
            | QueryKind::PlayerHasCitysBlessing
            | QueryKind::PlayerLifeGainedThisTurn
            | QueryKind::PlayerLifeTotal
            | QueryKind::PlayerNonhandSpellsCastThisTurn
            | QueryKind::PlayerPartySize
            | QueryKind::PlayerPermanentLeftBattlefieldThisTurn
            | QueryKind::PlayerSpeed
            | QueryKind::PlayerSpellsCastThisTurn
            | QueryKind::PlayerStartingLife
            | QueryKind::PlayersAreOpponents
            | QueryKind::RegionObjectCount
            | QueryKind::SamePlayer
            | QueryKind::TurnWindow
    )
}

/// The values that layers 6 and 7 set.
const fn layered_query(kind: QueryKind) -> bool {
    matches!(
        kind,
        QueryKind::ControlledCreatureDistinctPowerCount
            | QueryKind::ControlledCreaturesPowerAtLeastCount
            | QueryKind::ObjectCharacteristicCount
            | QueryKind::ObjectPower
            | QueryKind::ObjectToughness
            | QueryKind::TargetPower
            | QueryKind::TargetToughness
            | QueryKind::TargetHasKeyword
            | QueryKind::TargetMatchesCharacteristics
    )
}

fn settled_predicate(predicate: &ObjectPredicate, reading: Reading) -> bool {
    match predicate {
        ObjectPredicate::All(members) | ObjectPredicate::Any(members) => members
            .iter()
            .all(|member| settled_predicate(member, reading)),
        // An attachment is a relation, which no layer changes.
        ObjectPredicate::Not(member) | ObjectPredicate::AttachedTo(member) => {
            settled_predicate(member, reading)
        }
        ObjectPredicate::Compare { number, .. } => {
            *number != ObjectNumber::ControllerGraveyardCardCount
                && (reading == Reading::Declaration
                    || matches!(number, ObjectNumber::ManaValue | ObjectNumber::ColorCount)
                    || reading == Reading::Modifying
                        && matches!(number, ObjectNumber::BasePower | ObjectNumber::BaseToughness))
        }
        ObjectPredicate::Keyword(_) => reading != Reading::Settled,
        // A recorded choice is a fact of its source, which no layer
        // changes. The candidate's quality is one of layers 1 to 5.
        ObjectPredicate::ChosenBySource { .. } | ObjectPredicate::CardTypes(_)
        | ObjectPredicate::Supertype(_)
        | ObjectPredicate::Subtype(_)
        | ObjectPredicate::Colors(_)
        | ObjectPredicate::Colorless
        | ObjectPredicate::ControlledBy(_)
        | ObjectPredicate::ControlledByOpponentOf(_) | ObjectPredicate::ControlledByMonarch
        | ObjectPredicate::OwnedBy(_) | ObjectPredicate::OwnedByOpponentOf(_)
        | ObjectPredicate::SameObject(_)
        | ObjectPredicate::Modified
        | ObjectPredicate::HasCounter
        | ObjectPredicate::CounterCount { .. }
        | ObjectPredicate::Token
        | ObjectPredicate::Tapped
        | ObjectPredicate::Attacking
        | ObjectPredicate::Blocking
        | ObjectPredicate::AttackingPlayer { .. }
        | ObjectPredicate::InSet { .. }
        | ObjectPredicate::AttachedToPlayer { .. }
        | ObjectPredicate::HasAttached(_)
        | ObjectPredicate::InBlockWith { .. }
        | ObjectPredicate::ActedWith { .. }
        | ObjectPredicate::CountersPut { .. }
        | ObjectPredicate::SharesWithExiled { .. }
        | ObjectPredicate::SharesWithPresent { .. }
        | ObjectPredicate::ExtremeAmongPresent { .. }
        | ObjectPredicate::PairedWith(_)
        | ObjectPredicate::ManaSpentFrom { .. }
        | ObjectPredicate::BlockRelation { .. }
        | ObjectPredicate::Shares { .. }
        | ObjectPredicate::CardName(_) | ObjectPredicate::CountsAsNamed(_)
        // A permanent keeps the record of its spell (rule 400.7d).
        | ObjectPredicate::CastFrom { .. }
        // No layer changes the card that represents an object.
        | ObjectPredicate::CardProperty(_) => true,
        // A static guard computes no comparison bound and makes no choice.
        ObjectPredicate::CompareInput { .. }
        | ObjectPredicate::ParityInput { .. }
        | ObjectPredicate::HasColorInput(_)
        | ObjectPredicate::HasCardNameInput(_)
        | ObjectPredicate::HasCardTypeInput(_)
        // A guard reads permanents, which have no targets.
        | ObjectPredicate::TargetsPermanent(_)
        | ObjectPredicate::TargetsPlayer(_)
        | ObjectPredicate::OnStack(_)
        | ObjectPredicate::AbilityOf(_)
        | ObjectPredicate::DamagedThisTurnBy(_) | ObjectPredicate::ConvokedSource(_)
        | ObjectPredicate::DamagedPlayerThisTurn(_)
        | ObjectPredicate::NonManaActivatedAbility
        | ObjectPredicate::HasBasicLandType => false,
        // The Adventure is on the face of the card (rule 715.2), which the
        // guard reads without deriving a characteristic.
        ObjectPredicate::State(fact) => {
            fact.settled() || *fact == ObjectStateFact::HasAdventure
        }
        ObjectPredicate::KeywordFamily(family) => settled_family(*family),
        }
}

/// Classify keyword families for static-guard reads. Level up is an
/// effective ability, so it is not settled before layer 6.
const fn settled_family(family: KeywordFamilyFact) -> bool {
    match family {
        KeywordFamilyFact::Flashback
        | KeywordFamilyFact::Disturb
        | KeywordFamilyFact::Freerunning
        | KeywordFamilyFact::Kicker
        | KeywordFamilyFact::Mutate
        | KeywordFamilyFact::Cycling
        | KeywordFamilyFact::Morph
        | KeywordFamilyFact::Disguise
        | KeywordFamilyFact::DoctorsCompanion => true,
        KeywordFamilyFact::Toxic
        | KeywordFamilyFact::Decayed
        | KeywordFamilyFact::Unearth
        | KeywordFamilyFact::Modular
        | KeywordFamilyFact::Fading
        | KeywordFamilyFact::Exhaust
        | KeywordFamilyFact::Embalm
        | KeywordFamilyFact::Eternalize
        | KeywordFamilyFact::Warp
        | KeywordFamilyFact::Blitz
        | KeywordFamilyFact::Foretell
        | KeywordFamilyFact::Convoke
        | KeywordFamilyFact::Cascade
        | KeywordFamilyFact::LevelUp => false,
    }
}

#[cfg(test)]
mod base_tests {
    use super::{ObjectNumber, ObjectPredicate, Reading, settled_predicate};

    #[test]
    fn only_modifiers_can_count_base_values_during_layer_application() {
        let compare = |number| ObjectPredicate::Compare {
            number,
            comparison: vizier_rules::IntegerComparison::Equal,
            value: 1,
        };
        let either = ObjectPredicate::Any(vec![
            compare(ObjectNumber::BasePower),
            compare(ObjectNumber::BaseToughness),
        ]);
        assert!(settled_predicate(&either, Reading::Modifying));
        assert!(!settled_predicate(&either, Reading::Counting));
        assert!(!settled_predicate(&either, Reading::Settled));
        for number in [ObjectNumber::Power, ObjectNumber::Toughness] {
            let mixed = ObjectPredicate::Any(vec![either.clone(), compare(number)]);
            assert!(!settled_predicate(&mixed, Reading::Modifying));
        }
    }
}

#[cfg(test)]
mod level_up_tests {
    use super::{KeywordFamilyFact, ObjectPredicate, Reading, settled_predicate};

    #[test]
    fn level_up_is_not_settled_before_ability_layer() {
        let level_up = ObjectPredicate::KeywordFamily(KeywordFamilyFact::LevelUp);
        for reading in [
            Reading::Settled,
            Reading::Counting,
            Reading::Modifying,
            Reading::Declaration,
        ] {
            assert!(!settled_predicate(&level_up, reading));
        }
        let printed = ObjectPredicate::KeywordFamily(KeywordFamilyFact::Flashback);
        assert!(settled_predicate(&printed, Reading::Settled));
    }
}

#[cfg(test)]
mod held_guard_tests {
    use super::{Operation, QueryKind, Reading, Register, ValueType, settled};
    use crate::{CastFact, CastTest};

    #[test]
    fn held_guard_requires_the_local_cast_test_code() {
        let source = Register::new(0, ValueType::Object);
        let code = Register::new(1, ValueType::Int);
        let test = Operation::Query {
            out: Register::new(2, ValueType::Bool),
            kind: QueryKind::ObjectCastTest,
            inputs: vec![source, code],
        };
        let literal = |value| Operation::ConstInt { out: code, value };
        let held = CastTest {
            fact: CastFact::HeldOrPaid,
            negated: false,
        };
        let accepted = |value| settled(&[literal(value), test.clone()], Reading::Settled);
        assert!(accepted(i64::from(held.code())));
        let other = CastTest {
            fact: CastFact::ManaPaid,
            negated: false,
        };
        assert!(!accepted(i64::from(other.code())));
        assert!(!accepted(i64::MAX));
        assert!(!settled(&[test], Reading::Settled));
    }
}
