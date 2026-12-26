use vizier_core::{CanonicalHasher, Hash256};

use super::replacement;
use super::subject_hash::hash_subject;
use super::{
    InFlightAction, InFlightStage, hash_command_origin, hash_damage_affected, hash_damage_event,
    hash_damage_interception, hash_extended_choice_stage, hash_object, hash_optional_mana_kind,
    hash_optional_mana_pick, hash_target_groups, hash_variables,
};
use crate::game::DamageInterceptionKind;

#[path = "in_flight_choice_hash.rs"]
mod choice;
#[path = "in_flight_hash_fields.rs"]
mod fields;

pub(super) fn calculate_hash(action: &InFlightAction) -> Hash256 {
    let mut hash = CanonicalHasher::new(b"vizier-mtg-in-flight-action-v2");
    match &action.boundary_damage {
        None => hash.tag(0),
        Some(progress) => {
            hash.tag(1);
            hash.value(progress.as_ref());
        }
    }
    hash.u32(action.address.game.index());
    hash.value(&action.address.flow);
    hash.bytes(&action.meta.match_id.0);
    hash.u64(action.meta.command_id.0);
    hash.u64(action.meta.actor.0);
    hash.u32(action.meta.player.0);
    hash.u64(action.meta.base_revision.0);
    hash_command_origin(&mut hash, action.meta.origin);
    hash.u32(action.decision_player.0);
    hash_subject(&mut hash, action.subject);
    hash.tag(action.stage.tag());
    match &action.stage {
        InFlightStage::EntryValues(progress) => hash.value(progress.as_ref()),
        InFlightStage::TriggerOrder { candidates } => {
            hash.u64(candidates.len().try_into().expect("trigger count"));
            for candidate in candidates {
                hash.u64(candidate.0);
            }
        }
        InFlightStage::Modes {
            minimum,
            maximum,
            modes,
            gift,
        } => {
            if *gift != crate::state::GiftPromise::Unannounced {
                hash.u32(0x6749);
                hash.value(&crate::state::StackChoices {
                    gift: *gift,
                    ..crate::state::StackChoices::default()
                });
            }
            hash.u32(*minimum);
            hash.u32(*maximum);
            hash.u64(modes.len().try_into().expect("mode count"));
            for mode in modes {
                hash.u32(mode.0);
            }
        }
        InFlightStage::Variables { variables, choices } => {
            hash_variables(&mut hash, variables);
            hash.value(choices);
        }
        InFlightStage::Targets { groups, choices } => {
            hash_target_groups(&mut hash, groups);
            hash.value(choices);
        }
        InFlightStage::ValueChoice { candidates } => {
            hash.u64(candidates.len().try_into().expect("choice count"));
            for candidate in candidates {
                hash.value(candidate);
            }
        }
        InFlightStage::CoinFlipDecision {
            target,
            controller,
            stake,
        } => {
            hash.u32(target.0);
            hash.u32(controller.0);
            hash.i64(*stake);
        }
        InFlightStage::ObjectChoice { candidates, chosen } => {
            choice::hash_object_choice(&mut hash, candidates, chosen);
        }
        InFlightStage::VentureChoice { options } => {
            hash.u64(options.len() as u64);
            for option in options {
                option.hash(&mut hash);
            }
        }
        InFlightStage::ProliferateChoice { objects, players } => {
            choice::hash_choice(&mut hash, objects, players);
        }
        InFlightStage::ComponentChoice {
            source,
            candidates,
            chosen,
        } => replacement::hash_component_choice(&mut hash, *source, candidates, *chosen),
        InFlightStage::PlayerChoice {
            candidates,
            purpose,
        } => {
            hash.u64(candidates.len().try_into().expect("player candidate count"));
            for player in candidates {
                hash.u32(player.0);
            }
            purpose.hash(&mut hash);
        }
        InFlightStage::TapStateChoice {
            target,
            optional_untap,
        } => {
            hash_object(&mut hash, *target);
            if let Some(progress) = optional_untap {
                hash.tag(1);
                for objects in [
                    &progress.constrained_choices,
                    &progress.remaining,
                    &progress.kept_tapped,
                ] {
                    hash.u64(objects.len().try_into().expect("untap object count"));
                    for object in objects {
                        hash_object(&mut hash, *object);
                    }
                }
            } else {
                hash.tag(0);
            }
        }
        InFlightStage::TextWordChoice { target, domain } => {
            hash_object(&mut hash, *target);
            hash.tag(match domain {
                vizier_content_magic::TextWordDomain::BasicLandType => 1,
                vizier_content_magic::TextWordDomain::Color => 2,
                vizier_content_magic::TextWordDomain::ColorOrBasicLandType => 3,
            });
        }
        InFlightStage::ManaAbilityChoice { lands } => {
            hash.u64(lands.len().try_into().expect("land count"));
            for land in lands {
                hash_object(&mut hash, *land);
            }
        }
        InFlightStage::DamageOrder {
            proposal,
            choices,
            affected,
            options,
        } => {
            hash_damage_event(&mut hash, proposal);
            hash.u64(choices.len().try_into().expect("damage choice count"));
            for choice in choices {
                hash_damage_interception(&mut hash, *choice);
            }
            hash_damage_affected(&mut hash, *affected);
            hash.u64(options.len().try_into().expect("damage option count"));
            for option in options {
                hash.u32(option.id);
                hash_damage_interception(&mut hash, option.interception);
                hash.tag(match option.kind {
                    DamageInterceptionKind::Prevention => 1,
                    DamageInterceptionKind::Redirection => 2,
                    DamageInterceptionKind::Decline => 3,
                    DamageInterceptionKind::Replacement => 4,
                });
                if let Some(source) = option.source {
                    hash.tag(1);
                    hash_object(&mut hash, source);
                } else {
                    hash.tag(0);
                }
            }
        }
        stage @ (InFlightStage::ReplacementChoice { .. }
        | InFlightStage::ObjectGroupChoice { .. }
        | InFlightStage::DiscardPlacementChoice { .. }) => {
            hash_extended_choice_stage(&mut hash, stage, &action.rule_replacement_selections);
        }
        InFlightStage::Payment(choices) => hash.value(choices),
    }
    if let Some(progress) = &action.assist {
        super::super::payment::assist::hash(&mut hash, progress);
    }
    fields::hash_remainder(&mut hash, action);
    hash.finish()
}

