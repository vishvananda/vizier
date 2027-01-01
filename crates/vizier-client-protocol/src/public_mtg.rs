#![forbid(clippy::wildcard_enum_match_arm)]
use std::collections::BTreeSet;

#[path = "public_mtg_presentation.rs"]
mod presentation;
use presentation::validate_presentation;

use crate::frame::{FrameError, FrameErrorKind};
use crate::vizier::{core::v1 as core, mtg::v2 as mtg, protocol::v1 as protocol};

/// Public MTG command, decision and projection meaning.
///
/// Version 116 retains whether a creature participated as an attacker this combat.
pub const MTG_SCHEMA_VERSION: u32 = 165;
/// Existing public scalar encoding for a Boolean false, not a printed name.
pub const BOOLEAN_FALSE_CARD_NAME: u32 = u32::MAX - 1;
/// Existing public scalar encoding for a Boolean true, not a printed name.
pub const BOOLEAN_TRUE_CARD_NAME: u32 = u32::MAX;
const MAXIMUM_ITEMS: usize = 4_096;
// A library search can display every card in the supported playtest deck.
// The server frame byte limit still applies to the complete snapshot.
const MAXIMUM_CARD_LIST_ITEMS: usize = 65_536;
const MAXIMUM_TEXT_BYTES: usize = 4_096;

#[path = "public_mtg_attack_defenders.rs"]
mod attack_defenders;
#[path = "public_mtg_helpers.rs"]
mod helpers;
#[path = "public_mtg_object_group.rs"]
mod object_group;
#[path = "public_mtg_payment.rs"]
mod payment;
pub(crate) use payment::validate_payment_answer;
use payment::{validate_payment_request, validate_triggered_mana};
#[path = "public_mtg_proliferate.rs"]
mod proliferate;
#[path = "public_mtg_venture.rs"]
mod venture;
pub(crate) use proliferate::validate_answer as validate_proliferate_answer;
pub(crate) use venture::validate_answer as validate_venture_answer;

use object_group::validate_object_group_request;

use helpers::{
    bounded, bounded_card_list, enum_value, hash, invalid, known_handle, optional_text, player,
    positive_u32, positive_u64, required, target_key, text, unique_handles, view_handle,
};

pub(crate) fn validate_command(value: &mtg::MagicCommand) -> Result<(), FrameError> {
    use mtg::magic_command::Kind;
    match required(value.kind.as_ref(), "command.kind")? {
        Kind::PlayLand(value) | Kind::PlayBackFace(value) | Kind::CastSpell(value) => {
            view_handle(value.object.as_ref(), "command.object").map(drop)
        }
        Kind::ActivateManaAbility(value) => {
            view_handle(value.source.as_ref(), "command.mana.source")?;
            if let Some(kind) = value.mana_kind {
                enum_value::<mtg::ManaKind>(kind, "command.mana.kind")?;
            }
            validate_triggered_mana(value.triggered_mana.as_ref())?;
            Ok(())
        }
        Kind::ActivateAbility(value) => {
            view_handle(value.source.as_ref(), "command.ability.source").map(drop)
        }
        Kind::PassPriority(_)
        | Kind::KeepOpeningHand(_)
        | Kind::Mulligan(_)
        | Kind::Concede(_)
        | Kind::ChooseStartingPlayer(_) => Ok(()),
        Kind::DeclareAttackers(value) => {
            bounded(value.attackers.len(), "command.attackers")?;
            unique_handles(&value.attackers, "command.attackers")?;
            attack_defenders::choices(&value.attacker_defenders, &value.attackers)?;
            player(value.defender.as_ref(), "command.defender").map(drop)
        }
        Kind::DeclareBlockers(value) => {
            bounded(value.blocks.len(), "command.blocks")?;
            let mut blockers = BTreeSet::new();
            for block in &value.blocks {
                let blocker = view_handle(block.blocker.as_ref(), "command.blocker")?;
                view_handle(block.attacker.as_ref(), "command.attacker")?;
                if !blockers.insert(blocker) {
                    return invalid(FrameErrorKind::DuplicateKey, "command.blocker");
                }
            }
            Ok(())
        }
        Kind::AssignCombatDamage(value) => validate_combat_damage(&value.assignments),
        Kind::TakeAction(value) => validate_offered_action(value),
    }
}

pub(crate) fn validate_target_answer(
    value: &mtg::TargetSelectionDecision,
) -> Result<(), FrameError> {
    positive_u64(
        required(value.decision.as_ref(), "decision.id")?.value,
        "decision.id",
    )?;
    positive_u64(value.decision_revision, "decision.revision")?;
    bounded(value.groups.len(), "decision.groups")?;
    if value.groups.is_empty() {
        return invalid(FrameErrorKind::EmptyCollection, "decision.groups");
    }
    let mut groups = BTreeSet::new();
    for group in &value.groups {
        let id = positive_u32(
            required(group.group_id.as_ref(), "decision.group.id")?.value,
            "decision.group.id",
        )?;
        if !groups.insert(id) {
            return invalid(FrameErrorKind::DuplicateKey, "decision.group.id");
        }
        bounded(group.targets.len(), "decision.group.targets")?;
        bounded(group.divisions.len(), "decision.group.divisions")?;
        if !group.divisions.is_empty() && group.divisions.len() != group.targets.len() {
            return invalid(FrameErrorKind::InvalidShape, "decision.group.divisions");
        }
        for target in &group.targets {
            validate_target(target)?;
        }
    }
    Ok(())
}

pub(crate) fn validate_variable_answer(
    value: &mtg::VariableSelectionDecision,
) -> Result<(), FrameError> {
    positive_u64(
        required(value.decision.as_ref(), "variables.decision")?.value,
        "variables.decision",
    )?;
    positive_u64(value.decision_revision, "variables.revision")?;
    bounded(value.variables.len(), "variables.selections")?;
    if value.variables.is_empty() {
        return invalid(FrameErrorKind::EmptyCollection, "variables.selections");
    }
    validate_variable_selections(&value.variables, "variables.selection")
}

pub(crate) fn validate_mode_answer(value: &mtg::ModeSelectionDecision) -> Result<(), FrameError> {
    positive_u64(
        required(value.decision.as_ref(), "modes.decision")?.value,
        "modes.decision",
    )?;
    positive_u64(value.decision_revision, "modes.revision")?;
    bounded(value.modes.len(), "modes.selections")?;
    if value.modes.is_empty() || value.modes.contains(&0) {
        return invalid(FrameErrorKind::EmptyCollection, "modes.selections");
    }
    Ok(())
}

pub(crate) fn validate_basic_land_type_answer(
    value: &mtg::BasicLandTypeSelectionDecision,
) -> Result<(), FrameError> {
    positive_u64(
        required(value.decision.as_ref(), "basic_land_type.decision")?.value,
        "basic_land_type.decision",
    )?;
    positive_u64(value.decision_revision, "basic_land_type.revision")?;
    match enum_value::<mtg::BasicLandType>(value.land_type, "basic_land_type.land_type")? {
        mtg::BasicLandType::Plains
        | mtg::BasicLandType::Island
        | mtg::BasicLandType::Swamp
        | mtg::BasicLandType::Mountain
        | mtg::BasicLandType::Forest => Ok(()),
        mtg::BasicLandType::Unspecified => {
            invalid(FrameErrorKind::InvalidShape, "basic_land_type.land_type")
        }
    }
}

