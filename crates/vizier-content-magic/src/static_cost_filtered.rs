//! A spell cost adjustment that carries the shared object predicate
//! (rule 601.2f). The predicate reads the spell as it is cast.

#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_rules::{
    CastZoneOwner, EntryValueKind, ObjectNumber, ObjectPredicate, ObjectStateFact, Operation,
    RestrictionKind, SharedWith, ValueType,
};

use crate::{
    ColoredCostReduction, GrantedKeyword, PermanentType, StaticCostModifier,
    StaticCostModifierError, StaticGenericCostModification, Supertype,
};

/// The subtype words a predicate reads, borrowed from the constants of the
/// program. A predicate input names a word by its position.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpellFilterWords<'a>(pub(crate) &'a [Operation]);

impl<'a> SpellFilterWords<'a> {
    pub fn iter(self) -> impl Iterator<Item = &'a str> {
        self.0.iter().filter_map(|operation| {
            if let Operation::ConstSubtype { value, .. } = operation {
                Some(value.as_str())
            } else {
                None
            }
        })
    }
}

/// Whether every atom of `predicate` reads a characteristic that the spell
/// has while it is cast. An atom about a permanent, a player or another
/// object has no meaning here.
#[must_use]
pub fn spell_cost_predicate_is_supported(predicate: &ObjectPredicate) -> bool {
    supported(predicate, false, Reading::Characteristics)
}

/// Whether a static rule that grants abilities to spells can read `predicate`
/// from the spell that is cast: a characteristic, or that the card is a
/// commander (rule 903.3). Only a grant asks with the card at hand.
#[must_use]
pub fn granted_spell_predicate_is_supported(
    predicate: &ObjectPredicate,
    changes: &[vizier_rules::SpellChange],
) -> bool {
    let reading = if changes
        .iter()
        .all(|change| matches!(change, vizier_rules::SpellChange::GrantAbility(_)))
    {
        Reading::GrantedAbility
    } else {
        Reading::Characteristics
    };
    supported(predicate, false, reading)
}

/// Whether every atom of `predicate` reads a fact that a cost adjustment has
/// as it determines a total cost (rule 601.2f): a characteristic, or a fact
/// of the announcement, which is where the spell is cast from, what it
/// targets and whether it is kicked or cast face down.
#[must_use]
pub fn spell_adjustment_predicate_is_supported(predicate: &ObjectPredicate) -> bool {
    supported(predicate, false, Reading::Announcement)
}

/// Whether every atom of `predicate` reads a fact of an announced spell, for
/// an effect that waits for the next spell: a characteristic, or that the
/// spell is cast face down (rule 708.4).
#[must_use]
pub fn next_spell_predicate_is_supported(predicate: &ObjectPredicate) -> bool {
    supported(predicate, false, Reading::FaceDownSpell)
}

/// What a reader of an announced spell knows beyond its characteristics.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Reading {
    Characteristics,
    /// Also whether the card is a commander.
    GrantedAbility,
    /// Also whether the spell is cast face down.
    FaceDownSpell,
    /// Also the facts of the announcement.
    Announcement,
    /// Also the controller of the rule, which a test of the targets reads.
    RuleAnnouncement,
}

/// `spell_adjustment_predicate_is_supported` for a cost adjustment of a
/// permanent, whose inputs can name the permanent's controller.
#[must_use]
pub fn rule_adjustment_predicate_is_supported(predicate: &ObjectPredicate) -> bool {
    supported(predicate, false, Reading::RuleAnnouncement)
}

/// Whether the predicate asks what the spell targets.
#[must_use]
pub fn reads_targets(predicate: &ObjectPredicate) -> bool {
    let mut reads = false;
    predicate.visit(&mut |node| {
        reads |= matches!(
            node,
            ObjectPredicate::TargetsPermanent(_)
                | ObjectPredicate::TargetsPlayer(_)
                | ObjectPredicate::OnStack(vizier_rules::StackFact::SingleTarget)
        );
    });
    reads
}

