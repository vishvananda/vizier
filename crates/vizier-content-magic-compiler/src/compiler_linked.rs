//! Bookkeeping for the companion abilities one printed ability compiles into.

use super::{CardCoverage, CompiledAbility, Diagnostic, Ruleset, UnsupportedReason};

/// The printed ability a linked companion was compiled for.
#[derive(Debug, Clone, Copy)]
pub(super) struct LinkedOrigin {
    pub(super) face: usize,
    pub(super) ability: usize,
}

/// Whether this printed ability returns a group from death history and arms
/// the loss-of-control sacrifice as its own pair.
pub(super) fn returns_damage_history_arrivals_watching_control(spec: &crate::AbilitySpec) -> bool {
    matches!(spec.effects.as_slice(), [effect]
        if crate::compiler_object_set_move::is_damage_death_control_loss_move(effect))
}

/// Records a linked companion ability, or the diagnostic that prevented it.
pub(super) fn record_linked_ability(
    linked: Result<CompiledAbility, String>,
    origin: LinkedOrigin,
    abilities: &mut Vec<CompiledAbility>,
    coverage: &mut CardCoverage,
) {
    match linked {
        Ok(linked) => {
            coverage.syntax_forms.insert(linked.syntax_form.clone());
            coverage
                .required_capabilities
                .extend(linked.program.required_capabilities.iter().copied());
            abilities.push(linked);
        }
        Err(detail) => coverage.diagnostics.push(Diagnostic {
            reason: UnsupportedReason::InvalidIr,
            face: Some(origin.face),
            ability: Some(origin.ability),
            source_start: 0,
            source_end: 0,
            detail,
        }),
    }
}

/// Records the loss-of-control sacrifice a returned card's mover arms: as the
/// printed ability's own pair when it returns the card itself, or as the
/// follow-up of the scheduled payload that does.
pub(super) fn record_control_loss_sacrifices(
    origin: LinkedOrigin,
    source: &str,
    printed_role: Option<crate::AbilityLinkRole>,
    scheduled: Option<&crate::compiler_schedule::ScheduledLink>,
    ruleset: &Ruleset,
    abilities: &mut Vec<CompiledAbility>,
    coverage: &mut CardCoverage,
) {
    let printed = printed_role.map(|role| {
        crate::compiler_schedule::control_loss_sacrifice_ability(
            origin.face,
            origin.ability,
            source.to_owned(),
            role,
            ruleset,
        )
    });
    let followup = scheduled.and_then(|scheduled| {
        crate::compiler_schedule::delayed_followup_action(
            origin.face,
            origin.ability,
            source.to_owned(),
            scheduled,
            ruleset,
        )
    });
    for linked in printed.into_iter().chain(followup) {
        record_linked_ability(linked, origin, abilities, coverage);
    }
}