pub(crate) fn validate_text_word_substitution_answer(
    value: &mtg::TextWordSubstitutionDecision,
) -> Result<(), FrameError> {
    positive_u64(
        required(value.decision.as_ref(), "text_word.decision")?.value,
        "text_word.decision",
    )?;
    positive_u64(value.decision_revision, "text_word.revision")?;
    let substitution = required(value.substitution.as_ref(), "text_word.substitution")?;
    match required(substitution.kind.as_ref(), "text_word.substitution.kind")? {
        mtg::text_word_substitution::Kind::BasicLandType(value) => {
            validate_basic_land_type(value.from, "text_word.from")?;
            validate_basic_land_type(value.to, "text_word.to")?;
            if value.from == value.to {
                return invalid(FrameErrorKind::InvalidShape, "text_word.substitution");
            }
            Ok(())
        }
        mtg::text_word_substitution::Kind::Color(value) => {
            validate_color(value.from, "text_word.from")?;
            validate_color(value.to, "text_word.to")?;
            if value.from == value.to {
                return invalid(FrameErrorKind::InvalidShape, "text_word.substitution");
            }
            Ok(())
        }
    }
}

pub(crate) fn validate_damage_interception_answer(
    value: &mtg::DamageInterceptionSelectionDecision,
) -> Result<(), FrameError> {
    positive_u64(
        required(value.decision.as_ref(), "damage_interception.decision")?.value,
        "damage_interception.decision",
    )?;
    positive_u64(value.decision_revision, "damage_interception.revision")?;
    positive_u32(value.option_id, "damage_interception.option_id").map(drop)
}

pub(crate) fn validate_replacement_answer(
    value: &mtg::ReplacementSelectionDecision,
) -> Result<(), FrameError> {
    positive_u64(
        required(value.decision.as_ref(), "replacement.decision")?.value,
        "replacement.decision",
    )?;
    positive_u64(value.decision_revision, "replacement.revision").map(drop)
}

pub(crate) fn validate_object_group_answer(
    value: &mtg::ObjectGroupSelectionDecision,
) -> Result<(), FrameError> {
    positive_u64(
        required(value.decision.as_ref(), "object_group.decision")?.value,
        "object_group.decision",
    )?;
    positive_u64(value.decision_revision, "object_group.revision")?;
    bounded(value.objects.len(), "object_group.objects")?;
    unique_handles(&value.objects, "object_group.objects")
}

pub(crate) fn validate_component_answer(
    value: &mtg::ComponentSelectionDecision,
) -> Result<(), FrameError> {
    positive_u64(
        required(value.decision.as_ref(), "component_answer.decision")?.value,
        "component_answer.decision",
    )?;
    positive_u64(value.decision_revision, "component_answer.revision")?;
    required(value.component.as_ref(), "component_answer.component").map(drop)
}

pub(crate) fn validate_discard_placement_answer(
    value: &mtg::DiscardPlacementSelectionDecision,
) -> Result<(), FrameError> {
    positive_u64(
        required(value.decision.as_ref(), "discard_placement.decision")?.value,
        "discard_placement.decision",
    )?;
    positive_u64(value.decision_revision, "discard_placement.revision")?;
    bounded(value.library_top.len(), "discard_placement.library_top")?;
    unique_handles(&value.library_top, "discard_placement.library_top")
}

pub(crate) fn validate_cancellation(value: &mtg::DecisionCancellation) -> Result<(), FrameError> {
    positive_u64(
        required(value.decision.as_ref(), "cancel.decision")?.value,
        "cancel.decision",
    )?;
    positive_u64(value.decision_revision, "cancel.revision").map(drop)
}

pub(crate) fn validate_mana_ability_answer(
    value: &mtg::ManaAbilitySelectionDecision,
) -> Result<(), FrameError> {
    positive_u64(
        required(value.decision.as_ref(), "mana_ability.decision")?.value,
        "mana_ability.decision",
    )?;
    positive_u64(value.decision_revision, "mana_ability.revision")?;
    positive_u64(
        required(value.offer_id.as_ref(), "mana_ability.offer")?.value,
        "mana_ability.offer",
    )
    .map(drop)
}

pub(crate) fn validate_snapshot(value: &mtg::MagicViewSnapshot) -> Result<(), FrameError> {
    if value.schema_version != MTG_SCHEMA_VERSION {
        return invalid(
            FrameErrorKind::UnsupportedVersion,
            "snapshot.schema_version",
        );
    }
    player(value.viewer.as_ref(), "snapshot.viewer")?;
    required(value.revision.as_ref(), "snapshot.revision")?;
    positive_u64(value.projection_epoch, "snapshot.projection_epoch")?;
    let client = required(value.client.as_ref(), "snapshot.client")?;
    validate_client_state(client, value.revision.as_ref().expect("required").value)
}

pub(crate) fn validate_typed_decision(value: &mtg::TypedDecision) -> Result<(), FrameError> {
    validate_decision_in(value, ComponentDomain::Host)
}

#[derive(Clone, Copy)]
enum ComponentDomain {
    Host,
    Recipient,
}

fn validate_decision_in(
    value: &mtg::TypedDecision,
    domain: ComponentDomain,
) -> Result<(), FrameError> {
    positive_u64(
        required(value.decision.as_ref(), "typed_decision.id")?.value,
        "typed_decision.id",
    )?;
    positive_u64(value.decision_revision, "typed_decision.revision")?;
    player(value.subject.as_ref(), "typed_decision.subject")?;
    player(value.authority.as_ref(), "typed_decision.authority")?;
    text(&value.prompt, "typed_decision.prompt")?;
    match required(value.request.as_ref(), "typed_decision.request")? {
        mtg::typed_decision::Request::TriggerOrder(request) => {
            if value.cancelable {
                return invalid(FrameErrorKind::InvalidShape, "trigger_order.cancelable");
            }
            validate_trigger_order_request(request)
        }
        mtg::typed_decision::Request::ValueChoice(request) => {
            if value.cancelable {
                return invalid(FrameErrorKind::InvalidShape, "value_choice.cancelable");
            }
            validate_value_request(request)
        }
        mtg::typed_decision::Request::Targets(value) => validate_target_request(value),
        mtg::typed_decision::Request::ManaPayment(value) => validate_payment_request(value),
        mtg::typed_decision::Request::Variables(value) => validate_variable_request(value),
        mtg::typed_decision::Request::ObjectChoice(value) => validate_object_choice_request(value),
        mtg::typed_decision::Request::Modes(value) => validate_mode_request(value),
        mtg::typed_decision::Request::TapState(value) => validate_tap_state_request(value),
        mtg::typed_decision::Request::BasicLandType(value) => {
            validate_basic_land_type_request(value)
        }
        mtg::typed_decision::Request::TextWordSubstitution(request) => {
            if value.cancelable {
                return invalid(FrameErrorKind::InvalidShape, "text_word.cancelable");
            }
            validate_text_word_request(request)
        }
        mtg::typed_decision::Request::ManaAbility(value) => validate_mana_ability_request(value),
        mtg::typed_decision::Request::DamageInterception(request) => {
            if value.cancelable {
                return invalid(
                    FrameErrorKind::InvalidShape,
                    "damage_interception.cancelable",
                );
            }
            validate_damage_interception_request(request)
        }
        mtg::typed_decision::Request::Replacement(request) => validate_replacement_request(request),
        mtg::typed_decision::Request::ObjectGroup(request) => {
            validate_object_group_request(request)
        }
        mtg::typed_decision::Request::Component(request) => match domain {
            ComponentDomain::Host => validate_component_request(request),
            ComponentDomain::Recipient => validate_recipient_component_request(request),
        },
        mtg::typed_decision::Request::Venture(request) => {
            if value.cancelable {
                return invalid(FrameErrorKind::InvalidShape, "venture.cancelable");
            }
            venture::validate(request)
        }
        mtg::typed_decision::Request::Proliferate(request) => {
            if value.cancelable {
                return invalid(FrameErrorKind::InvalidShape, "proliferate.cancelable");
            }
            proliferate::validate_request(request)
        }
        mtg::typed_decision::Request::DiscardPlacement(request) => {
            validate_discard_placement_request(request)
        }
    }
}