/// Whether the offer of a cast can find a reduction by `predicate`. The cast
/// is offered before its targets are chosen, so the engine tries only the
/// source of the rule as a target. A reduction that another target gives would
/// leave an affordable cast unoffered.
#[must_use]
pub fn reduction_predicate_is_offerable(predicate: &ObjectPredicate) -> bool {
    if let ObjectPredicate::All(members) | ObjectPredicate::Any(members) = predicate {
        return members.iter().all(reduction_predicate_is_offerable);
    }
    if let ObjectPredicate::TargetsPermanent(member) = predicate {
        return matches!(**member, ObjectPredicate::SameObject(_));
    }
    !reads_targets(predicate)
}

/// Whether a permanent that the spell targets answers the test. The engine
/// reads it as any other permanent. `controllers` is whether the inputs of
/// the adjustment can name the controller of its rule.
fn chosen_quality_supported(kind: EntryValueKind) -> bool {
    match kind {
        EntryValueKind::Color
        | EntryValueKind::CreatureType
        | EntryValueKind::CardType
        | EntryValueKind::CardName(_) => true,
        EntryValueKind::Opponent
        | EntryValueKind::Player
        | EntryValueKind::LookedAtOpponent
        | EntryValueKind::AnchorWords { .. }
        | EntryValueKind::Listed(_)
        | EntryValueKind::BasicLandType
        | EntryValueKind::ColorExceptWhite
        | EntryValueKind::ColorExceptBlue
        | EntryValueKind::ColorExceptBlack
        | EntryValueKind::ColorExceptRed
        | EntryValueKind::ColorExceptGreen
        | EntryValueKind::ControllingOpponent
        | EntryValueKind::Parity
        | EntryValueKind::OtherCreature => false,
    }
}

/// Whether `predicate` reads only facts that a permanent has, with its
/// controller when `controllers` is set, and with values chosen by the source
/// when `chosen` is set.
fn target_supported(predicate: &ObjectPredicate, controllers: bool, chosen: bool) -> bool {
    match predicate {
        ObjectPredicate::All(members) | ObjectPredicate::Any(members) => members
            .iter()
            .all(|member| target_supported(member, controllers, chosen)),
        ObjectPredicate::Not(member) => target_supported(member, controllers, chosen),
        ObjectPredicate::ControlledBy(_)
        | ObjectPredicate::ControlledByOpponentOf(_)
        | ObjectPredicate::ControlledByMonarch => controllers,
        ObjectPredicate::ChosenBySource { kind, .. } => chosen && chosen_quality_supported(*kind),
        ObjectPredicate::SameObject(_)
        | ObjectPredicate::CardTypes(_)
        | ObjectPredicate::Subtype(_)
        | ObjectPredicate::Colors(_)
        | ObjectPredicate::Colorless
        | ObjectPredicate::Token
        | ObjectPredicate::Tapped => true,
        ObjectPredicate::Supertype(tag) => Supertype::from_runtime_tag(*tag).is_some(),
        ObjectPredicate::Keyword(tag) => GrantedKeyword::from_runtime_tag(*tag).is_some(),
        // A permanent keeps the commander designation (rule 903.3).
        ObjectPredicate::State(fact) => *fact == ObjectStateFact::Commander,
        ObjectPredicate::OwnedBy(_)
        | ObjectPredicate::OwnedByOpponentOf(_)
        | ObjectPredicate::Compare { .. }
        | ObjectPredicate::CompareInput { .. }
        | ObjectPredicate::ParityInput { .. }
        | ObjectPredicate::Modified
        | ObjectPredicate::HasCounter
        | ObjectPredicate::CounterCount { .. }
        | ObjectPredicate::Attacking
        | ObjectPredicate::Blocking
        | ObjectPredicate::CardName(_)
        | ObjectPredicate::CountsAsNamed(_)
        | ObjectPredicate::HasColorInput(_)
        | ObjectPredicate::CardProperty(_)
        | ObjectPredicate::HasCardNameInput(_)
        | ObjectPredicate::HasCardTypeInput(_)
        | ObjectPredicate::AttachedTo(_)
        | ObjectPredicate::Shares { .. }
        | ObjectPredicate::KeywordFamily(_)
        | ObjectPredicate::AttackingPlayer { .. }
        | ObjectPredicate::BlockRelation { .. }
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
        | ObjectPredicate::TargetsPermanent(_)
        | ObjectPredicate::TargetsPlayer(_)
        | ObjectPredicate::OnStack(_)
        | ObjectPredicate::AbilityOf(_)
        | ObjectPredicate::CastFrom { .. }
        | ObjectPredicate::DamagedThisTurnBy(_)
        | ObjectPredicate::ConvokedSource(_)
        | ObjectPredicate::DamagedPlayerThisTurn(_)
        | ObjectPredicate::NonManaActivatedAbility
        | ObjectPredicate::HasBasicLandType => false,
    }
}

