//! Modal authoring hashes retain the existing tags and printed branch order.
use super::{
    CanonicalHasher, hash_effect_duration, hash_effect_spec, hash_len, hash_mana_cost,
    hash_target_spec_predicate,
};

pub(super) fn hash_choice(hash: &mut CanonicalHasher, choice: Option<&crate::ModeChoiceSpec>) {
    match choice {
        Some(choice) => {
            hash.bool(true);
            hash.u32(u32::from(choice.minimum));
            hash.u32(u32::from(choice.maximum));
            if !choice.extension.tokens.is_empty() {
                hash.bytes(b"mode-token-definitions-v1");
                hash_len(hash, choice.extension.tokens.len());
                for tokens in &choice.extension.tokens {
                    hash_len(hash, tokens.len());
                    for token in tokens {
                        super::hash_token_entry(hash, token);
                        super::hash_token_definition(hash, token);
                    }
                }
            }
            if choice.extension.choose_on_resolution {
                hash.bytes(b"choose-modes-on-resolution-v1");
            }
            if !choice.extension.object_choices.is_empty() {
                hash.bytes(b"mode-object-choices-v1");
                hash_len(hash, choice.extension.object_choices.len());
                for selection in &choice.extension.object_choices {
                    hash.bool(selection.is_some());
                    if let Some(selection) = selection {
                        super::search_selection::hash_choice(hash, selection);
                    }
                }
            }
            match choice.extension.unchosen {
                None => {}
                Some(crate::ModeHistory::ThisTurn) => hash.bytes(b"mode-unchosen-turn-v1"),
                Some(crate::ModeHistory::ThisGame) => hash.bytes(b"mode-unchosen-game-v1"),
            }
            match choice.extension.chooser {
                vizier_content_magic::ModeChooser::Controller => {}
                vizier_content_magic::ModeChooser::Random => {
                    hash.bytes(b"mode-chooser-random-v1");
                }
                vizier_content_magic::ModeChooser::Opponent => {
                    hash.bytes(b"mode-chooser-opponent-v1");
                }
            }
            if choice.extension.distinct_players {
                hash.bytes(b"mode-distinct-players-v1");
            }
            if choice.extension.commander_both {
                hash.tag(4);
            }
            if let Some(count) = &choice.extension.maximum_condition {
                hash.bytes(b"mode-count-condition-v2");
                hash.u32(u32::from(count.minimum));
                hash.u32(u32::from(count.otherwise));
                match &count.test {
                    crate::ModeCountTestSpec::Chooser(program) => {
                        hash.u32(0);
                        super::hash_programs(hash, std::slice::from_ref(program));
                    }
                    crate::ModeCountTestSpec::SourceKicked => hash.u32(1),
                    crate::ModeCountTestSpec::PaidTimes(limit) => {
                        hash.u32(3);
                        hash.u32(u32::from(*limit));
                    }
                    crate::ModeCountTestSpec::Value { program, register } => {
                        hash.u32(2);
                        hash.u32(u32::from(*register));
                        super::hash_programs(hash, std::slice::from_ref(program));
                    }
                }
            }
            if choice.extension.choose_on_resolution {
                hash.bytes(b"mode-resolution-choice-v1");
            }
            if choice.allow_repetition {
                hash.bytes(b"mode-repetition-v1");
            }
            if !choice.extension.weights.is_empty() {
                hash.bytes(b"mode-weights-v1");
                hash_len(hash, choice.extension.weights.len());
                for weight in &choice.extension.weights {
                    hash.u32(u32::from(*weight));
                }
            }
            if !choice.extension.spree_costs.is_empty() {
                hash.tag(3);
                hash_len(hash, choice.extension.spree_costs.len());
                for cost in &choice.extension.spree_costs {
                    hash_mana_cost(hash, cost);
                }
            }
            if let Some(cost) = &choice.extension.cleave {
                hash.tag(6);
                hash_mana_cost(hash, &cost.mana_cost);
                hash.bytes(cost.mechanic.as_bytes());
            }
            if let Some(cost) = &choice.extension.escalate {
                hash.tag(7);
                hash_mana_cost(hash, &cost.mana_cost);
                super::costs::hash(hash, &cost.additional_costs);
            }
            match &choice.extension.branch {
                None => {}
                Some(crate::CastingBranchSpec::Kicker) => {
                    hash.bytes(b"casting-branch-kicker-v1");
                }
                Some(crate::CastingBranchSpec::Gift) => hash.bytes(b"casting-branch-gift-v1"),
                Some(crate::CastingBranchSpec::Madness) => {
                    hash.bytes(b"casting-branch-madness-v1");
                }
                Some(crate::CastingBranchSpec::Teamwork) => {
                    hash.bytes(b"casting-branch-teamwork-v1");
                }
                Some(crate::CastingBranchSpec::TeamworkBoth) => {
                    hash.bytes(b"casting-branch-teamwork-both-v1");
                }
                Some(crate::CastingBranchSpec::KickerModes) => {
                    hash.bytes(b"casting-branch-kicker-modes-v1");
                }
                Some(crate::CastingBranchSpec::Bargain) => {
                    hash.bytes(b"casting-branch-bargain-v1");
                }
                Some(crate::CastingBranchSpec::AdditionalCost(cost)) => {
                    hash.bytes(b"casting-branch-cost-v1");
                    hash_mana_cost(hash, &cost.mana_cost);
                    super::costs::hash(hash, &cost.additional_costs);
                }
            }
            hash_len(hash, choice.modes.len());
            for mode in &choice.modes {
                hash_len(hash, mode.targets.len());
                for target in &mode.targets {
                    hash.u32(u32::from(target.minimum));
                    hash.u32(u32::from(target.maximum));
                    super::hash_target_count_binding(hash, target.count_binding);
                    hash_target_spec_predicate(hash, &target.predicate);
                    hash.bool(target.distinct);
                    hash.tag(match target.chooser {
                        crate::TargetChooser::AbilityController => 1,
                        crate::TargetChooser::AbilityControllerForEachOpponent => 3,
                        crate::TargetChooser::AbilityControllerForEachPlayer => 4,
                        crate::TargetChooser::OpponentChosenByAbilityController => 2,
                        crate::TargetChooser::EventPlayer => 5,
                        crate::TargetChooser::EventObjectController => 6,
                        crate::TargetChooser::DefendingPlayer => 7,
                        crate::TargetChooser::Random => 8,
                        crate::TargetChooser::ControllerOfFirstTarget => 9,
                    });
                }
                hash_len(hash, mode.effects.len());
                for effect in &mode.effects {
                    hash_effect_spec(hash, effect);
                }
                hash_effect_duration(hash, mode.duration.clone());
            }
        }
        None => hash.bool(false),
    }
}