pub(crate) fn validate_phase_step(phase: i32, step: Option<i32>) -> Result<(), FrameError> {
    let phase = enum_value::<mtg::MagicPhase>(phase, "phase")?;
    let Some(step) = step else {
        return Ok(());
    };
    let step = enum_value::<mtg::MagicStep>(step, "step")?;
    let matches = match phase {
        mtg::MagicPhase::Beginning => matches!(
            step,
            mtg::MagicStep::Untap | mtg::MagicStep::Upkeep | mtg::MagicStep::Draw
        ),
        mtg::MagicPhase::Combat => matches!(
            step,
            mtg::MagicStep::BeginningOfCombat
                | mtg::MagicStep::DeclareAttackers
                | mtg::MagicStep::DeclareBlockers
                | mtg::MagicStep::FirstStrikeDamage
                | mtg::MagicStep::CombatDamage
                | mtg::MagicStep::EndOfCombat
        ),
        mtg::MagicPhase::Ending => matches!(step, mtg::MagicStep::End | mtg::MagicStep::Cleanup),
        mtg::MagicPhase::PrecombatMain | mtg::MagicPhase::PostcombatMain => false,
        mtg::MagicPhase::Unspecified => unreachable!("validated enum"),
    };
    if matches {
        Ok(())
    } else {
        invalid(FrameErrorKind::InvalidPhaseStep, "step")
    }
}

pub(crate) fn validate_content(value: &protocol::ContentVersion) -> Result<(), FrameError> {
    hash(value.engine_build.as_ref(), "content.engine_build")?;
    hash(value.ruleset_hash.as_ref(), "content.ruleset_hash")?;
    hash(value.cardpack_hash.as_ref(), "content.cardpack_hash")?;
    hash(
        value.format_policy_hash.as_ref(),
        "content.format_policy_hash",
    )?;
    bounded(value.extension_hashes.len(), "content.extension_hashes")?;
    let mut extensions = BTreeSet::new();
    for extension in &value.extension_hashes {
        hash(Some(extension), "content.extension_hashes")?;
        if !extensions.insert(extension.value.as_slice()) {
            return invalid(FrameErrorKind::DuplicateKey, "content.extension_hashes");
        }
    }
    enum_value::<core::rng_state::Algorithm>(value.rng_algorithm, "content.rng_algorithm")?;
    positive_u32(value.state_codec_version, "content.state_codec_version")?;
    positive_u32(value.event_codec_version, "content.event_codec_version")?;
    positive_u32(value.hash_profile, "content.hash_profile")?;
    Ok(())
}

fn validate_offered_action(value: &mtg::TakeOfferedAction) -> Result<(), FrameError> {
    positive_u64(
        required(value.offer_id.as_ref(), "command.offer_id")?.value,
        "command.offer_id",
    )?;
    bounded(value.objects.len(), "command.objects")?;
    bounded(value.blocks.len(), "command.blocks")?;
    bounded(value.damage_assignments.len(), "command.damage_assignments")?;
    unique_handles(&value.objects, "command.objects")?;
    validate_triggered_mana(value.triggered_mana.as_ref())?;
    attack_defenders::choices(&value.attacker_defenders, &value.objects)?;
    if let Some(player_id) = &value.player {
        player(Some(player_id), "command.player")?;
    }
    let mut blockers = BTreeSet::new();
    for block in &value.blocks {
        let blocker = view_handle(block.blocker.as_ref(), "command.blocker")?;
        view_handle(block.attacker.as_ref(), "command.attacker")?;
        if !blockers.insert(blocker) {
            return invalid(FrameErrorKind::DuplicateKey, "command.blocker");
        }
    }
    validate_combat_damage(&value.damage_assignments)
}

fn validate_combat_damage(values: &[mtg::CombatDamageDivision]) -> Result<(), FrameError> {
    bounded(values.len(), "combat_damage.assignments")?;
    let mut pairs = BTreeSet::new();
    for value in values {
        let source = view_handle(value.source.as_ref(), "combat_damage.source")?;
        let recipient = match required(value.recipient.as_ref(), "combat_damage.recipient")? {
            mtg::combat_damage_division::Recipient::Object(object) => {
                (0_u8, view_handle(Some(object), "combat_damage.object")?)
            }
            mtg::combat_damage_division::Recipient::Player(player_id) => (
                1_u8,
                u64::from(player(Some(player_id), "combat_damage.player")?),
            ),
        };
        if value.amount < 0 {
            return invalid(FrameErrorKind::InvalidValue, "combat_damage.amount");
        }
        if !pairs.insert((source, recipient)) {
            return invalid(FrameErrorKind::DuplicateKey, "combat_damage.recipient");
        }
    }
    Ok(())
}

pub(crate) fn validate_client_state(
    value: &mtg::MagicClientState,
    revision: u64,
) -> Result<(), FrameError> {
    validate_state_in(value, revision, ComponentDomain::Host)
}

pub(crate) fn validate_player_view_client_state(
    value: &mtg::MagicClientState,
    revision: u64,
) -> Result<(), FrameError> {
    validate_state_in(value, revision, ComponentDomain::Recipient)
}

fn validate_state_in(
    value: &mtg::MagicClientState,
    revision: u64,
    domain: ComponentDomain,
) -> Result<(), FrameError> {
    validate_turn(required(value.turn.as_ref(), "client.turn")?)?;
    let priority = required(value.priority.as_ref(), "client.priority")?;
    validate_priority(priority)?;
    required(value.projected_event.as_ref(), "client.projected_event")?;
    for (len, field) in [
        (value.zones.len(), "client.zones"),
        (value.permanent_details.len(), "client.permanent_details"),
        (value.actions.len(), "client.actions"),
        (value.players.len(), "client.players"),
        (value.battlefield.len(), "client.battlefield"),
        (value.stack.len(), "client.stack"),
    ] {
        bounded(len, field)?;
    }
    if value.players.is_empty() {
        return invalid(FrameErrorKind::EmptyCollection, "client.players");
    }
    validate_zones(&value.zones)?;
    let mut detail_handles = BTreeSet::new();
    for detail in &value.permanent_details {
        validate_permanent_detail(detail)?;
        let handle = detail.handle.as_ref().expect("validated").value;
        if !detail_handles.insert(handle) {
            return invalid(FrameErrorKind::DuplicateKey, "permanent_detail.handle");
        }
    }
    if let Some(combat) = &value.combat {
        validate_combat(combat)?;
    }
    let grant = required(priority.grant_id.as_ref(), "priority.grant_id")?.value;
    let mut offer_ids = BTreeSet::new();
    for action in &value.actions {
        validate_action(action, revision, grant)?;
        let id = action.offer_id.as_ref().expect("validated").value;
        if !offer_ids.insert(id) {
            return invalid(FrameErrorKind::DuplicateKey, "action.offer_id");
        }
    }
    if let Some(decision) = &value.decision {
        validate_decision_in(decision, domain)?;
    }
    if let Some(terminal) = &value.terminal {
        validate_terminal(terminal)?;
    }
    let mut players = BTreeSet::new();
    for visible in &value.players {
        let id = validate_player(visible)?;
        if !players.insert(id) {
            return invalid(FrameErrorKind::DuplicateKey, "player.id");
        }
    }
    let mut permanent_handles = BTreeSet::new();
    for permanent in &value.battlefield {
        validate_permanent(permanent)?;
        let handle = permanent.handle.as_ref().expect("validated").value;
        if !permanent_handles.insert(handle) {
            return invalid(FrameErrorKind::DuplicateKey, "permanent.handle");
        }
    }
    if detail_handles != permanent_handles {
        return invalid(FrameErrorKind::InvalidReference, "permanent_detail.handle");
    }
    let mut stack_handles = BTreeSet::new();
    for stack in &value.stack {
        validate_stack(stack)?;
        let handle = stack.handle.as_ref().expect("validated").value;
        if !stack_handles.insert(handle) {
            return invalid(FrameErrorKind::DuplicateKey, "stack.handle");
        }
    }
    validate_handle_references(value)?;
    Ok(())
}