/// `creature` records an enclosing conjunct that requires a creature spell.
/// Only then does the spell surely have a power and a toughness (rule 208.1).
fn supported(predicate: &ObjectPredicate, creature: bool, reading: Reading) -> bool {
    match predicate {
        ObjectPredicate::All(members) => {
            let creature = creature
                || members.iter().any(|member| {
                    matches!(member, ObjectPredicate::CardTypes(mask)
                        if *mask == PermanentType::Creature.runtime_bit())
                });
            members
                .iter()
                .all(|member| supported(member, creature, reading))
        }
        ObjectPredicate::Any(members) => members
            .iter()
            .all(|member| supported(member, creature, reading)),
        ObjectPredicate::Not(member) => supported(member, creature, reading),
        ObjectPredicate::State(fact) => match reading {
            Reading::Characteristics => false,
            Reading::GrantedAbility => *fact == ObjectStateFact::Commander,
            Reading::FaceDownSpell => *fact == ObjectStateFact::FaceDown,
            // The caster chooses a kicker and a face-down cast before the
            // total cost (rules 601.2b and 708.4). A creature spell also has
            // a power and toughness to compare (rule 208.1).
            Reading::Announcement | Reading::RuleAnnouncement => {
                matches!(
                    *fact,
                    ObjectStateFact::HasAdventure
                        | ObjectStateFact::Kicked
                        | ObjectStateFact::FaceDown
                ) || (creature
                    && matches!(
                        *fact,
                        ObjectStateFact::PowerBelowToughness | ObjectStateFact::PowerEqualsToughness
                    ))
            }
        },
        ObjectPredicate::TargetsPermanent(test) => match reading {
            Reading::Characteristics | Reading::GrantedAbility | Reading::FaceDownSpell => false,
            Reading::Announcement => target_supported(test, false, false),
            Reading::RuleAnnouncement => target_supported(test, true, false),
        },
        // Only a rule of a permanent has a player input.
        ObjectPredicate::TargetsPlayer(players) => match reading {
            Reading::Characteristics | Reading::GrantedAbility | Reading::FaceDownSpell => false,
            Reading::Announcement => players.input().is_none(),
            Reading::RuleAnnouncement => true,
        },
        ObjectPredicate::CastFrom { owner, by, .. } => {
            matches!(reading, Reading::RuleAnnouncement)
                || (matches!(reading, Reading::Announcement)
                    && by.is_none()
                    && !matches!(owner, CastZoneOwner::Player(_)))
        }
        ObjectPredicate::CardTypes(_)
        | ObjectPredicate::Subtype(_)
        | ObjectPredicate::Colors(_)
        | ObjectPredicate::Colorless => true,
        // The reader of a rule of a permanent binds its source and can ask
        // the exiled cards. An effect that waits for a spell has no source.
        // It asks the objects that are present in the same way. The printed
        // mana cost of the spell states its {X} (rule 107.3), and a face-down
        // spell has no mana cost.
        ObjectPredicate::SharesWithExiled { .. }
        | ObjectPredicate::SharesWithPresent { .. }
        | ObjectPredicate::CardProperty(vizier_rules::CardProperty::ManaCostContainsX) => {
            reading != Reading::FaceDownSpell
        }
        // A spell has no basic land type.
        ObjectPredicate::ChosenBySource { kind, .. } => chosen_quality_supported(*kind),
        ObjectPredicate::Supertype(tag) => Supertype::from_runtime_tag(*tag).is_some(),
        ObjectPredicate::Keyword(tag) => GrantedKeyword::from_runtime_tag(*tag).is_some(),
        ObjectPredicate::Compare { number, .. } => match number {
            ObjectNumber::ManaValue | ObjectNumber::ColorCount => true,
            ObjectNumber::Power
            | ObjectNumber::Toughness
            | ObjectNumber::PowerPlusToughness => creature,
            ObjectNumber::BasePower
            | ObjectNumber::BaseToughness
            | ObjectNumber::CommandZoneCasts | ObjectNumber::ToxicValue
            | ObjectNumber::CastPositionThisTurn
            | ObjectNumber::ControllerGraveyardCardCount => false,
        },
        ObjectPredicate::OwnedBy(_) | ObjectPredicate::OwnedByOpponentOf(_) => {
            reading == Reading::RuleAnnouncement
        }
        ObjectPredicate::Shares { with, .. } => {
            reading == Reading::RuleAnnouncement && *with == SharedWith::Object
        }
        ObjectPredicate::SameObject(_) => reading == Reading::RuleAnnouncement,
        ObjectPredicate::CompareInput { .. }
        | ObjectPredicate::ParityInput { .. }
        | ObjectPredicate::DamagedThisTurnBy(_) | ObjectPredicate::ConvokedSource(_)
        | ObjectPredicate::DamagedPlayerThisTurn(_)
        | ObjectPredicate::NonManaActivatedAbility
        | ObjectPredicate::HasBasicLandType
        | ObjectPredicate::ControlledBy(_)
        | ObjectPredicate::ControlledByOpponentOf(_) | ObjectPredicate::ControlledByMonarch
        | ObjectPredicate::Modified
        | ObjectPredicate::HasCounter
        | ObjectPredicate::CounterCount { .. }
        | ObjectPredicate::Token
        | ObjectPredicate::Tapped
        | ObjectPredicate::Attacking
        | ObjectPredicate::Blocking
        | ObjectPredicate::HasColorInput(_)
        | ObjectPredicate::CardProperty(_)
        | ObjectPredicate::HasCardNameInput(_)
        | ObjectPredicate::HasCardTypeInput(_)
        // A spell is attached to nothing while it is cast.
        | ObjectPredicate::AttachedTo(_)
        | ObjectPredicate::KeywordFamily(_)
        | ObjectPredicate::AttackingPlayer { .. }
        | ObjectPredicate::InSet { .. }
        | ObjectPredicate::AttachedToPlayer { .. }
        | ObjectPredicate::HasAttached(_)
        | ObjectPredicate::InBlockWith { .. }
        | ObjectPredicate::ActedWith { .. }
        | ObjectPredicate::CountersPut { .. }
        | ObjectPredicate::PairedWith(_)
        | ObjectPredicate::ManaSpentFrom { .. }
        | ObjectPredicate::BlockRelation { .. }
        | ObjectPredicate::OnStack(_)
        | ObjectPredicate::AbilityOf(_)
        | ObjectPredicate::ExtremeAmongPresent { .. }
        | ObjectPredicate::CardName(_)
        | ObjectPredicate::CountsAsNamed(_) => false,
    }
}

