//! A casting branch is a spell with exactly its two announced shapes.
use crate::{AbilityDefinition, AbilityKind, ModeChoiceDefinition};

pub(super) fn invalid(ability: &AbilityDefinition, choice: &ModeChoiceDefinition) -> bool {
    choice.branch.is_some()
        && (ability.kind != AbilityKind::Spell
            || ability.chooses_modes_on_resolution()
            || !bounds(choice)
            || choice.allow_repetition
            || choice.commander_both
            || choice.unchosen.is_some()
            || !choice.spree_costs.is_empty()
            || choice.awaken.is_some()
            || choice.cleave.is_some()
            || choice.overload.is_some()
            || choice.entwine.is_some()
            || choice.escalate.is_some())
}

/// The bounds and the number of modes that each casting fact states.
fn bounds(choice: &ModeChoiceDefinition) -> bool {
    let (minimum, maximum, modes) = (
        choice.minimum,
        usize::from(choice.maximum),
        choice.modes.len(),
    );
    match choice.branch {
        None => true,
        Some(crate::CastingBranch::TeamworkBoth) => (minimum, maximum, modes) == (1, 2, 2),
        Some(crate::CastingBranch::KickerModes) => minimum == 0 && maximum == modes && modes >= 2,
        Some(
            crate::CastingBranch::Kicker
            | crate::CastingBranch::Gift
            | crate::CastingBranch::Madness
            | crate::CastingBranch::Teamwork
            | crate::CastingBranch::Bargain
            | crate::CastingBranch::AdditionalCost(_),
        ) => (minimum, maximum, modes) == (1, 1, 2),
    }
}

/// A mode drawn at random is the one mode of a triggered ability, which is
/// drawn as the ability is put on the stack (rules 700.2b and 603.3c).
pub(super) fn invalid_draw(ability: &AbilityDefinition, choice: &ModeChoiceDefinition) -> bool {
    match choice.chooser {
        crate::ModeChooser::Controller => false,
        crate::ModeChooser::Opponent => {
            ability.kind != AbilityKind::Spell
                || ability.chooses_modes_on_resolution()
                || (choice.minimum, choice.maximum) != (1, 1)
                || !plain(choice)
        }
        crate::ModeChooser::Random => {
            ability.kind != AbilityKind::Triggered
                || ability.chooses_modes_on_resolution()
                || (choice.minimum, choice.maximum) != (1, 1)
                || !plain(choice)
        }
    }
}

/// Whether the choice has no extension beyond its bounds.
fn plain(choice: &ModeChoiceDefinition) -> bool {
    !(choice.branch.is_some()
        || choice.maximum_condition.is_some()
        || choice.commander_both
        || choice.unchosen.is_some()
        || choice.allow_repetition
        || !choice.spree_costs.is_empty()
        || choice.awaken.is_some()
        || choice.cleave.is_some()
        || choice.overload.is_some()
        || choice.entwine.is_some()
        || choice.escalate.is_some())
}

/// A count condition changes the bounds of an ordinary choice of distinct
/// modes, as the choice is announced.
pub(super) fn invalid_count(ability: &AbilityDefinition, choice: &ModeChoiceDefinition) -> bool {
    choice.maximum_condition.is_some_and(|count| {
        !matches!(ability.kind, AbilityKind::Spell | AbilityKind::Triggered)
            || ability.chooses_modes_on_resolution()
            || choice.branch.is_some()
            || choice.commander_both
            || choice.unchosen.is_some()
            || choice.allow_repetition
            || !choice.spree_costs.is_empty()
            || choice.awaken.is_some()
            || choice.cleave.is_some()
            || choice.overload.is_some()
            || choice.entwine.is_some()
            || choice.escalate.is_some()
            || match count.test {
                crate::ModeCountTest::Chooser(_) | crate::ModeCountTest::SourceKicked => {
                    choice.minimum == 0
                        || count.minimum < choice.minimum
                        || count.minimum > choice.maximum
                        || count.otherwise < choice.minimum
                        || count.otherwise >= choice.maximum
                }
                crate::ModeCountTest::PaidTimes(limit) => {
                    limit == 0
                        || choice.minimum != 0
                        || count.minimum != 0
                        || count.otherwise != 0
                        || ability.kind != AbilityKind::Triggered
                        || ability
                            .link
                            .is_none_or(|link| link.role != crate::REFLEXIVE_LINK_ROLE)
                        || ability.trigger.as_ref().is_none_or(|trigger| {
                            trigger.event != crate::TriggerEventKind::Reflexive
                                || !trigger.captures.is_empty()
                        })
                }
                crate::ModeCountTest::Value { .. } => {
                    choice.minimum != 0 || count.minimum != 0 || count.otherwise != 0
                }
            }
    })
}