fn validate_handle_references(value: &mtg::MagicClientState) -> Result<(), FrameError> {
    let defined = value
        .players
        .iter()
        .flat_map(|player| player.hand.iter())
        .chain(value.zones.iter().flat_map(|zone| zone.cards.iter()))
        .filter_map(|card| card.handle.as_ref().map(|handle| handle.value))
        .chain(
            value
                .battlefield
                .iter()
                .filter_map(|permanent| permanent.handle.as_ref().map(|handle| handle.value)),
        )
        .chain(
            value
                .stack
                .iter()
                .filter_map(|stack| stack.handle.as_ref().map(|handle| handle.value)),
        )
        .collect::<BTreeSet<_>>();
    for player in &value.players {
        if let Some(visit) = player
            .dungeon
            .as_ref()
            .and_then(|progress| progress.visit.as_ref())
            && !defined.contains(&visit.source)
        {
            return invalid(FrameErrorKind::UnknownHandle, "dungeon.source");
        }
    }
    for detail in &value.permanent_details {
        known_handle(detail.handle.as_ref(), &defined, "permanent_detail.handle")?;
        for attachment in &detail.attachments {
            known_handle(Some(attachment), &defined, "permanent_detail.attachment")?;
        }
    }
    if let Some(combat) = &value.combat {
        for attacker in &combat.attackers {
            known_handle(attacker.attacker.as_ref(), &defined, "combat.attacker")?;
            if let Some(defender) = &attacker.attack_defender {
                attack_defenders::known(defender, &defined)?;
            }
        }
        for blocker in &combat.blockers {
            known_handle(blocker.blocker.as_ref(), &defined, "combat.blocker")?;
            for attacker in &blocker.attackers {
                known_handle(Some(attacker), &defined, "combat.blocked_attacker")?;
            }
        }
    }
    for action in &value.actions {
        if let Some(preview) = &action.preview {
            bounded(preview.attack_limits.len(), "action.preview.attack_limits")?;
            for limit in &preview.attack_limits {
                if let Some(defender) = &limit.defender {
                    attack_defenders::known(defender, &defined)?;
                }
            }
            bounded(preview.attacks.len(), "action.preview.attacks")?;
            for attack in &preview.attacks {
                known_handle(
                    Some(&core::ViewHandle {
                        value: attack.attacker,
                    }),
                    &defined,
                    "action.preview.attacker",
                )?;
                bounded(attack.defender_choices.len(), "action.preview.defenders")?;
                for defender in &attack.defender_choices {
                    attack_defenders::known(defender, &defined)?;
                }
            }
        }
        if let Some(source) = &action.source {
            known_handle(Some(source), &defined, "action.source")?;
        }
        for candidate in &action.object_candidates {
            known_handle(Some(candidate), &defined, "action.object_candidate")?;
        }
    }
    for stack in &value.stack {
        if let Some(source) = &stack.source {
            known_handle(Some(source), &defined, "stack.source")?;
        }
        validate_target_references(&stack.targets, &defined, "stack.target.object")?;
        validate_variable_selections(&stack.variables, "stack.variable")?;
    }
    if let Some(decision) = &value.decision {
        match decision
            .request
            .as_ref()
            .expect("validated decision request")
        {
            mtg::typed_decision::Request::TriggerOrder(request) => {
                for candidate in &request.candidates {
                    if let Some(source) = &candidate.source {
                        known_handle(Some(source), &defined, "trigger_order.source")?;
                    }
                }
            }
            mtg::typed_decision::Request::Targets(request) => {
                for group in &request.groups {
                    validate_target_references(
                        &group.candidates,
                        &defined,
                        "decision.target.object",
                    )?;
                }
            }
            mtg::typed_decision::Request::ManaPayment(request) => {
                for source in &request.sources {
                    if source.source.is_some() {
                        known_handle(source.source.as_ref(), &defined, "payment.source.handle")?;
                    }
                }
            }
            mtg::typed_decision::Request::ManaAbility(request) => {
                for source in &request.sources {
                    known_handle(
                        source.source.as_ref(),
                        &defined,
                        "mana_ability.source.handle",
                    )?;
                }
            }
            mtg::typed_decision::Request::Venture(_)
            | mtg::typed_decision::Request::ValueChoice(_)
            | mtg::typed_decision::Request::Variables(_)
            | mtg::typed_decision::Request::Modes(_)
            | mtg::typed_decision::Request::BasicLandType(_)
            | mtg::typed_decision::Request::Component(_) => {}
            mtg::typed_decision::Request::DamageInterception(request) => {
                for option in &request.options {
                    if let Some(source) = &option.source {
                        known_handle(Some(source), &defined, "damage_interception.source")?;
                    }
                }
            }
            mtg::typed_decision::Request::ObjectChoice(request) => {
                for candidate in request.candidates.iter().chain(&request.chosen) {
                    known_handle(Some(candidate), &defined, "object_choice.candidate")?;
                }
            }
            mtg::typed_decision::Request::TapState(request) => {
                known_handle(request.target.as_ref(), &defined, "tap_state.target")?;
            }
            mtg::typed_decision::Request::Replacement(request) => {
                for option in &request.options {
                    if let Some(source) = &option.source {
                        known_handle(Some(source), &defined, "replacement.source")?;
                    }
                }
            }
            mtg::typed_decision::Request::ObjectGroup(request) => {
                for candidate in &request.candidates {
                    known_handle(Some(candidate), &defined, "object_group.candidate")?;
                }
                for selection in &request.prior_selections {
                    for object in &selection.objects {
                        known_handle(Some(object), &defined, "object_group.prior_selection")?;
                    }
                }
            }
            mtg::typed_decision::Request::Proliferate(request) => {
                for candidate in &request.permanents {
                    known_handle(Some(candidate), &defined, "proliferate.candidate")?;
                }
            }
            mtg::typed_decision::Request::DiscardPlacement(request) => {
                for card in &request.cards {
                    known_handle(Some(card), &defined, "discard_placement.card")?;
                }
            }
            mtg::typed_decision::Request::TextWordSubstitution(request) => {
                known_handle(request.target.as_ref(), &defined, "text_word.target")?;
            }
        }
    }
    Ok(())
}

fn validate_variable_request(value: &mtg::VariableSelectionRequest) -> Result<(), FrameError> {
    bounded(value.variables.len(), "variable_request.variables")?;
    if value.variables.is_empty() {
        return invalid(
            FrameErrorKind::EmptyCollection,
            "variable_request.variables",
        );
    }
    let mut variables = BTreeSet::new();
    for variable in &value.variables {
        let id = required(variable.variable.as_ref(), "variable_request.variable")?.value;
        if !variables.insert(id) {
            return invalid(FrameErrorKind::DuplicateKey, "variable_request.variable");
        }
        bounded(
            variable.allowed_values.len(),
            "variable_request.allowed_values",
        )?;
        if variable.minimum < 0
            || variable.maximum < variable.minimum
            || (!variable.allowed_values.is_empty()
                && (variable.allowed_values.first() != Some(&variable.minimum)
                    || variable.allowed_values.last() != Some(&variable.maximum)
                    || variable
                        .allowed_values
                        .windows(2)
                        .any(|pair| pair[0] >= pair[1])))
        {
            return invalid(FrameErrorKind::InvalidRange, "variable_request.range");
        }
    }
    Ok(())
}