/// Whether the inputs after the `words` subtype constants are the parameters
/// of the program: none, or the one that binds the source of the rule, whose
/// recorded choice an atom reads.
pub(crate) fn source_bound(
    program: &vizier_rules::Program,
    words: usize,
    inputs: &[vizier_rules::Register],
) -> bool {
    program.parameters.len() <= 1
        && program
            .parameters
            .iter()
            .all(|source| source.value_type == ValueType::Object)
        && inputs.get(words..) == Some(program.parameters.as_slice())
}

/// Whether the inputs after the `words` subtype constants are the parameters
/// of a rule's program: at most the source and the controller of the rule.
fn rule_bound(
    program: &vizier_rules::Program,
    words: usize,
    inputs: &[vizier_rules::Register],
) -> bool {
    let sources = program
        .parameters
        .iter()
        .filter(|bound| bound.value_type == ValueType::Object)
        .count();
    let controllers = program
        .parameters
        .iter()
        .filter(|bound| bound.value_type == ValueType::Player)
        .count();
    sources <= 1
        && controllers <= 1
        && sources + controllers == program.parameters.len()
        && inputs.get(words..) == Some(program.parameters.as_slice())
}

/// Whether each input that the predicate reads is there with its type.
fn inputs_typed(predicate: &ObjectPredicate, inputs: &[vizier_rules::Register]) -> bool {
    let mut typed = true;
    predicate.visit(&mut |node| {
        typed &= node.inputs().all(|(index, value_type)| {
            inputs
                .get(usize::from(index))
                .is_some_and(|input| input.value_type == value_type)
        });
    });
    typed
}

