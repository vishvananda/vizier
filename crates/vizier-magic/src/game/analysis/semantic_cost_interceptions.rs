//! Cost queries keep the typed interception/query operands and exact occurrences.
//! Shared readers decide whether a retained source or target is still applicable.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::SemanticEffectState;
use crate::state::EffectKind;
use vizier_rules::ProposalKind;

pub(super) fn admits(effect: &SemanticEffectState) -> bool {
    if !super::current_duration(&effect.duration) {
        return false;
    }
    match &effect.kind {
        EffectKind::Replacement(replacement) => {
            // Replacement readers compare exact occurrences or require Live
            // proposal targets. Reflection reads the recorded controller. A
            // retained capture never implies the current physical successor.
            let proposal = match replacement.priority {
                crate::state::DAMAGE_PREVENTION_REPLACEMENT_CLASS => ProposalKind::Damage,
                crate::state::REGENERATION_REPLACEMENT_CLASS
                | crate::state::DESTRUCTION_REMOVE_DAMAGE_CLASS
                | crate::state::DIES_EXILE_REPLACEMENT_CLASS
                | crate::state::LEAVES_BATTLEFIELD_EXILE_CLASS => ProposalKind::ZoneMove,
                crate::state::UNTAP_STEP_RESTRICTION_CLASS => ProposalKind::TapState,
                crate::state::OUTSIDE_GAME_DRAW_REPLACEMENT_CLASS
                | crate::state::LIBRARY_SELECTION_DRAW_REPLACEMENT_CLASS
                | crate::state::NEXT_DRAW_BODY_CLASS => ProposalKind::Draw,
                _ => return false,
            };
            replacement.proposal_kind == proposal
                && replacement
                    .remaining
                    .is_none_or(|remaining| remaining.get() > 0)
                && crate::state::interception_captures_match(&effect.kind, &effect.captured)
        }
        EffectKind::Prevention(prevention) => {
            // The registered readers compare captured occurrences exactly.
            // A retained damage source stays LastKnown; a departed recipient
            // fails the reader's Live match rather than following its successor.
            prevention.proposal_kind == ProposalKind::Damage
                && prevention.shield.get() > 0
                && crate::state::interception_captures_match(&effect.kind, &effect.captured)
        }
        EffectKind::Query(query) => {
            // Subject readers require Live or compare retained history; an
            // inapplicable retained subject stays inert in the shared reader.
            query.predicate.is_none()
                && query.priority == 0
                && crate::game::effect_capture_layout::query_captures_match(query, &effect.captured)
        }
        EffectKind::Continuous(_) | EffectKind::DelayedTrigger(_) | EffectKind::Scheduled(_) => {
            false
        }
    }
}