fn validate_mode_request(value: &mtg::ModeSelectionRequest) -> Result<(), FrameError> {
    bounded(value.modes.len(), "mode_request.modes")?;
    bounded(value.labels.len(), "mode_request.labels")?;
    let modes = value.modes.iter().copied().collect::<BTreeSet<_>>();
    let labels = value
        .labels
        .iter()
        .map(|label| label.mode)
        .collect::<BTreeSet<_>>();
    // "Choose up to" and a budget let no mode be chosen (rules 700.2, 700.2i).
    if value.maximum == 0
        || (value.budget.is_none() && !value.weights.is_empty())
        || (value.budget.is_some() && value.weights.len() != value.modes.len())
        || value.weights.contains(&0)
        || value.minimum > value.maximum
        || value.maximum > 64
        || (!value.allow_repetition && value.maximum as usize > value.modes.len())
        || value.modes.is_empty()
        || modes.contains(&0)
        || modes.len() != value.modes.len()
        || labels.len() != value.labels.len()
        || (!labels.is_empty() && labels != modes)
    {
        return invalid(FrameErrorKind::InvalidShape, "mode_request");
    }
    for label in &value.labels {
        text(&label.label, "mode_request.label")?;
    }
    Ok(())
}

fn validate_object_choice_request(value: &mtg::ObjectSelectionRequest) -> Result<(), FrameError> {
    bounded_card_list(value.candidates.len(), "object_choice.candidates")?;
    if value.candidates.is_empty() {
        return invalid(FrameErrorKind::EmptyCollection, "object_choice.candidates");
    }
    bounded(value.chosen.len(), "object_choice.chosen")?;
    unique_handles(&value.candidates, "object_choice.candidates")?;
    unique_handles(&value.chosen, "object_choice.chosen")?;
    let chosen: BTreeSet<_> = value.chosen.iter().map(|handle| handle.value).collect();
    if value
        .candidates
        .iter()
        .any(|handle| chosen.contains(&handle.value))
    {
        return invalid(FrameErrorKind::InvalidShape, "object_choice.chosen");
    }
    Ok(())
}

fn validate_tap_state_request(value: &mtg::TapStateSelectionRequest) -> Result<(), FrameError> {
    view_handle(value.target.as_ref(), "tap_state.target")?;
    if value.options != [mtg::TapState::Tapped as i32, mtg::TapState::Untapped as i32] {
        return invalid(FrameErrorKind::InvalidShape, "tap_state.options");
    }
    Ok(())
}

fn validate_basic_land_type_request(
    value: &mtg::BasicLandTypeSelectionRequest,
) -> Result<(), FrameError> {
    let expected = [
        mtg::BasicLandType::Plains as i32,
        mtg::BasicLandType::Island as i32,
        mtg::BasicLandType::Swamp as i32,
        mtg::BasicLandType::Mountain as i32,
        mtg::BasicLandType::Forest as i32,
    ];
    if value.options != expected {
        return invalid(FrameErrorKind::InvalidShape, "basic_land_type.options");
    }
    Ok(())
}

fn validate_text_word_request(value: &mtg::TextWordSubstitutionRequest) -> Result<(), FrameError> {
    view_handle(value.target.as_ref(), "text_word.target")?;
    let lands = [
        mtg::BasicLandType::Plains as i32,
        mtg::BasicLandType::Island as i32,
        mtg::BasicLandType::Swamp as i32,
        mtg::BasicLandType::Mountain as i32,
        mtg::BasicLandType::Forest as i32,
    ];
    let colors = [
        mtg::Color::White as i32,
        mtg::Color::Blue as i32,
        mtg::Color::Black as i32,
        mtg::Color::Red as i32,
        mtg::Color::Green as i32,
    ];
    match enum_value::<mtg::TextWordDomain>(value.domain, "text_word.domain")? {
        mtg::TextWordDomain::BasicLandType
            if value.basic_land_type_options == lands && value.color_options.is_empty() =>
        {
            Ok(())
        }
        mtg::TextWordDomain::Color
            if value.basic_land_type_options.is_empty() && value.color_options == colors =>
        {
            Ok(())
        }
        mtg::TextWordDomain::ColorOrBasicLandType
            if value.basic_land_type_options == lands && value.color_options == colors =>
        {
            Ok(())
        }
        mtg::TextWordDomain::Unspecified
        | mtg::TextWordDomain::BasicLandType
        | mtg::TextWordDomain::Color
        | mtg::TextWordDomain::ColorOrBasicLandType => {
            invalid(FrameErrorKind::InvalidShape, "text_word.options")
        }
    }
}

fn validate_basic_land_type(value: i32, field: &'static str) -> Result<(), FrameError> {
    match enum_value::<mtg::BasicLandType>(value, field)? {
        mtg::BasicLandType::Plains
        | mtg::BasicLandType::Island
        | mtg::BasicLandType::Swamp
        | mtg::BasicLandType::Mountain
        | mtg::BasicLandType::Forest => Ok(()),
        mtg::BasicLandType::Unspecified => invalid(FrameErrorKind::InvalidShape, field),
    }
}

fn validate_color(value: i32, field: &'static str) -> Result<(), FrameError> {
    match enum_value::<mtg::Color>(value, field)? {
        mtg::Color::White
        | mtg::Color::Blue
        | mtg::Color::Black
        | mtg::Color::Red
        | mtg::Color::Green => Ok(()),
        mtg::Color::Unspecified => invalid(FrameErrorKind::InvalidShape, field),
    }
}

fn validate_damage_interception_request(
    value: &mtg::DamageInterceptionSelectionRequest,
) -> Result<(), FrameError> {
    bounded(value.options.len(), "damage_interception.options")?;
    if value.options.len() < 2 {
        return invalid(FrameErrorKind::InvalidShape, "damage_interception.options");
    }
    let mut ids = BTreeSet::new();
    for option in &value.options {
        positive_u32(option.option_id, "damage_interception.option_id")?;
        if !ids.insert(option.option_id) {
            return invalid(
                FrameErrorKind::DuplicateKey,
                "damage_interception.option_id",
            );
        }
        match enum_value::<mtg::DamageInterceptionKind>(option.kind, "damage_interception.kind")? {
            mtg::DamageInterceptionKind::Prevention
            | mtg::DamageInterceptionKind::Redirection
            | mtg::DamageInterceptionKind::Decline
            | mtg::DamageInterceptionKind::Replacement => {}
            mtg::DamageInterceptionKind::Unspecified => {
                return invalid(FrameErrorKind::InvalidShape, "damage_interception.kind");
            }
        }
        if option.source.is_some() {
            view_handle(option.source.as_ref(), "damage_interception.source")?;
        }
        if let Some(basis) = option.basis {
            match enum_value::<mtg::DamageInterceptionBasis>(basis, "damage_interception.basis")? {
                mtg::DamageInterceptionBasis::CreatedEffect
                | mtg::DamageInterceptionBasis::StaticAbility
                | mtg::DamageInterceptionBasis::CounterBacked => {}
                mtg::DamageInterceptionBasis::Unspecified => {
                    return invalid(FrameErrorKind::InvalidShape, "damage_interception.basis");
                }
            }
        }
    }
    Ok(())
}