pub(crate) fn decode(
    program: &vizier_rules::Program,
) -> Result<StaticCostModifier<'_>, StaticCostModifierError> {
    let Some((Operation::Return, operations)) = program.operations.split_last() else {
        return Err(StaticCostModifierError);
    };
    let (operations, life) = life_payment(operations)?;
    let (operations, activation) = activation(operations)?;
    let (operations, count) = counted(operations)?;
    let (operations, colored) = colored(operations)?;
    let Some((
        Operation::EmitSpellCostAdjustment {
            payer,
            predicate,
            inputs,
            amount,
            increase,
        },
        words,
    )) = operations.split_last()
    else {
        return Err(StaticCostModifierError);
    };
    // A change of life alone moves no mana.
    let life_alone = *increase && life.is_some() && *amount == 0 && count.is_none();
    if (*amount == 0 && !life_alone) || !rule_bound(program, words.len(), inputs) {
        return Err(StaticCostModifierError);
    }
    for (word, input) in words.iter().zip(inputs) {
        let Operation::ConstSubtype { out, value } = word else {
            return Err(StaticCostModifierError);
        };
        if out != input
            || out.value_type != ValueType::Subtype
            || value.is_empty()
            || crate::is_land_subtype(value)
        {
            return Err(StaticCostModifierError);
        }
    }
    // The amount of the operation is every unit that the change moves. The
    // colored units leave the rest as generic mana.
    let generic = amount
        .checked_sub(colored.map_or(0, ColoredCostReduction::total))
        .ok_or(StaticCostModifierError)?;
    if colored.is_some() && (*increase || count.is_some() || activation.is_some()) {
        return Err(StaticCostModifierError);
    }
    // A payment of life takes exactly one colored symbol, and an additional
    // cost of life changes no mana (rule 118.8).
    if life.is_some()
        && !life_alone
        && !colored.is_some_and(|colored| {
            generic == 0 && !colored.spills_into_generic && colored.total() == 1
        })
    {
        return Err(StaticCostModifierError);
    }
    if let Some(activation) = activation {
        let counted_boast = activation.class == ActivationClass::Boast
            && count.is_some()
            && *payer == crate::SpellCostPayer::SourceController
            && activation.control == ActivationSourceControl::Any
            && activation.minimum == 0
            && !*increase
            && predicate.is_none()
            && inputs.is_empty();
        let fixed = activation.class != ActivationClass::Boast && count.is_none();
        let readable = (fixed || counted_boast)
            && life.is_none()
            && rule_bound(program, words.len(), inputs)
            && (!*increase || activation.minimum == 0)
            // Loyalty counters are added to loyalty abilities alone.
            && (!activation.loyalty || (*increase && activation.class == ActivationClass::Loyalty))
            && predicate
                .as_ref()
                .map_or(words.is_empty(), activation_source_predicate_is_supported)
            && predicate
                .as_ref()
                .is_none_or(|predicate| inputs_typed(predicate, inputs));
        if !readable {
            return Err(StaticCostModifierError);
        }
        return Ok(StaticCostModifier::ActivationAdjustment {
            payer: *payer,
            predicate: predicate.as_ref(),
            words: SpellFilterWords(words),
            bound: &inputs[words.len()..],
            control: activation.control,
            class: activation.class,
            count,
            modification: if activation.loyalty {
                StaticGenericCostModification::LoyaltyCounters(*amount)
            } else if *increase {
                StaticGenericCostModification::Increase(*amount)
            } else {
                StaticGenericCostModification::Reduce {
                    amount: *amount,
                    minimum_total_mana: activation.minimum,
                }
            },
        });
    }
    let readable = predicate
        .as_ref()
        .map_or(words.is_empty(), rule_adjustment_predicate_is_supported)
        && predicate
            .as_ref()
            .is_none_or(|predicate| inputs_typed(predicate, inputs))
        && (*increase
            || predicate
                .as_ref()
                .is_none_or(reduction_predicate_is_offerable));
    if !readable {
        return Err(StaticCostModifierError);
    }
    Ok(StaticCostModifier::FilteredSpellAdjustment {
        payer: *payer,
        predicate: predicate.as_ref(),
        words: SpellFilterWords(words),
        bound: &program.parameters,
        generic,
        colored,
        increase: *increase,
        count,
        life,
    })
}