fn hash_random_discard_witnesses(hash: &mut CanonicalHasher, action: &InFlightAction) {
    hash.u64(
        action
            .random_discard_witnesses
            .len()
            .try_into()
            .expect("random-discard witness count"),
    );
    for witness in &action.random_discard_witnesses {
        hash.u32(witness.player.0);
        hash.i64(witness.count);
        hash.tag(match witness.cause {
            crate::state::DiscardCause::Effect => 1,
            crate::state::DiscardCause::Cost => 2,
            crate::state::DiscardCause::TurnBased => 3,
            crate::state::DiscardCause::Cycling => 4,
        });
        hash.value(&witness.event);
    }
}

/// The special mana sources a payment chose, then the floating mana it
/// chose and the mana ability it pays for, each written only when there is
/// one, so a cursor with neither keeps the fence it always had.
fn hash_special_mana_and_floating(hash: &mut CanonicalHasher, action: &InFlightAction) {
    hash.u64(
        action
            .activated_special_mana
            .len()
            .try_into()
            .expect("special source count"),
    );
    for effect in &action.activated_special_mana {
        hash.u32(effect.slot);
        hash.u32(effect.generation);
    }
    if !action.source_mana_rewards.is_empty() {
        hash.bytes(b"source-mana-rewards");
        hash.u64(action.source_mana_rewards.len() as u64);
        for (source, accepted) in &action.source_mana_rewards {
            hash_object(hash, *source);
            hash_triggered_mana_selections(hash, accepted);
        }
    }
    if !action.spent_floating.is_empty() {
        hash.bytes(b"spent-floating");
        hash.u64(action.spent_floating.len() as u64);
        for unit in &action.spent_floating {
            hash.u32(*unit);
        }
    }
    if let Some(mana_ability) = &action.mana_ability {
        hash_mana_ability(hash, mana_ability);
    }
}

/// The mana ability a payment pays for, written only when there is one.
pub(super) fn hash_mana_ability(
    hash: &mut CanonicalHasher,
    mana_ability: &super::SuspendedManaAbility,
) {
    hash.bytes(b"mana-ability-payment");
    let activation = mana_ability.activation;
    hash_object(hash, activation.source);
    hash.u32(activation.ability_ordinal);
    hash_optional_mana_pick(hash, activation.mana_kind);
    activation.hash_cost_choices(hash);
    if let Some(index) = mana_ability.next_mana_trigger {
        hash.bytes(b"next-mana-trigger");
        hash.u32(index);
    }
    if let Some(payment) = &mana_ability.payment_resume {
        hash.bytes(b"mana-trigger-payment");
        hash.value(payment.as_ref());
    }
    match &mana_ability.triggered_mana {
        None => hash.tag(0),
        Some(accepted) => {
            hash.tag(1);
            hash_triggered_mana_selections(hash, accepted);
        }
    }
}

fn hash_triggered_mana_selections(
    hash: &mut CanonicalHasher,
    accepted: &[crate::game::TriggeredManaSelection],
) {
    hash.u64(accepted.len() as u64);
    for selection in accepted {
        hash_object(hash, selection.source);
        hash.u32(selection.ability.index());
        hash.u32(selection.amount.get());
        if let Some(kind) = selection.produced_kind {
            hash.bytes(b"triggered-mana-produced-kind");
            hash_optional_mana_kind(hash, Some(kind));
        }
    }
}