fn validate_replacement_request(
    value: &mtg::ReplacementSelectionRequest,
) -> Result<(), FrameError> {
    bounded(value.options.len(), "replacement.options")?;
    let creature = mtg::ReplacementChoiceKind::TokenCopyCreature as i32;
    if value.options.iter().any(|option| option.kind == creature)
        && value.options.iter().any(|option| option.kind != creature)
    {
        return invalid(FrameErrorKind::InvalidShape, "replacement.token_copy");
    }
    if value.options.is_empty() {
        return invalid(FrameErrorKind::EmptyCollection, "replacement.options");
    }
    let mut ids = BTreeSet::new();
    for option in &value.options {
        positive_u32(option.option_id, "replacement.option_id")?;
        if !ids.insert(option.option_id) {
            return invalid(FrameErrorKind::DuplicateKey, "replacement.option_id");
        }
        let kind = enum_value::<mtg::ReplacementChoiceKind>(option.kind, "replacement.kind")?;
        if option.source_definition.is_some()
            && !matches!(
                kind,
                mtg::ReplacementChoiceKind::Regeneration
                    | mtg::ReplacementChoiceKind::DestructionRemoveDamage
            )
        {
            return invalid(
                FrameErrorKind::InvalidShape,
                "replacement.source_definition",
            );
        }
        match kind {
            mtg::ReplacementChoiceKind::SkipDraw | mtg::ReplacementChoiceKind::SkipTurn => {}
            mtg::ReplacementChoiceKind::DeathExile
            | mtg::ReplacementChoiceKind::DeathReturnToHand
            | mtg::ReplacementChoiceKind::DeathToLibrary => {
                if value.options.len() < 2 {
                    return invalid(FrameErrorKind::InvalidShape, "replacement.death");
                }
            }
            mtg::ReplacementChoiceKind::CopyAttachedTokens
            | mtg::ReplacementChoiceKind::MayCopyCreatureTokens
            | mtg::ReplacementChoiceKind::TokenCopyCreature => {
                if option.source.is_none() {
                    return invalid(FrameErrorKind::InvalidShape, "replacement.token_copy");
                }
            }
            mtg::ReplacementChoiceKind::LifeGainWithDraw
            | mtg::ReplacementChoiceKind::LifeGainAsLoss
            | mtg::ReplacementChoiceKind::LifeGainPrevented
            | mtg::ReplacementChoiceKind::CountMultiplied
            | mtg::ReplacementChoiceKind::CountIncreased
            | mtg::ReplacementChoiceKind::CountHalved
            | mtg::ReplacementChoiceKind::CountOfTokens => {
                if option.source.is_none() || value.options.len() < 2 {
                    return invalid(FrameErrorKind::InvalidShape, "replacement.life_gain");
                }
            }
            mtg::ReplacementChoiceKind::Regeneration
            | mtg::ReplacementChoiceKind::DestructionRemoveDamage => {
                if value.options.len() < 2 {
                    return invalid(FrameErrorKind::InvalidShape, "replacement.destruction");
                }
            }
            mtg::ReplacementChoiceKind::UmbraArmor
            | mtg::ReplacementChoiceKind::AuraIndestructible
            | mtg::ReplacementChoiceKind::ShieldCounter => {
                if option.source.is_none() || value.options.len() < 2 {
                    return invalid(FrameErrorKind::InvalidShape, "replacement.destruction");
                }
            }
            mtg::ReplacementChoiceKind::Unspecified => {
                return invalid(FrameErrorKind::InvalidShape, "replacement.kind");
            }
        }
        if option.source.is_some() {
            view_handle(option.source.as_ref(), "replacement.source")?;
        }
    }
    Ok(())
}

pub(crate) fn validate_trigger_order_answer(
    value: &mtg::TriggerOrderDecision,
) -> Result<(), FrameError> {
    positive_u64(
        required(value.decision.as_ref(), "trigger_order.decision")?.value,
        "trigger_order.decision",
    )?;
    positive_u64(value.decision_revision, "trigger_order.revision")?;
    bounded(value.order.len(), "trigger_order.order")?;
    if value.order.len() < 2
        || value.order.contains(&0)
        || value.order.iter().collect::<BTreeSet<_>>().len() != value.order.len()
    {
        return invalid(FrameErrorKind::InvalidShape, "trigger_order.order");
    }
    Ok(())
}

fn validate_trigger_order_request(value: &mtg::TriggerOrderRequest) -> Result<(), FrameError> {
    bounded(value.candidates.len(), "trigger_order.candidates")?;
    if value.candidates.len() < 2 {
        return invalid(FrameErrorKind::InvalidShape, "trigger_order.candidates");
    }
    for (index, candidate) in value.candidates.iter().enumerate() {
        if usize::try_from(candidate.option_id).ok() != Some(index + 1) {
            return invalid(FrameErrorKind::InvalidShape, "trigger_order.option_id");
        }
        // Inherent triggers have no source or printed ability definition.
        if candidate.source.is_some() {
            view_handle(candidate.source.as_ref(), "trigger_order.source")?;
            required(candidate.ability.as_ref(), "trigger_order.ability")?;
        }
        validate_rules_text(&candidate.rules_text, "trigger_order.rules_text")?;
    }
    Ok(())
}

fn validate_discard_placement_request(
    value: &mtg::DiscardPlacementSelectionRequest,
) -> Result<(), FrameError> {
    bounded(value.cards.len(), "discard_placement.cards")?;
    if value.cards.is_empty() {
        return invalid(FrameErrorKind::EmptyCollection, "discard_placement.cards");
    }
    unique_handles(&value.cards, "discard_placement.cards")
}

fn validate_variable_selections(
    values: &[mtg::VariableSelection],
    field: &'static str,
) -> Result<(), FrameError> {
    bounded(values.len(), field)?;
    let mut variables = BTreeSet::new();
    for selection in values {
        let id = required(selection.variable.as_ref(), field)?.value;
        if !variables.insert(id) {
            return invalid(FrameErrorKind::DuplicateKey, field);
        }
        if selection.value < 0 {
            return invalid(FrameErrorKind::InvalidAmount, field);
        }
    }
    Ok(())
}

fn validate_target_references(
    values: &[mtg::ViewerTarget],
    defined: &BTreeSet<u64>,
    field: &'static str,
) -> Result<(), FrameError> {
    for target in values {
        if let Some(mtg::viewer_target::Kind::Object(handle)) = &target.kind {
            known_handle(Some(handle), defined, field)?;
        }
    }
    Ok(())
}

fn validate_turn(value: &mtg::VisibleTurn) -> Result<(), FrameError> {
    positive_u64(
        required(value.turn_id.as_ref(), "turn.id")?.value,
        "turn.id",
    )?;
    positive_u64(value.ordinal, "turn.ordinal")?;
    positive_u64(value.step_ordinal, "turn.step_ordinal")?;
    if let Some(active) = &value.active_player {
        player(Some(active), "turn.active_player")?;
    }
    bounded(value.upcoming_players.len(), "turn.upcoming_players")?;
    for upcoming in &value.upcoming_players {
        player(Some(upcoming), "turn.upcoming_players")?;
    }
    validate_phase_step(value.phase, value.step)
}

fn validate_priority(value: &mtg::VisiblePriorityContext) -> Result<(), FrameError> {
    let grant = required(value.grant_id.as_ref(), "priority.grant_id")?.value;
    enum_value::<mtg::PriorityGrantCause>(value.cause, "priority.cause")?;
    match (grant, value.holder.as_ref()) {
        (0, None) => Ok(()),
        (0, Some(_)) => invalid(FrameErrorKind::InvalidShape, "priority.holder"),
        (_, Some(holder)) => player(Some(holder), "priority.holder").map(drop),
        (_, None) => invalid(FrameErrorKind::MissingField, "priority.holder"),
    }
}

fn validate_zones(values: &[mtg::VisibleZone]) -> Result<(), FrameError> {
    let mut zones = BTreeSet::new();
    for zone in values {
        let kind = enum_value::<mtg::VisibleZoneKind>(zone.kind, "zone.kind")?;
        let owner = zone
            .owner
            .as_ref()
            .map(|owner| player(Some(owner), "zone.owner"))
            .transpose()?;
        let player_zone = matches!(
            kind,
            mtg::VisibleZoneKind::Library
                | mtg::VisibleZoneKind::Hand
                | mtg::VisibleZoneKind::Graveyard
        );
        if player_zone != owner.is_some() {
            return invalid(FrameErrorKind::InvalidShape, "zone.owner");
        }
        if !zones.insert((zone.kind, owner)) {
            return invalid(FrameErrorKind::DuplicateKey, "zone");
        }
        bounded_card_list(zone.cards.len(), "zone.cards")?;
        if zone.cards.len() > zone.count as usize {
            return invalid(FrameErrorKind::InvalidCount, "zone.count");
        }
        for card in &zone.cards {
            validate_card(card)?;
        }
    }
    Ok(())
}