/// Counted activations read the size of a set in a separate source/controller
/// program. Reject a missing program or a marker naming any other register.
pub(crate) fn activation_count(program: &vizier_rules::Program, register: u16) -> bool {
    program.kind == vizier_rules::ProgramKind::TriggerCondition
        && program.captures.is_empty()
        && matches!(
            program.parameters.as_slice(),
            [source, player]
                if source.value_type == ValueType::Object && player.value_type == ValueType::Player
        )
        && program.operations.iter().all(crate::reads_only)
        && program.operations.iter().any(|op| {
            matches!(
                op,
                Operation::Query {
                    kind: vizier_rules::QueryKind::ObjectSetSize,
                    out,
                    ..
                } if out.index == register && out.value_type == ValueType::Int
            )
        })
}

/// Who must control the object whose activated ability a cost change names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActivationSourceControl {
    Any,
    /// The controller of the permanent that makes the change.
    You,
    Opponent,
    /// The object is a card in the graveyard of that controller, not a
    /// permanent (rule 109.2).
    YourGraveyard,
}

/// Which activated abilities a cost change names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActivationClass {
    Any,
    Nonmana,
    Equip,
    Cycling,
    /// Exhaust abilities (rule 702.177).
    Exhaust,
    /// Power-up abilities (rule 702.193).
    PowerUp,
    /// Loyalty abilities (rule 606.2).
    Loyalty,
    /// Ninjutsu abilities (rule 702.49a).
    Ninjutsu,
    /// The unlock costs of Room doors (rule 709.5e).
    Unlock,
    /// The plot costs of cards in a hand (rule 702.170a).
    Plot,
    /// Boast abilities (rule 702.142a).
    Boast,
}

impl ActivationSourceControl {
    #[must_use]
    pub const fn operand(self) -> i64 {
        match self {
            Self::Any => 0,
            Self::You => 1,
            Self::Opponent => 2,
            Self::YourGraveyard => 3,
        }
    }

    fn from_operand(operand: i64) -> Option<Self> {
        [Self::Any, Self::You, Self::Opponent, Self::YourGraveyard]
            .into_iter()
            .find(|control| control.operand() == operand)
    }
}

impl ActivationClass {
    #[must_use]
    pub const fn operand(self) -> i64 {
        match self {
            Self::Any => 0,
            Self::Nonmana => 1,
            Self::Equip => 2,
            Self::Cycling => 3,
            Self::Exhaust => 4,
            Self::PowerUp => 5,
            Self::Loyalty => 6,
            Self::Ninjutsu => 7,
            Self::Unlock => 8,
            Self::Plot => 9,
            Self::Boast => 10,
        }
    }

    pub(crate) fn from_operand(operand: i64) -> Option<Self> {
        [
            Self::Any,
            Self::Nonmana,
            Self::Equip,
            Self::Cycling,
            Self::Exhaust,
            Self::PowerUp,
            Self::Loyalty,
            Self::Ninjutsu,
            Self::Unlock,
            Self::Plot,
            Self::Boast,
        ]
        .into_iter()
        .find(|class| class.operand() == operand)
    }
}

