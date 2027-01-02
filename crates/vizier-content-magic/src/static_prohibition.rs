//! Decoding of the `EmitProhibition` contributions (rule 101.2). A static
//! prohibition is one restriction of the catalog. A block prohibition that a
//! resolving spell or ability creates is one operation: with a captured
//! attacker, or on every creature that a predicate describes while the effect
//! lasts (rules 509.1b and 611.2c).

#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_rules::{
    CaptureKind, CastZoneOwner, LiveRule, LiveWindow, ObjectNumber, ObjectPredicate,
    ObjectStateFact, Operation, Program, ProgramKind, ProhibitedAct, ValueType,
};

use crate::{
    EntryValueKind, GrantedKeyword, StaticOperation, StaticProgramError, StaticRestriction,
    StaticRestrictionError, Supertype,
};

/// Whether every atom of `predicate` reads what a blocking creature has. An
/// atom about another player or object has no operand in this contribution.
#[must_use]
pub fn blocker_predicate_is_supported(predicate: &ObjectPredicate) -> bool {
    match predicate {
        ObjectPredicate::All(members) | ObjectPredicate::Any(members) => {
            !members.is_empty() && members.iter().all(blocker_predicate_is_supported)
        }
        ObjectPredicate::Not(member) => blocker_predicate_is_supported(member),
        ObjectPredicate::CardTypes(_)
        | ObjectPredicate::Subtype(_)
        | ObjectPredicate::Colors(_)
        | ObjectPredicate::Colorless
        | ObjectPredicate::Token
        | ObjectPredicate::ControlledByMonarch => true,
        ObjectPredicate::Supertype(tag) => Supertype::from_runtime_tag(*tag).is_some(),
        ObjectPredicate::Keyword(tag) => GrantedKeyword::from_runtime_tag(*tag).is_some(),
        // The engine reads the name of the blocker as it is then.
        ObjectPredicate::State(ObjectStateFact::Nameless) => true,
        ObjectPredicate::Compare { number, .. } => match number {
            ObjectNumber::Power
            | ObjectNumber::Toughness
            | ObjectNumber::ManaValue
            | ObjectNumber::ColorCount
            | ObjectNumber::PowerPlusToughness => true,
            ObjectNumber::BasePower
            | ObjectNumber::BaseToughness
            | ObjectNumber::CommandZoneCasts
            | ObjectNumber::ToxicValue
            | ObjectNumber::CastPositionThisTurn
            | ObjectNumber::ControllerGraveyardCardCount => false,
        },
        ObjectPredicate::CompareInput { .. }
        | ObjectPredicate::ParityInput { .. }
        | ObjectPredicate::ControlledBy(_)
        | ObjectPredicate::ControlledByOpponentOf(_)
        | ObjectPredicate::OwnedBy(_)
        | ObjectPredicate::OwnedByOpponentOf(_)
        | ObjectPredicate::SameObject(_)
        | ObjectPredicate::Modified
        | ObjectPredicate::HasCounter
        | ObjectPredicate::CounterCount { .. }
        | ObjectPredicate::Tapped
        | ObjectPredicate::Attacking
        | ObjectPredicate::Blocking
        | ObjectPredicate::State(_)
        | ObjectPredicate::ChosenBySource { .. }
        | ObjectPredicate::HasColorInput(_)
        | ObjectPredicate::CardProperty(_)
        | ObjectPredicate::HasCardNameInput(_)
        | ObjectPredicate::HasCardTypeInput(_)
        | ObjectPredicate::AttachedTo(_)
        | ObjectPredicate::KeywordFamily(_)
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
        | ObjectPredicate::TargetsPermanent(_)
        | ObjectPredicate::TargetsPlayer(_)
        | ObjectPredicate::OnStack(_)
        | ObjectPredicate::AbilityOf(_)
        | ObjectPredicate::CastFrom { .. }
        | ObjectPredicate::DamagedThisTurnBy(_)
        | ObjectPredicate::ConvokedSource(_)
        | ObjectPredicate::DamagedPlayerThisTurn(_)
        | ObjectPredicate::NonManaActivatedAbility
        | ObjectPredicate::HasBasicLandType
        | ObjectPredicate::BlockRelation { .. }
        | ObjectPredicate::Shares { .. }
        | ObjectPredicate::CardName(_)
        | ObjectPredicate::CountsAsNamed(_) => false,
    }
}