fn validate_card(value: &mtg::VisibleCard) -> Result<(), FrameError> {
    view_handle(value.handle.as_ref(), "card.handle")?;
    required(value.definition.as_ref(), "card.definition")?;
    player(value.owner.as_ref(), "card.owner")?;
    validate_presentation(
        value.printing_id.as_deref(),
        value.finish_id.as_deref(),
        "card.presentation",
    )?;
    Ok(())
}

fn validate_permanent_detail(value: &mtg::VisiblePermanentDetail) -> Result<(), FrameError> {
    view_handle(value.handle.as_ref(), "permanent_detail.handle")?;
    bounded(value.counters.len(), "permanent_detail.counters")?;
    bounded(value.attachments.len(), "permanent_detail.attachments")?;
    if value
        .protection_color_bits
        .is_some_and(|bits| bits & !0b1_1111 != 0)
    {
        return invalid(
            FrameErrorKind::InvalidShape,
            "permanent_detail.protection_color_bits",
        );
    }
    validate_rules_text(&value.rules_text, "permanent_detail.rules_text")?;
    let mut counters = BTreeSet::new();
    for counter in &value.counters {
        let kind = positive_u32(
            required(counter.kind.as_ref(), "counter.kind")?.value,
            "counter.kind",
        )?;
        if counter.amount == 0 || !counters.insert(kind) {
            return invalid(FrameErrorKind::InvalidCounter, "counter");
        }
    }
    unique_handles(&value.attachments, "permanent_detail.attachments")?;
    Ok(())
}

fn validate_rules_text(
    blocks: &[mtg::VisibleRulesTextBlock],
    field: &'static str,
) -> Result<(), FrameError> {
    bounded(blocks.len(), field)?;
    for block in blocks {
        bounded(block.tokens.len(), "rules_text_block.tokens")?;
        enum_value::<mtg::VisibleRulesTextProvenance>(
            block.provenance,
            "rules_text_block.provenance",
        )?;
        // Ability definition IDs are dense, zero-based catalog indexes. The
        // protobuf scalar already constrains the value to their full wire
        // domain; the card pack supplies the eventual bounds check.
        if block.tokens.is_empty() {
            return invalid(FrameErrorKind::EmptyCollection, "rules_text_block.tokens");
        }
        for token in &block.tokens {
            enum_value::<mtg::VisibleRulesTextTokenKind>(token.kind, "rules_text_token.kind")?;
            text(&token.text, "rules_text_token.text")?;
        }
    }
    Ok(())
}

fn validate_combat(value: &mtg::VisibleCombat) -> Result<(), FrameError> {
    positive_u64(
        required(value.combat_id.as_ref(), "combat.id")?.value,
        "combat.id",
    )?;
    enum_value::<mtg::VisibleCombatStage>(value.stage, "combat.stage")?;
    bounded(value.defenders.len(), "combat.defenders")?;
    bounded(value.attackers.len(), "combat.attackers")?;
    bounded(value.blockers.len(), "combat.blockers")?;
    let mut defenders = BTreeSet::new();
    for defender in &value.defenders {
        let id = player(Some(defender), "combat.defender")?;
        if !defenders.insert(id) {
            return invalid(FrameErrorKind::DuplicateKey, "combat.defender");
        }
    }
    let mut attackers = BTreeSet::new();
    for attacker in &value.attackers {
        let handle = view_handle(attacker.attacker.as_ref(), "combat.attacker")?;
        let defender = player(attacker.defender.as_ref(), "combat.defender")?;
        if let Some(target) = &attacker.attack_defender {
            attack_defenders::validate(target)?;
        }
        if !defenders.contains(&defender) || !attackers.insert(handle) {
            return invalid(FrameErrorKind::InvalidCombat, "combat.attacker");
        }
    }
    let mut blockers = BTreeSet::new();
    for blocker in &value.blockers {
        let handle = view_handle(blocker.blocker.as_ref(), "combat.blocker")?;
        if !blockers.insert(handle) {
            return invalid(FrameErrorKind::DuplicateKey, "combat.blocker");
        }
        // CR 509.1g: a blocker stays blocking after every creature it blocked
        // leaves combat, so its attacker list may be empty until combat ends.
        bounded(blocker.attackers.len(), "combat.blocked_attackers")?;
        for attacker in &blocker.attackers {
            if !attackers.contains(&view_handle(Some(attacker), "combat.blocked_attacker")?) {
                return invalid(FrameErrorKind::InvalidReference, "combat.blocked_attacker");
            }
        }
    }
    Ok(())
}

fn validate_action(value: &mtg::ActionOffer, revision: u64, grant: u64) -> Result<(), FrameError> {
    positive_u64(
        required(value.offer_id.as_ref(), "action.offer_id")?.value,
        "action.offer_id",
    )?;
    enum_value::<mtg::VisibleActionKind>(value.kind, "action.kind")?;
    // Action identity is typed. PlayerView labels are rendered client-side.
    optional_text(&value.label, "action.label")?;
    bounded(value.object_candidates.len(), "action.object_candidates")?;
    bounded(value.player_candidates.len(), "action.player_candidates")?;
    if let Some(source) = &value.source {
        view_handle(Some(source), "action.source")?;
    }
    if let Some(kind) = value.mana_kind {
        enum_value::<mtg::ManaKind>(kind, "action.mana_kind")?;
    }
    unique_handles(&value.object_candidates, "action.object_candidates")?;
    validate_damage_defaults(value)?;
    bounded(
        value.auto_payment_sources.len(),
        "action.auto_payment_sources",
    )?;
    unique_handles(&value.auto_payment_sources, "action.auto_payment_sources")?;
    let mut players = BTreeSet::new();
    for candidate in &value.player_candidates {
        let id = player(Some(candidate), "action.player_candidate")?;
        if !players.insert(id) {
            return invalid(FrameErrorKind::DuplicateKey, "action.player_candidate");
        }
    }
    if required(value.priority_grant_id.as_ref(), "action.priority_grant")?.value != grant {
        return invalid(FrameErrorKind::StaleCursor, "action.priority_grant");
    }
    if required(value.expiry_revision.as_ref(), "action.expiry_revision")?.value != revision {
        return invalid(FrameErrorKind::StaleCursor, "action.expiry_revision");
    }
    Ok(())
}

fn validate_damage_defaults(value: &mtg::ActionOffer) -> Result<(), FrameError> {
    bounded(value.damage_defaults.len(), "action.damage_defaults")?;
    if !value.damage_defaults.is_empty()
        && value.kind != mtg::VisibleActionKind::AssignCombatDamage as i32
    {
        return invalid(FrameErrorKind::InvalidShape, "action.damage_defaults");
    }
    let mut recipients = BTreeSet::new();
    for default in &value.damage_defaults {
        if default.amount < 0 {
            return invalid(FrameErrorKind::InvalidValue, "damage_default.amount");
        }
        let target = required(default.recipient.as_ref(), "damage_default.recipient")?;
        validate_target(target)?;
        let key = match target.kind.as_ref().expect("validated target") {
            mtg::viewer_target::Kind::Object(object)
                if value.object_candidates.contains(object) =>
            {
                (0, object.value)
            }
            mtg::viewer_target::Kind::Player(player)
                if value.player_candidates.contains(player) =>
            {
                (1, u64::from(player.value))
            }
            mtg::viewer_target::Kind::Object(_)
            | mtg::viewer_target::Kind::Player(_)
            | mtg::viewer_target::Kind::Team(_) => {
                return invalid(FrameErrorKind::InvalidReference, "damage_default.recipient");
            }
        };
        if !recipients.insert(key) {
            return invalid(FrameErrorKind::DuplicateKey, "damage_default.recipient");
        }
    }
    Ok(())
}