/// Whether every atom of `predicate` reads a fact that the object whose
/// ability is activated has, or its announced permanent targets (rules 602.2b
/// and 601.2f).
#[must_use]
pub fn activation_source_predicate_is_supported(predicate: &ObjectPredicate) -> bool {
    match predicate {
        ObjectPredicate::All(members) | ObjectPredicate::Any(members) => {
            members.iter().all(activation_source_predicate_is_supported)
        }
        ObjectPredicate::Not(member) => activation_source_predicate_is_supported(member),
        ObjectPredicate::TargetsPermanent(test) => target_supported(test, true, true),
        ObjectPredicate::SameObject(_)
        | ObjectPredicate::CardTypes(_)
        | ObjectPredicate::Subtype(_)
        | ObjectPredicate::Supertype(_)
        | ObjectPredicate::Colors(_)
        | ObjectPredicate::Colorless
        | ObjectPredicate::Token
        | ObjectPredicate::Tapped
        | ObjectPredicate::Keyword(_)
        | ObjectPredicate::ChosenBySource { .. }
        | ObjectPredicate::State(_)
        | ObjectPredicate::ControlledBy(_)
        | ObjectPredicate::ControlledByOpponentOf(_)
        | ObjectPredicate::ControlledByMonarch
        | ObjectPredicate::OwnedBy(_)
        | ObjectPredicate::OwnedByOpponentOf(_)
        | ObjectPredicate::Compare { .. }
        | ObjectPredicate::CompareInput { .. }
        | ObjectPredicate::ParityInput { .. }
        | ObjectPredicate::Modified
        | ObjectPredicate::HasCounter
        | ObjectPredicate::CounterCount { .. }
        | ObjectPredicate::Attacking
        | ObjectPredicate::Blocking
        | ObjectPredicate::CardName(_)
        | ObjectPredicate::CountsAsNamed(_)
        | ObjectPredicate::HasColorInput(_)
        | ObjectPredicate::CardProperty(_)
        | ObjectPredicate::HasCardNameInput(_)
        | ObjectPredicate::AttachedTo(_)
        | ObjectPredicate::Shares { .. }
        | ObjectPredicate::KeywordFamily(_)
        | ObjectPredicate::AttackingPlayer { .. }
        | ObjectPredicate::BlockRelation { .. }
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
        | ObjectPredicate::TargetsPlayer(_)
        | ObjectPredicate::OnStack(_)
        | ObjectPredicate::AbilityOf(_)
        | ObjectPredicate::CastFrom { .. }
        | ObjectPredicate::DamagedThisTurnBy(_)
        | ObjectPredicate::ConvokedSource(_)
        | ObjectPredicate::DamagedPlayerThisTurn(_)
        | ObjectPredicate::NonManaActivatedAbility
        | ObjectPredicate::HasBasicLandType
        | ObjectPredicate::HasCardTypeInput(_) => target_supported(predicate, false, true),
    }
}

/// The operands of a marker that prices activated abilities.
struct Activation {
    control: ActivationSourceControl,
    class: ActivationClass,
    minimum: u32,
    /// The change moves loyalty counters in place of mana.
    loyalty: bool,
}

/// Split the marker of a payment of life from the instructions before it.
fn life_payment(
    operations: &[Operation],
) -> Result<(&[Operation], Option<u32>), StaticCostModifierError> {
    let Some((
        Operation::EmitRestriction {
            kind: RestrictionKind::SpellCostChangeLife,
            inputs,
        },
        before,
    )) = operations.split_last()
    else {
        return Ok((operations, None));
    };
    let Some((Operation::ConstInt { out, value }, before)) = before.split_last() else {
        return Err(StaticCostModifierError);
    };
    let life = u32::try_from(*value).ok().filter(|life| *life > 0);
    if inputs.as_slice() != [*out] || life.is_none() {
        return Err(StaticCostModifierError);
    }
    Ok((before, life))
}

/// Split the marker of an activation change from the instructions before it.
fn activation(
    operations: &[Operation],
) -> Result<(&[Operation], Option<Activation>), StaticCostModifierError> {
    let Some((
        Operation::EmitRestriction {
            kind:
                kind @ (RestrictionKind::ActivationCostAdjustment
                | RestrictionKind::LoyaltyCostAdjustment),
            inputs,
        },
        before,
    )) = operations.split_last()
    else {
        return Ok((operations, None));
    };
    let [
        before @ ..,
        Operation::ConstInt {
            out: control_register,
            value: control,
        },
        Operation::ConstInt {
            out: class_register,
            value: class,
        },
        Operation::ConstInt {
            out: minimum_register,
            value: minimum,
        },
    ] = before
    else {
        return Err(StaticCostModifierError);
    };
    if inputs.as_slice() != [*control_register, *class_register, *minimum_register] {
        return Err(StaticCostModifierError);
    }
    Ok((
        before,
        Some(Activation {
            control: ActivationSourceControl::from_operand(*control)
                .ok_or(StaticCostModifierError)?,
            class: ActivationClass::from_operand(*class).ok_or(StaticCostModifierError)?,
            minimum: u32::try_from(*minimum).map_err(|_| StaticCostModifierError)?,
            loyalty: *kind == RestrictionKind::LoyaltyCostAdjustment,
        }),
    ))
}