/// Whether a static block rule can test each permanent: the facts of a
/// blocker, and the inputs that compare its controller or a number with the
/// source of the rule.
#[must_use]
pub fn related_predicate_is_supported(
    predicate: &ObjectPredicate,
    operands: &[crate::RuleOperand],
) -> bool {
    use crate::RuleOperand;
    let held = |input: u16| operands.get(usize::from(input));
    if let ObjectPredicate::All(members) | ObjectPredicate::Any(members) = predicate {
        return !members.is_empty()
            && members
                .iter()
                .all(|member| related_predicate_is_supported(member, operands));
    }
    if let ObjectPredicate::Not(member) = predicate {
        return related_predicate_is_supported(member, operands);
    }
    if let ObjectPredicate::ControlledBy(input)
    | ObjectPredicate::ControlledByOpponentOf(input)
    | ObjectPredicate::OwnedBy(input)
    | ObjectPredicate::OwnedByOpponentOf(input) = predicate
    {
        return matches!(held(*input), Some(RuleOperand::You));
    }
    // A spell states how it is cast, and its permanent keeps that.
    if let ObjectPredicate::CastFrom { owner, by, .. } = predicate {
        let you = |input| matches!(held(input), Some(RuleOperand::You));
        return by.is_none_or(you)
            && match owner {
                CastZoneOwner::Any | CastZoneOwner::Caster => true,
                CastZoneOwner::Player(input) => you(*input),
            };
    }
    // "Of the chosen type" reads the choice that the rule's source holds.
    if let ObjectPredicate::SameObject(input)
    | ObjectPredicate::ChosenBySource { source: input, .. } = predicate
    {
        return matches!(held(*input), Some(RuleOperand::Source));
    }
    if let ObjectPredicate::CompareInput { input, .. } = predicate {
        return matches!(
            held(*input),
            Some(
                RuleOperand::SourcePower
                    | RuleOperand::SourceToughness
                    | RuleOperand::HostPower
                    | RuleOperand::HostToughness
                    | RuleOperand::Counted { .. }
            )
        );
    }
    if let ObjectPredicate::Subtype(input) = predicate {
        return matches!(held(*input), Some(RuleOperand::Word(_)));
    }
    // What is attached to a permanent is public. A rule reads abilities after
    // layer 6 (rule 613.11).
    if matches!(
        predicate,
        ObjectPredicate::State(
            ObjectStateFact::Enchanted | ObjectStateFact::Equipped | ObjectStateFact::NoAbilities
        )
    ) {
        return true;
    }
    if matches!(
        predicate,
        ObjectPredicate::Tapped
            | ObjectPredicate::HasCounter
            | ObjectPredicate::CounterCount { .. }
    ) {
        return true;
    }
    blocker_predicate_is_supported(predicate)
}

/// The operand of one input of a predicate that a resolution created.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MatchingOperand {
    Subtype(String),
    /// The player, object or number at this position of the captured values.
    Captured(usize),
}

