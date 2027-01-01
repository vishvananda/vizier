//! A casting fact selects one of the two forms of a branching spell, and the
//! form is fixed before its targets (rules 601.2b and 601.2c). Mode 1 is the
//! spell without the fact and mode 2 is the spell with it.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::{MagicEngine, in_flight::InFlightSubject};
use crate::state::{GiftPromise, ModeId, StackChoices, TeamworkPayment};
use vizier_content_magic::{CastingBranch, EntwineDefinition, ModeChoiceDefinition};

const WITHOUT: ModeId = ModeId(1);
const WITH: ModeId = ModeId(2);

fn of(engine: &MagicEngine, subject: InFlightSubject) -> Option<&CastingBranch> {
    engine
        .ability_for_subject(subject)?
        .mode_choice
        .as_ref()?
        .branch
        .as_ref()
}

/// The madness instruction, gift promise or teamwork election fixes the
/// form before the targets. Returns whether it did.
pub(super) fn elected(
    engine: &MagicEngine,
    subject: InFlightSubject,
    choices: &mut StackChoices,
) -> bool {
    let with = match of(engine, subject) {
        Some(CastingBranch::Madness) => announces_madness(engine, subject),
        Some(CastingBranch::Gift) => matches!(choices.gift, GiftPromise::Promised(_)),
        Some(CastingBranch::Teamwork) => choices.teamwork_paid.is_paid(),
        Some(
            CastingBranch::Kicker
            | CastingBranch::KickerModes
            | CastingBranch::TeamworkBoth
            | CastingBranch::Bargain
            | CastingBranch::AdditionalCost(_),
        )
        | None => return false,
    };
    choices.modes.clear();
    choices.modes.push(if with { WITH } else { WITHOUT });
    true
}

/// The caster elects a kicker or a bargain by the choice of the form, and
/// teamwork by the choice of both modes. A number of modes that only a kicked spell allows
/// elects the kicker, and one mode leaves it open until payment (rule 601.4).
pub(super) fn record_choice(
    engine: &MagicEngine,
    subject: InFlightSubject,
    choices: &mut StackChoices,
) {
    match of(engine, subject) {
        Some(CastingBranch::Kicker) => {
            choices.times_kicked = u32::from(choices.modes.as_slice() == [WITH]);
        }
        Some(CastingBranch::KickerModes) => {
            choices.times_kicked = u32::from(choices.modes.len() != 1);
        }
        Some(CastingBranch::Bargain) => {
            choices.bargained = (choices.modes.as_slice() == [WITH]).into();
        }
        // A declined election cannot be made again at payment.
        Some(CastingBranch::TeamworkBoth) => {
            choices.teamwork_paid = if choices.modes.len() == 2 {
                TeamworkPayment::Paid
            } else {
                TeamworkPayment::Declined
            };
        }
        Some(
            CastingBranch::Gift
            | CastingBranch::Teamwork
            | CastingBranch::Madness
            | CastingBranch::AdditionalCost(_),
        )
        | None => {}
    }
}

/// Whether the form of this spell is its kicker election.
pub(super) fn kicks(engine: &MagicEngine, subject: InFlightSubject) -> bool {
    matches!(of(engine, subject), Some(CastingBranch::Kicker))
}

/// Whether the form of this spell is its bargain election.
pub(super) fn bargains(engine: &MagicEngine, subject: InFlightSubject) -> bool {
    matches!(of(engine, subject), Some(CastingBranch::Bargain))
}

/// Whether the teamwork election selects the form of this spell.
pub(super) fn follows_teamwork(engine: &MagicEngine, subject: InFlightSubject) -> bool {
    matches!(of(engine, subject), Some(CastingBranch::Teamwork))
}

/// Whether the choice of a form can add a cost.
pub(super) fn has_cost(engine: &MagicEngine, subject: InFlightSubject) -> bool {
    matches!(
        of(engine, subject),
        Some(CastingBranch::Kicker | CastingBranch::Bargain | CastingBranch::AdditionalCost(_))
    )
}

fn announces_madness(engine: &MagicEngine, subject: InFlightSubject) -> bool {
    let object = subject.object();
    engine
        .owner(object)
        .and_then(|owner| super::madness::cost_id(engine, object, owner))
        .is_some()
}

/// The trusted casting instruction determines the mode even when a
/// recipient resumes an announcement made by the other player's pass.
pub(super) fn elects_its_modes(
    engine: &MagicEngine,
    subject: InFlightSubject,
    choices: &StackChoices,
) -> bool {
    match of(engine, subject) {
        Some(CastingBranch::Madness) if matches!(subject, InFlightSubject::Cast(_)) => {
            let expected = if announces_madness(engine, subject) {
                WITH
            } else {
                WITHOUT
            };
            choices.modes.as_slice() == [expected]
        }
        Some(CastingBranch::KickerModes) => choices.modes.len() == 1 || choices.times_kicked > 0,
        Some(
            CastingBranch::Kicker
            | CastingBranch::Gift
            | CastingBranch::Teamwork
            | CastingBranch::TeamworkBoth
            | CastingBranch::Bargain
            | CastingBranch::Madness
            | CastingBranch::AdditionalCost(_),
        )
        | None => true,
    }
}

/// The optional additional cost that the chosen form pays.
pub(super) fn selected_cost<'a>(
    engine: &'a MagicEngine,
    subject: InFlightSubject,
    choices: &StackChoices,
) -> Option<&'a EntwineDefinition> {
    let choice = engine.ability_for_subject(subject)?.mode_choice.as_ref()?;
    selected_mode_cost(choice, choices)
}

pub(in crate::game) fn selected_mode_cost<'a>(
    choice: &'a ModeChoiceDefinition,
    choices: &StackChoices,
) -> Option<&'a EntwineDefinition> {
    (choices.modes.as_slice() == [WITH]).then_some(())?;
    match &choice.branch {
        Some(CastingBranch::AdditionalCost(cost)) => Some(cost),
        Some(
            CastingBranch::Kicker
            | CastingBranch::Gift
            | CastingBranch::Teamwork
            | CastingBranch::Madness
            | CastingBranch::TeamworkBoth
            | CastingBranch::Bargain
            | CastingBranch::KickerModes,
        )
        | None => None,
    }
}