/// Split the colored units of a reduction from the instructions before them.
pub(crate) fn colored(
    operations: &[Operation],
) -> Result<(&[Operation], Option<ColoredCostReduction>), StaticCostModifierError> {
    let Some((
        Operation::EmitRestriction {
            kind: RestrictionKind::SpellCostAdjustmentColored,
            inputs,
        },
        before,
    )) = operations.split_last()
    else {
        return Ok((operations, None));
    };
    let Some(split) = before.len().checked_sub(inputs.len()) else {
        return Err(StaticCostModifierError);
    };
    let (before, constants) = before.split_at(split);
    let mut values = [0_u8; 6];
    if inputs.len() != values.len() {
        return Err(StaticCostModifierError);
    }
    for ((value, input), constant) in values.iter_mut().zip(inputs).zip(constants) {
        let Operation::ConstInt {
            out,
            value: constant,
        } = constant
        else {
            return Err(StaticCostModifierError);
        };
        if out != input {
            return Err(StaticCostModifierError);
        }
        *value = u8::try_from(*constant).map_err(|_| StaticCostModifierError)?;
    }
    let [white, blue, black, red, green, spills] = values;
    let reduction = ColoredCostReduction {
        units: [white, blue, black, red, green],
        spills_into_generic: spills == 1,
    };
    if spills > 1 || reduction.total() == 0 {
        return Err(StaticCostModifierError);
    }
    Ok((before, Some(reduction)))
}

/// Split the register of a counted adjustment from the instructions before it.
fn counted(
    operations: &[Operation],
) -> Result<(&[Operation], Option<u16>), StaticCostModifierError> {
    let Some((
        Operation::EmitRestriction {
            kind: RestrictionKind::SpellCostAdjustmentByCount,
            inputs,
        },
        before,
    )) = operations.split_last()
    else {
        return Ok((operations, None));
    };
    let Some((Operation::ConstInt { out, value }, before)) = before.split_last() else {
        return Err(StaticCostModifierError);
    };
    if inputs.as_slice() != [*out] {
        return Err(StaticCostModifierError);
    }
    let register = u16::try_from(*value).map_err(|_| StaticCostModifierError)?;
    Ok((before, Some(register)))
}

#[cfg(test)]
mod controller_graveyard_count_tests {
    use super::*;
    use vizier_rules::IntegerComparison;

    #[test]
    fn spell_reader_modes_refuse_controller_counts_including_nested_predicates() {
        let comparison = |number| ObjectPredicate::Compare {
            number,
            comparison: IntegerComparison::GreaterThanOrEqual,
            value: 3,
        };
        for reading in [
            Reading::Characteristics,
            Reading::GrantedAbility,
            Reading::FaceDownSpell,
            Reading::Announcement,
            Reading::RuleAnnouncement,
        ] {
            let count = comparison(ObjectNumber::ControllerGraveyardCardCount);
            for predicate in [
                count.clone(),
                ObjectPredicate::Not(Box::new(count.clone())),
                ObjectPredicate::All(vec![ObjectPredicate::Colorless, count.clone()]),
                ObjectPredicate::Any(vec![ObjectPredicate::Colorless, count]),
            ] {
                assert!(!supported(&predicate, false, reading));
                assert!(!supported(&predicate, true, reading));
            }
            assert!(supported(
                &comparison(ObjectNumber::ManaValue),
                false,
                reading
            ));
        }
        assert!(!activation_source_predicate_is_supported(&comparison(
            ObjectNumber::ControllerGraveyardCardCount
        )));
    }
}