fn validate_target_request(value: &mtg::TargetSelectionRequest) -> Result<(), FrameError> {
    bounded(value.groups.len(), "target_request.groups")?;
    if value.groups.is_empty() {
        return invalid(FrameErrorKind::EmptyCollection, "target_request.groups");
    }
    let mut groups = BTreeSet::new();
    let mut occurrences = BTreeSet::new();
    for group in &value.groups {
        let id = positive_u32(
            required(group.group_id.as_ref(), "target_group.id")?.value,
            "target_group.id",
        )?;
        let occurrence = positive_u64(
            required(group.occurrence_id.as_ref(), "target_group.occurrence")?.value,
            "target_group.occurrence",
        )?;
        if !groups.insert(id) || !occurrences.insert(occurrence) {
            return invalid(FrameErrorKind::DuplicateKey, "target_group");
        }
        if group.minimum > group.maximum {
            return invalid(FrameErrorKind::InvalidRange, "target_group.minimum");
        }
        bounded(group.candidates.len(), "target_group.candidates")?;
        if !group.allow_repeated && group.maximum as usize > group.candidates.len() {
            return invalid(FrameErrorKind::InvalidRange, "target_group.maximum");
        }
        if group.minimum > 0 && group.candidates.is_empty() {
            return invalid(FrameErrorKind::EmptyCollection, "target_group.candidates");
        }
        text(&group.prompt, "target_group.prompt")?;
        let mut candidates = BTreeSet::new();
        for target in &group.candidates {
            validate_target(target)?;
            if !candidates.insert(target_key(target)?) {
                return invalid(FrameErrorKind::DuplicateKey, "target_group.candidates");
            }
        }
    }
    Ok(())
}

fn validate_mana_ability_request(
    value: &mtg::ManaAbilitySelectionRequest,
) -> Result<(), FrameError> {
    bounded(value.sources.len(), "mana_ability.sources")?;
    if value.sources.is_empty() {
        return invalid(FrameErrorKind::EmptyCollection, "mana_ability.sources");
    }
    let mut offers = BTreeSet::new();
    for source in &value.sources {
        let id = positive_u64(
            required(source.offer_id.as_ref(), "mana_ability.offer_id")?.value,
            "mana_ability.offer_id",
        )?;
        if !offers.insert(id) {
            return invalid(FrameErrorKind::DuplicateKey, "mana_ability.offer_id");
        }
        view_handle(source.source.as_ref(), "mana_ability.source")?;
        text(&source.ability, "mana_ability.ability")?;
        text(&source.output, "mana_ability.output")?;
        optional_text(&source.restriction, "mana_ability.restriction")?;
        optional_text(&source.cost, "mana_ability.cost")?;
        if let Some(kind) = source.mana_kind {
            enum_value::<mtg::ManaKind>(kind, "mana_ability.mana_kind")?;
        }
    }
    Ok(())
}

fn validate_terminal(value: &mtg::VisibleTerminal) -> Result<(), FrameError> {
    bounded(value.winners.len(), "terminal.winners")?;
    let reason = enum_value::<mtg::MagicEndReason>(value.reason, "terminal.reason")?;
    let mut winners = BTreeSet::new();
    for winner in &value.winners {
        let id = player(Some(winner), "terminal.winner")?;
        if !winners.insert(id) {
            return invalid(FrameErrorKind::DuplicateKey, "terminal.winner");
        }
    }
    match (reason, value.rule_tag.as_ref()) {
        (mtg::MagicEndReason::Rule, Some(tag)) => {
            positive_u32(tag.value, "terminal.rule_tag")?;
        }
        (mtg::MagicEndReason::Rule, None) => {
            return invalid(FrameErrorKind::MissingField, "terminal.rule_tag");
        }
        (_, Some(_)) => return invalid(FrameErrorKind::InvalidShape, "terminal.rule_tag"),
        (_, None) => {}
    }
    Ok(())
}

fn validate_player(value: &mtg::VisiblePlayer) -> Result<u32, FrameError> {
    let id = player(value.player.as_ref(), "player.id")?;
    if let Some(progress) = &value.dungeon {
        venture::validate_progress(progress)?;
    }
    bounded(value.hand.len(), "player.hand")?;
    bounded(value.graveyard_definitions.len(), "player.graveyard")?;
    if value.hand.len() > value.hand_size as usize {
        return invalid(FrameErrorKind::InvalidCount, "player.hand_size");
    }
    for card in &value.hand {
        validate_card(card)?;
    }
    let mana = required(value.mana.as_ref(), "player.mana")?;
    if [
        mana.white,
        mana.blue,
        mana.black,
        mana.red,
        mana.green,
        mana.colorless,
    ]
    .into_iter()
    .any(|amount| amount < 0)
    {
        return invalid(FrameErrorKind::InvalidAmount, "player.mana");
    }
    Ok(id)
}

fn validate_permanent(value: &mtg::VisiblePermanent) -> Result<(), FrameError> {
    view_handle(value.handle.as_ref(), "permanent.handle")?;
    let definition_count =
        u8::from(value.definition.is_some()) + u8::from(value.token_definition.is_some());
    if definition_count > 1 || (definition_count == 0 && !value.face_down) {
        return invalid(FrameErrorKind::InvalidPermanent, "permanent.definition");
    }
    player(value.controller.as_ref(), "permanent.controller")?;
    player(value.owner.as_ref(), "permanent.owner")?;
    if value.damage < 0 || value.power.is_some() != value.toughness.is_some() {
        return invalid(FrameErrorKind::InvalidPermanent, "permanent");
    }
    validate_colors(&value.colors, "permanent.colors")?;
    validate_presentation(
        value.printing_id.as_deref(),
        value.finish_id.as_deref(),
        "permanent.presentation",
    )?;
    Ok(())
}

fn validate_stack(value: &mtg::VisibleStackObject) -> Result<(), FrameError> {
    view_handle(value.handle.as_ref(), "stack.handle")?;
    player(value.controller.as_ref(), "stack.controller")?;
    player(value.owner.as_ref(), "stack.owner")?;
    if let Some(kind) = value.object_kind {
        enum_value::<mtg::StackObjectKind>(kind, "stack.object_kind")?;
    }
    if value.source.is_some() {
        view_handle(value.source.as_ref(), "stack.source")?;
    }
    if (value.source.is_some() || value.source_definition.is_some())
        && !matches!(
            value
                .object_kind
                .and_then(|kind| mtg::StackObjectKind::try_from(kind).ok()),
            Some(
                mtg::StackObjectKind::StackObjectActivatedAbility
                    | mtg::StackObjectKind::StackObjectTriggeredAbility
                    | mtg::StackObjectKind::StackObjectReflexiveTriggeredAbility
            )
        )
    {
        return invalid(FrameErrorKind::InvalidShape, "stack.source");
    }
    bounded(value.targets.len(), "stack.targets")?;
    validate_rules_text(&value.rules_text, "stack.rules_text")?;
    validate_colors(&value.colors, "stack.colors")?;
    validate_presentation(
        value.printing_id.as_deref(),
        value.finish_id.as_deref(),
        "stack.presentation",
    )?;
    for target in &value.targets {
        validate_target(target)?;
    }
    Ok(())
}

include!("public_mtg_target_validation.rs");