/// Whether a predicate that a resolution created can test each permanent
/// while the rule lasts. It reads the current facts of the permanent, the
/// captured players, objects and numbers, and subtype words.
#[must_use]
pub fn matching_predicate_is_supported(predicate: &ObjectPredicate) -> bool {
    match predicate {
        ObjectPredicate::All(members) | ObjectPredicate::Any(members) => {
            !members.is_empty() && members.iter().all(matching_predicate_is_supported)
        }
        ObjectPredicate::Not(member) => matching_predicate_is_supported(member),
        ObjectPredicate::ControlledBy(_)
        | ObjectPredicate::ControlledByOpponentOf(_)
        | ObjectPredicate::ControlledByMonarch
        | ObjectPredicate::OwnedBy(_)
        | ObjectPredicate::OwnedByOpponentOf(_)
        | ObjectPredicate::SameObject(_)
        | ObjectPredicate::CompareInput { .. }
        | ObjectPredicate::ParityInput { .. }
        | ObjectPredicate::Tapped
        | ObjectPredicate::Attacking
        | ObjectPredicate::Blocking
        | ObjectPredicate::HasCounter
        | ObjectPredicate::CounterCount { .. }
        // Rule 201.2: the permanent has this name among its current names.
        | ObjectPredicate::CardName(_) => true,
        ObjectPredicate::State(fact) => matches!(
            fact,
            ObjectStateFact::PowerBelowToughness | ObjectStateFact::PowerEqualsToughness
        ),
        ObjectPredicate::CardTypes(_)
        | ObjectPredicate::Subtype(_)
        | ObjectPredicate::Colors(_)
        | ObjectPredicate::Colorless
        | ObjectPredicate::Token
        | ObjectPredicate::Supertype(_)
        | ObjectPredicate::Keyword(_)
        | ObjectPredicate::Compare { .. }
        | ObjectPredicate::Modified
        | ObjectPredicate::ChosenBySource { .. }
        | ObjectPredicate::HasColorInput(_)
        | ObjectPredicate::CardProperty(_)
        | ObjectPredicate::HasCardNameInput(_)
        | ObjectPredicate::HasCardTypeInput(_)
        | ObjectPredicate::AttachedTo(_)
        | ObjectPredicate::KeywordFamily(_)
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
        | ObjectPredicate::TargetsPermanent(_)
        | ObjectPredicate::TargetsPlayer(_)
        | ObjectPredicate::OnStack(_)
        | ObjectPredicate::AbilityOf(_)
        | ObjectPredicate::CastFrom { .. }
        | ObjectPredicate::DamagedThisTurnBy(_)
        | ObjectPredicate::ConvokedSource(_)
        | ObjectPredicate::DamagedPlayerThisTurn(_)
        | ObjectPredicate::NonManaActivatedAbility
        | ObjectPredicate::HasBasicLandType
        | ObjectPredicate::BlockRelation { .. }
        | ObjectPredicate::Shares { .. }
        | ObjectPredicate::CountsAsNamed(_) => blocker_predicate_is_supported(predicate),
    }
}

/// The operands of one prohibition.
struct Prohibition {
    act: ProhibitedAct,
    predicate: Option<ObjectPredicate>,
    words: Vec<String>,
}

/// `None` is a program without this operation. An error is a malformed
/// program with it.
fn prohibition(program: &Program) -> Option<Result<Prohibition, StaticRestrictionError>> {
    let [
        constants @ ..,
        Operation::EmitProhibition {
            act,
            predicate,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    if !crate::static_cost_filtered::source_bound(program, constants.len(), inputs) {
        return Some(Err(StaticRestrictionError));
    }
    let words = constants
        .iter()
        .zip(inputs)
        .map(|(constant, input)| {
            if let Operation::ConstSubtype { out, value } = constant
                && out == input
                && out.value_type == ValueType::Subtype
                && !value.is_empty()
            {
                Some(value.clone())
            } else {
                None
            }
        })
        .collect::<Option<Vec<_>>>();
    Some(
        words
            .map(|words| Prohibition {
                act: *act,
                predicate: predicate.clone(),
                words,
            })
            .ok_or(StaticRestrictionError),
    )
}

/// The contribution of a prohibition about the object that receives it.
pub(crate) fn of_recipient(program: &Program) -> Option<crate::StaticOperation> {
    if program.kind != vizier_rules::ProgramKind::ContinuousContribution
        || !program.captures.is_empty()
        || !program.parameters.is_empty()
        || !program.required_capabilities.is_empty()
    {
        return None;
    }
    let [
        Operation::EmitProhibition {
            act,
            predicate: None,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    (act.is_of_recipient() && inputs.is_empty()).then_some(crate::StaticOperation::Prohibited(*act))
}

/// The static prohibition that a program states.
pub(crate) fn restriction(
    program: &Program,
) -> Option<Result<StaticRestriction, StaticRestrictionError>> {
    let value = match prohibition(program)? {
        Ok(value) => value,
        Err(error) => return Some(Err(error)),
    };
    let supported = match value.act {
        ProhibitedAct::BlockAffected
        | ProhibitedAct::Block
        | ProhibitedAct::BlockByAffected
        | ProhibitedAct::DragsAttackers
        | ProhibitedAct::AttackNeedsCompanion
        | ProhibitedAct::BlockNeedsCompanion
        | ProhibitedAct::RequireBlockBy { .. }
        | ProhibitedAct::ByPlayer(_)
        | ProhibitedAct::BeTargeted(_)
        // The count rules have their own decoder.
        | ProhibitedAct::ReplaceCount
        | ProhibitedAct::Live(..)
        | ProhibitedAct::Tax(..)
        | ProhibitedAct::KeptFromColoredSpells { .. } => false,
        ProhibitedAct::AttachOnlyTo => value
            .predicate
            .as_ref()
            .is_some_and(blocker_predicate_is_supported),
        ProhibitedAct::EntersUntapped
        | ProhibitedAct::EntersUntappedUnderOpponent
        | ProhibitedAct::EntersUntappedUnderController
        | ProhibitedAct::EntersTapped
        | ProhibitedAct::EntersTappedUnderOpponent
        | ProhibitedAct::EntersTappedUnderController
        | ProhibitedAct::EntersUncastExiled
        | ProhibitedAct::EnterBattlefieldFrom(_) => value
            .predicate
            .as_ref()
            .map_or(value.words.is_empty(), entry_predicate_is_supported),
        ProhibitedAct::CountsAsNamed => {
            matches!(value.predicate, Some(ObjectPredicate::CardName(_))) && value.words.is_empty()
        }
        ProhibitedAct::UntapStep => value
            .predicate
            .as_ref()
            .map_or(value.words.is_empty(), untap_predicate_is_supported),
        ProhibitedAct::CastSpell(_)
        | ProhibitedAct::CastAnotherSpell(_)
        | ProhibitedAct::PlayLand(_) => value
            .predicate
            .as_ref()
            .map_or(value.words.is_empty(), played_card_predicate_is_supported),
        ProhibitedAct::CounterSpell(_)
        | ProhibitedAct::CastSpellOutsideSorceryTiming(_)
        | ProhibitedAct::CastSpellOutsideOwnTurn(_)
        | ProhibitedAct::Activate(_, Some(_)) => value.predicate.as_ref().map_or(
            value.words.is_empty(),
            crate::spell_cost_predicate_is_supported,
        ),
        ProhibitedAct::SpendAsAny(scope, _) => value.predicate.as_ref().map_or(
            value.words.is_empty(),
            if scope.abilities {
                crate::activation_source_predicate_is_supported
            } else {
                crate::spell_cost_predicate_is_supported
            },
        ),
        ProhibitedAct::SacrificeForSpell(_)
        | ProhibitedAct::SacrificeForAbility(_)
        | ProhibitedAct::LiftActivationLimit(..) => value.predicate.as_ref().map_or(
            value.words.is_empty(),
            crate::activation_source_predicate_is_supported,
        ),
        ProhibitedAct::GainLife(_)
        | ProhibitedAct::LoseLife(_)
        | ProhibitedAct::ChangeLife(_)
        | ProhibitedAct::LoseGame(_)
        | ProhibitedAct::WinGame(_)
        | ProhibitedAct::Activate(_, None)
        | ProhibitedAct::Crew
        | ProhibitedAct::LegendRule
        | ProhibitedAct::DamageRemoval
        | ProhibitedAct::IgnoredHexproof
        | ProhibitedAct::EvasionOfRecipient(_)
        | ProhibitedAct::EvasionAgainstRecipient(_)
        | ProhibitedAct::UntapInOtherSteps
        | ProhibitedAct::Change(_)
        | ProhibitedAct::PaysWithToughness(_)
        | ProhibitedAct::RequireTwoBlockers
        | ProhibitedAct::AttackedAtMost(_)
        | ProhibitedAct::DeclaredAtMost(_)
        | ProhibitedAct::MayExert
        | ProhibitedAct::DemandsAttack { .. }
        | ProhibitedAct::TargetedInGraveyards
        | ProhibitedAct::DamageUnpreventable { .. }
        | ProhibitedAct::ReceiveCounters(_)
        | ProhibitedAct::KeepsCounters(_)
        | ProhibitedAct::GetCounters(_)
        | ProhibitedAct::GetPoisonCounters(_)
        | ProhibitedAct::Draw(_)
        | ProhibitedAct::SearchLibraries(_)
        | ProhibitedAct::MadeToSacrifice(_)
        | ProhibitedAct::MadeToDiscard(_)
        | ProhibitedAct::PayLifeForSpell(_)
        | ProhibitedAct::PayLifeForAbility(_)
        | ProhibitedAct::PayLifeForNonManaAbility(_) => {
            value.predicate.is_none() && value.words.is_empty()
        }
        ProhibitedAct::HaveKeyword(keyword) => {
            value.predicate.is_none()
                && value.words.is_empty()
                && crate::GrantedKeyword::from_runtime_tag(i64::from(keyword)).is_some()
        }
    };
    Some(if supported {
        Ok(StaticRestriction::Prohibition {
            act: value.act,
            predicate: value.predicate,
            words: value.words,
        })
    } else {
        Err(StaticRestrictionError)
    })
}

/// The atoms of a card that a player casts or plays: those of its
/// characteristics, and the zone that it leaves (rules 101.2 and 601.2a).
/// The zone belongs to the caster or to any player.
#[must_use]
pub fn played_card_predicate_is_supported(predicate: &ObjectPredicate) -> bool {
    if let ObjectPredicate::All(members) | ObjectPredicate::Any(members) = predicate {
        return crate::spell_cost_predicate_is_supported(predicate)
            || !members.is_empty() && members.iter().all(played_card_predicate_is_supported);
    }
    if let ObjectPredicate::Not(member) = predicate {
        return played_card_predicate_is_supported(member);
    }
    if let ObjectPredicate::CastFrom { owner, by, .. } = predicate {
        return by.is_none() && matches!(owner, CastZoneOwner::Any | CastZoneOwner::Caster);
    }
    crate::spell_cost_predicate_is_supported(predicate)
}

/// The atoms that the engine can ask of a permanent in an untap step: the
/// atoms of a blocker, its counters, and what the source of the rule chose
/// as it entered (rules 502.3 and 607.2d).
#[must_use]
pub fn untap_predicate_is_supported(predicate: &ObjectPredicate) -> bool {
    if matches!(
        predicate,
        ObjectPredicate::HasCounter
            | ObjectPredicate::CounterCount { .. }
            | ObjectPredicate::ChosenBySource { .. }
            | ObjectPredicate::NonManaActivatedAbility
            | ObjectPredicate::HasBasicLandType
    ) {
        return true;
    }
    if let ObjectPredicate::All(members) | ObjectPredicate::Any(members) = predicate {
        return !members.is_empty() && members.iter().all(untap_predicate_is_supported);
    }
    if let ObjectPredicate::Not(member) = predicate {
        return untap_predicate_is_supported(member);
    }
    blocker_predicate_is_supported(predicate)
}

/// The atoms that the engine can ask of a permanent before it enters. It
/// reads the permanent as it would exist on the battlefield (rule 614.12), so
/// each characteristic is there, and "another" compares it with the source of
/// the rule. The controller is the act's, not the predicate's.
#[must_use]
pub fn entry_predicate_is_supported(predicate: &ObjectPredicate) -> bool {
    if let ObjectPredicate::All(members) | ObjectPredicate::Any(members) = predicate {
        return !members.is_empty() && members.iter().all(entry_predicate_is_supported);
    }
    if let ObjectPredicate::Not(member) = predicate {
        return entry_predicate_is_supported(member);
    }
    matches!(
        predicate,
        ObjectPredicate::SameObject(_)
            | ObjectPredicate::State(ObjectStateFact::FaceDown)
            // The parity of the mana value that the source chose.
            | ObjectPredicate::ChosenBySource {
                kind: EntryValueKind::Parity,
                ..
            }
    ) || blocker_predicate_is_supported(predicate)
}

/// The block prohibition that a captured contribution states.
pub(crate) fn captured_block(
    program: &Program,
) -> Result<Option<StaticOperation>, StaticProgramError> {
    let Some(value) = prohibition(program) else {
        return Ok(None);
    };
    let Ok(Prohibition {
        act: ProhibitedAct::BlockAffected,
        predicate: Some(blockers),
        words,
    }) = value
    else {
        return Ok(None);
    };
    let [target_capture] = program.captures.as_slice() else {
        return Err(StaticProgramError);
    };
    if program.kind != ProgramKind::ContinuousContribution
        || !program.parameters.is_empty()
        || !super::static_program::valid_object_capture(*target_capture)
        || !blocker_predicate_is_supported(&blockers)
    {
        return Err(StaticProgramError);
    }
    Ok(Some(StaticOperation::CantBeBlockedByObjects {
        target_capture: target_capture.tag,
        blockers,
        words,
    }))
}

/// The blockers of a restriction between two described sets of creatures.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchingBlockers {
    pub members: ObjectPredicate,
    pub operands: Vec<MatchingOperand>,
}

/// The rule on the permanents that a predicate describes: "can't block", or
/// a live rule. The first capture is the controller of the effect, which
/// names the creation; the others are the values that the predicate names.
pub(crate) fn captured_matching_rule(
    program: &Program,
) -> Result<Option<StaticOperation>, StaticProgramError> {
    let [statements @ .., Operation::Return] = program.operations.as_slice() else {
        return Ok(None);
    };
    // "Creatures that match can't be blocked by creatures that match" is two
    // statements: the attackers, then the blockers. "Can't attack permanents
    // that match" has the same form: the attackers, then the attacked.
    let (statements, blockers) = if let [
        rest @ ..,
        Operation::EmitProhibition {
            act:
                ProhibitedAct::Live(
                    LiveRule::CantBeBlockedByDescribed | LiveRule::CantAttackDescribed,
                    LiveWindow::Lasting,
                ),
            ..
        },
        Operation::EmitProhibition {
            act: ProhibitedAct::Block,
            predicate: Some(blockers),
            inputs,
        },
    ] = statements
    {
        (&statements[..=rest.len()], Some((blockers, inputs)))
    } else {
        (statements, None)
    };
    let [
        constants @ ..,
        Operation::EmitProhibition {
            act:
                act @ (ProhibitedAct::Block
                | ProhibitedAct::Live(..)
                | ProhibitedAct::Tax(..)
                | ProhibitedAct::KeptFromColoredSpells { .. }),
            predicate: Some(members),
            inputs,
        },
    ] = statements
    else {
        return Ok(None);
    };
    let pairwise = matches!(
        act,
        ProhibitedAct::Live(
            LiveRule::CantBeBlockedByDescribed | LiveRule::CantAttackDescribed,
            _
        )
    );
    if pairwise != blockers.is_some() {
        return Err(StaticProgramError);
    }
    let blocker_inputs = blockers.map_or(&[] as &[_], |(_, inputs)| inputs.as_slice());
    let Some(creation) = program.captures.first() else {
        return Err(StaticProgramError);
    };
    if program.kind != ProgramKind::ContinuousContribution
        || !program.parameters.is_empty()
        || constants.len() != inputs.len() + blocker_inputs.len()
        || !program.captures.iter().all(|capture| {
            capture.kind == CaptureKind::ChosenValue
                && matches!(
                    capture.value_type,
                    ValueType::Target | ValueType::Object | ValueType::Int | ValueType::Subtype
                )
        })
        || !matching_predicate_is_supported(members)
        || !blockers.is_none_or(|(blockers, _)| matching_predicate_is_supported(blockers))
    {
        return Err(StaticProgramError);
    }
    let mut operands = constants
        .iter()
        .zip(inputs.iter().chain(blocker_inputs))
        .map(|(constant, input)| {
            if let Operation::ConstSubtype { out, value } = constant
                && out == input
                && out.value_type == ValueType::Subtype
                && !value.is_empty()
            {
                Some(MatchingOperand::Subtype(value.clone()))
            } else if let Operation::LoadCapture { out, capture_tag } = constant
                && out == input
            {
                program
                    .captures
                    .iter()
                    .position(|capture| {
                        capture.tag == *capture_tag && capture.value_type == out.value_type
                    })
                    .map(MatchingOperand::Captured)
            } else {
                None
            }
        })
        .collect::<Option<Vec<_>>>()
        .ok_or(StaticProgramError)?;
    let blocker_operands = operands.split_off(inputs.len());
    let blockers = blockers.map(|(members, _)| MatchingBlockers {
        members: members.clone(),
        operands: blocker_operands,
    });
    Ok(Some(StaticOperation::RuleMatching {
        creation_capture: creation.tag,
        value_captures: program.captures.iter().map(|capture| capture.tag).collect(),
        act: *act,
        members: members.clone(),
        operands,
        blockers,
    }))
}
