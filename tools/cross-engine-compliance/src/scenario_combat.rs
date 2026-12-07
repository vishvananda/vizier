//! Translate ordinary combat declarations using the recipient's public offers.
use std::collections::BTreeMap;

use super::{
    ComplianceError, ComplianceErrorKind, MAX_ADVANCE, MagicCommand, MagicOutcome, ObjectSpec,
    PlayerId, Result, Scenario, ScriptVerb, VisibleActionKind, bot_id, matching_permanents,
};
use cantrip_script::parse::{ActionStep, ScriptStep, ZoneKind};
use vizier_compliance::PlayerViewSession;
use vizier_magic::{
    AttackBand, AttackerDefender, BlockAssignment, CardPack, PlayerView, SemanticCombatDeclaration,
    VisibleManaRequirementKind, VisiblePermanent,
    state::{DefenderRef, StepKind},
};

/// Recipient-visible combat facts captured when an actual payment was canceled.
#[derive(Clone, Copy)]
pub(super) struct BlockTakeback {
    combat: u64,
    declarer: PlayerId,
}

impl BlockTakeback {
    pub(super) fn pending(recipient: &PlayerView) -> Option<Self> {
        let view = recipient.view();
        let payment = view.payment.as_ref()?;
        let pending = recipient.recipient().graph().pending_payment.as_ref()?;
        (payment.cancelable
            && matches!(
                pending.combat_declaration,
                Some(SemanticCombatDeclaration::Block { .. })
            ))
        .then_some(Self {
            combat: view.combat.as_ref()?.id,
            declarer: pending.command_player,
        })
    }

    pub(super) fn caption(self, view: &vizier_magic::MagicView) -> Option<String> {
        let combat = view.combat.as_ref()?;
        (view.viewer == self.declarer
            && combat.id == self.combat
            && combat.blockers.is_empty()
            && view.payment.is_none()
            && view
                .actions
                .iter()
                .any(|offer| offer.kind == VisibleActionKind::DeclareBlockers))
        .then(|| {
            format!(
                "The blocks were taken back: their cost wasn't paid  ·  {} attacking",
                combat.attackers.len()
            )
        })
    }
}

pub(super) fn block_payment_caption(
    recipient: &PlayerView,
    pack: &CardPack,
    detail: bool,
) -> Option<String> {
    use vizier_content_magic::{StaticRestriction, decode_static_restriction};

    let view = recipient.view();
    let payment = view.payment.as_ref()?;
    let pending = recipient.recipient().graph().pending_payment.as_ref()?;
    let SemanticCombatDeclaration::Block { blocks } = pending.combat_declaration.as_ref()? else {
        return None;
    };
    let [(blocker, attacker)] = blocks.as_slice() else {
        return None;
    };
    let blocker = view
        .battlefield
        .iter()
        .find(|row| row.handle == blocker.0)?;
    let power = view
        .battlefield
        .iter()
        .find(|row| row.handle == attacker.0)?
        .power?;
    let [remaining] = payment.remaining.as_slice() else {
        return None;
    };
    if remaining.kind != VisibleManaRequirementKind::Generic
        || payment.authority != view.viewer
        || !payment.cancelable
    {
        return None;
    }
    let catalog = pack.catalog();
    let semantic_blocker = recipient
        .recipient()
        .graph()
        .battlefield
        .iter()
        .find(|row| row.handle.0 == blocker.handle)?;
    let from_blocker = semantic_blocker
        .characteristics
        .abilities
        .iter()
        .copied()
        .filter_map(|ability| catalog.ability(ability))
        .flat_map(|ability| &ability.programs.continuous)
        .filter_map(|id| catalog.program(*id))
        .filter_map(|program| decode_static_restriction(program).ok())
        .filter_map(|restriction| match restriction {
            StaticRestriction::CantBlockAttackerPowerAtLeastUnlessPaid {
                minimum_power,
                generic_cost,
            } if power >= minimum_power => Some(i64::from(generic_cost)),
            _ => None,
        })
        .try_fold(0_i64, i64::checked_add)?;
    if from_blocker == 0
        || from_blocker != remaining.amount
        || !pending.selected_sources.is_empty()
        || !pending.selected_floating.is_empty()
        || !pending.selected_special_sources.is_empty()
    {
        return None;
    }
    let name = super::permanent_name(recipient, pack, blocker)?;
    let amount = remaining.amount;
    if !detail {
        return Some(format!("Pay {{{amount}}} to block with {name}"));
    }
    let offered_land = payment
        .sources
        .iter()
        .filter_map(|source| source.source)
        .any(|handle| {
            view.battlefield.iter().any(|row| {
                row.handle == handle
                    && matches!(row.definition,
                vizier_magic::VisiblePermanentDefinition::Card(card) if pack.is_land(card))
            })
        });
    offered_land.then(|| format!(
        "{name} asks it  ·  {{{amount}}} still to pay  ·  tap a land  ·  Cancel declares blockers again"
    ))
}

pub(super) fn supports_cost_fact(key: &str) -> bool {
    cost_property(key).is_some()
}

fn cost_property(key: &str) -> Option<(bool, &str)> {
    let (cost, field) = key
        .split_once('.')
        .and_then(|(scope, rest)| (scope == "Combat").then_some(rest))
        .map(|rest| rest.split_once('.').unwrap_or((rest, "")))?;
    match (cost, field) {
        ("AttackCost", "" | "Remaining" | "Attackers" | "Attackers.Count") => Some((true, field)),
        ("BlockCost", "" | "Remaining" | "Blockers" | "Blockers.Count") => Some((false, field)),
        _ => None,
    }
}

pub(super) fn cost_fact(scenario: &mut Scenario, key: &str) -> Result<Option<String>> {
    let (attacking, field) = cost_property(key).expect("validated combat cost assertion");
    let pack = scenario.engine.card_pack().clone();
    for &viewer in scenario.seats {
        let value = scenario.read_recipient(viewer, |recipient| {
            let view = recipient.view();
            let Some((declaration, payment)) = recipient
                .recipient()
                .graph()
                .pending_payment
                .as_ref()
                .and_then(|pending| pending.combat_declaration.as_ref())
                .zip(view.payment.as_ref())
            else {
                return Ok(None);
            };
            let mut participants = match declaration {
                SemanticCombatDeclaration::Attack { attackers, .. } if attacking => {
                    attackers.clone()
                }
                SemanticCombatDeclaration::Block { blocks } if !attacking => {
                    blocks.iter().map(|&(blocker, _)| blocker).collect()
                }
                _ => return Ok(None),
            };
            if matches!(field, "" | "Remaining") {
                let amount = payment.remaining.iter().try_fold(0_i64, |amount, part| {
                    (part.kind == VisibleManaRequirementKind::Generic)
                        .then(|| amount.checked_add(part.amount))
                        .flatten()
                });
                return amount
                    .map(|amount| Some(format!("{{{amount}}}")))
                    .ok_or_else(|| {
                        ComplianceError::unsupported("combat payment lacks a generic mana quote")
                    });
            }
            participants.sort_unstable();
            participants.dedup();
            let [participant] = participants.as_slice() else {
                return Err(ComplianceError::unsupported(
                    "the combat payment does not identify which participants incur a cost",
                ));
            };
            if field.ends_with(".Count") {
                return Ok(Some("1".to_owned()));
            }
            let name = view
                .battlefield
                .iter()
                .find(|permanent| permanent.handle == participant.0)
                .and_then(|permanent| super::permanent_name(recipient, &pack, permanent))
                .ok_or_else(|| ComplianceError::fault("unknown participant in combat payment"))?;
            Ok(Some(name.into_owned()))
        })??;
        if value.is_some() {
            return Ok(value);
        }
    }
    Ok(None)
}

pub(super) fn try_declare(
    scenario: &mut Scenario,
    actor: PlayerId,
    action: &ActionStep,
    kind: VisibleActionKind,
    following: &[ScriptStep],
) -> Result<Option<usize>> {
    let Some(declaration) = declaration(scenario, actor, action, kind)? else {
        return Ok(None);
    };
    let (command, choices) = match declaration {
        Declaration::Attack {
            attackers,
            default,
            providers,
        } => {
            let (bands, choices) = attack_bands(
                scenario, actor, action.bot, &attackers, default, &providers, following,
            )?;
            (
                attack_command(scenario, actor, &attackers, default, bands)?,
                choices,
            )
        }
        Declaration::Block(blocks) => (block_command(scenario, actor, blocks)?, 0),
    };
    if kind == VisibleActionKind::DeclareAttackers {
        let following = &following[choices..];
        let fixed =
            super::objects::fixed_selections(scenario, actor, ZoneKind::Battlefield, following)?;
        let outcome = scenario
            .clients
            .submit(&mut scenario.engine, actor, command)?;
        if let (Some(selections), MagicOutcome::Committed(batch)) = (fixed, &outcome)
            && let Some(consumed) = verify_fixed_land_cost(batch, selections)?
        {
            return Ok(Some(choices + consumed));
        }
        super::choices::post_action(outcome)?;
    } else {
        scenario.commit(actor, command)?;
    }
    Ok(Some(choices))
}

pub(super) fn verify_fixed_land_cost(
    batch: &vizier_magic::MagicBatch,
    selections: super::objects::FixedSelections,
) -> Result<Option<usize>> {
    let paid = attack_land_cost(batch);
    if paid.is_empty() {
        return Ok(None);
    }
    selections.verify(paid).map(Some)
}

fn attack_land_cost(batch: &vizier_magic::MagicBatch) -> Vec<vizier_core::ObjectId> {
    use vizier_magic::state::{
        MagicEventKind, RuleTag, RulesSource, VisibilityScope, ZoneMoveReason,
    };

    batch
        .events
        .iter()
        .filter_map(|event| match &event.kind {
            MagicEventKind::ZoneChanged(zone)
                if event.visibility == VisibilityScope::Public
                    && event.provenance.source == RulesSource::Rule(RuleTag(30)) =>
            {
                Some(zone)
            }
            _ => None,
        })
        .flat_map(|zone| &zone.transitions)
        .filter(|moved| moved.reason == ZoneMoveReason::Sacrifice)
        .map(|moved| moved.old_object)
        .collect()
}

pub(super) fn attack_land_cost_caption(
    scenario: &mut Scenario,
    actor: PlayerId,
) -> Result<Option<String>> {
    let Some((defender, attacks)) = scenario.read(actor, |view| {
        let offer = view
            .actions
            .iter()
            .find(|offer| offer.kind == VisibleActionKind::DeclareAttackers)?;
        let [defender] = offer.player_candidates.as_slice() else {
            return None;
        };
        let preview = offer.preview.as_ref()?;
        let attacks = preview
            .attacks
            .iter()
            .filter_map(|attack| {
                (attack.defender == *defender).then_some((attack.attacker, *defender))
            })
            .collect::<Vec<_>>();
        (!attacks.is_empty() && attacks.len() <= 16).then_some((*defender, attacks))
    })?
    else {
        return Ok(None);
    };
    // Quote each individually legal declaration on a fork to distinguish a
    // per-attacker sacrifice from either free attacks or a mana payment.
    for &attack in &attacks {
        let command = attack_command(scenario, actor, &[attack], defender, Vec::new())?;
        let mut probe = super::choices::probe_fork(scenario)?;
        let outcome = probe.clients.submit(&mut probe.engine, actor, command)?;
        let one_land = match outcome {
            MagicOutcome::SuspendedObjectGroup(group) => {
                group.kind == vizier_magic::ObjectGroupChoiceKind::SacrificePermanents
                    && group.minimum == 1
                    && group.maximum == 1
            }
            MagicOutcome::Committed(batch) => attack_land_cost(&batch).len() == 1,
            _ => false,
        };
        if !one_land {
            return Ok(None);
        }
    }
    Ok(Some(format!(
        "{} can attack  ·  attacking Bot{}: sacrifice a land for each creature",
        attacks.len(),
        defender.0
    )))
}

fn declaration(
    scenario: &mut Scenario,
    actor: PlayerId,
    action: &ActionStep,
    kind: VisibleActionKind,
) -> Result<Option<Declaration>> {
    let pack = scenario.engine.card_pack().clone();
    scenario.read_recipient(actor, |recipient| {
        let view = recipient.view();
        let pack = &pack;
        let offer = view
            .actions
            .iter()
            .find(|offer| offer.kind == kind)
            .ok_or_else(|| ComplianceError::fault("combat offer disappeared"))?;
        let preview = offer
            .preview
            .as_ref()
            .ok_or_else(|| ComplianceError::unsupported("combat preview unavailable"))?;
        match action.verb {
            ScriptVerb::Attack => {
                let default = offer.player_candidates.first().copied().ok_or_else(|| {
                    ComplianceError::invalid("the attack declaration has no defender")
                })?;
                let mut attackers = Vec::new();
                for piece in action.positional() {
                    let (name, defender) = if let Some((name, who)) = piece.split_once('>') {
                        let defender = bot_id(who.trim())
                            .map(|bot| PlayerId(bot as u32))
                            .ok_or_else(|| {
                                ComplianceError::unsupported("attack against a permanent")
                            })?;
                        (name.trim(), defender)
                    } else {
                        (piece, default)
                    };
                    let mut eligible = objects(recipient, pack, Some(actor), name)
                        .into_iter()
                        .filter(|item| {
                            preview
                                .attacks
                                .iter()
                                .any(|option| option.attacker == item.handle)
                                && !attackers.iter().any(|&(handle, _)| handle == item.handle)
                        })
                        .peekable();
                    if eligible.peek().is_none() {
                        return Ok(None);
                    }
                    let item = eligible
                        .find(|item| {
                            preview.attacks.iter().any(|option| {
                                option.attacker == item.handle && option.defender == defender
                            })
                        })
                        .ok_or_else(|| {
                            ComplianceError::invalid(format!(
                                "defender is not offered for {name:?}"
                            ))
                        })?;
                    attackers.push((item.handle, defender));
                }
                Ok(Some(Declaration::Attack {
                    attackers,
                    default,
                    providers: offer.banding_candidates.clone(),
                }))
            }
            ScriptVerb::Block => {
                let defenders = view
                    .combat
                    .as_ref()
                    .map(|combat| combat.defenders.as_slice());
                let controller = match defenders {
                    Some([defender]) => Some(*defender),
                    Some(defenders) if defenders.contains(&actor) => Some(actor),
                    _ => None,
                };
                let mut selected = Vec::new();
                for piece in action.positional() {
                    let (blocker, attacker) = piece.split_once('>').ok_or_else(|| {
                        ComplianceError::invalid("block declaration needs Blocker > Attacker")
                    })?;
                    let blockers = objects(recipient, pack, controller, blocker.trim());
                    let attackers = attacking_objects(recipient, pack, controller, attacker.trim());
                    let pair = blockers.iter().find_map(|blocker| {
                        let option = preview.blocks.iter().find(|option| {
                            option.blocker == blocker.handle
                                && selected
                                    .iter()
                                    .filter(|(handle, _)| *handle == blocker.handle)
                                    .count()
                                    < option.capacity as usize
                        })?;
                        attackers.iter().find_map(|attacker| {
                            let pair = (blocker.handle, attacker.handle);
                            (!selected.contains(&pair)
                                && option
                                    .groups
                                    .iter()
                                    .any(|group| group.members.contains(&attacker.handle)))
                            .then_some(pair)
                        })
                    });
                    selected.push(pair.ok_or_else(|| {
                        ComplianceError::invalid(format!("block {piece:?} not offered"))
                    })?);
                }
                Ok(Some(Declaration::Block(selected)))
            }
            _ => unreachable!("validated combat declaration"),
        }
    })?
}

fn attack_command(
    scenario: &Scenario,
    actor: PlayerId,
    attackers: &[(u64, PlayerId)],
    defender: PlayerId,
    bands: Vec<AttackBand>,
) -> Result<MagicCommand> {
    Ok(MagicCommand::DeclareAttackers {
        attackers: attackers
            .iter()
            .map(|&(handle, _)| scenario.bind(actor, handle))
            .collect::<Result<Vec<_>>>()?,
        defender,
        attacker_defenders: attackers
            .iter()
            .filter(|&&(_, destination)| destination != defender)
            .map(|&(handle, destination)| {
                Ok(AttackerDefender {
                    attacker: scenario.bind(actor, handle)?,
                    defender: DefenderRef::Player(destination),
                })
            })
            .collect::<Result<Vec<_>>>()?,
        bands,
    })
}

fn block_command(
    scenario: &Scenario,
    actor: PlayerId,
    blocks: Vec<(u64, u64)>,
) -> Result<MagicCommand> {
    Ok(MagicCommand::DeclareBlockers {
        blocks: blocks
            .into_iter()
            .map(|(blocker, attacker)| {
                Ok(BlockAssignment {
                    blocker: scenario.bind(actor, blocker)?,
                    attacker: scenario.bind(actor, attacker)?,
                })
            })
            .collect::<Result<Vec<_>>>()?,
    })
}

fn attack_bands(
    scenario: &mut Scenario,
    actor: PlayerId,
    bot: i32,
    attackers: &[(u64, PlayerId)],
    default: PlayerId,
    providers: &[u64],
    following: &[ScriptStep],
) -> Result<(Vec<AttackBand>, usize)> {
    let pack = scenario.engine.card_pack().clone();
    let mut assigned = Vec::new();
    let mut bands = Vec::new();
    let mut consumed = 0;
    // Cantrip asks each unbanded provider, in declaration order, to choose
    // among the other unbanded attackers attacking the same defender.
    for &(provider, defender) in attackers {
        if !providers.contains(&provider) || assigned.contains(&provider) {
            continue;
        }
        let candidates = attackers
            .iter()
            .filter_map(|&(handle, against)| {
                (handle != provider && against == defender && !assigned.contains(&handle))
                    .then_some(handle)
            })
            .collect::<Vec<_>>();
        if candidates.is_empty() {
            continue;
        }
        loop {
            let (choice, refused) = match following.get(consumed) {
                Some(ScriptStep::Action(choice)) => (choice, false),
                Some(ScriptStep::Refused { action, .. }) => (action, true),
                _ => return Ok((bands, consumed)),
            };
            if choice.bot != bot
                || !matches!(choice.verb, ScriptVerb::Choose | ScriptVerb::Decline)
                || choice.arguments.iter().any(|arg| arg.key.is_some())
            {
                return Ok((bands, consumed));
            }
            let others = scenario.read_recipient(actor, |recipient| {
                let mut members = Vec::new();
                for name in choice.positional() {
                    let handle = objects(recipient, &pack, Some(actor), name)
                        .into_iter()
                        .map(|object| object.handle)
                        .find(|handle| candidates.contains(handle) && !members.contains(handle))?;
                    members.push(handle);
                }
                Some(members)
            })?;
            let Some(others) = others else {
                if refused {
                    return Err(ComplianceError::unsupported(format!(
                        "band refusal does not identify the offered members: {}",
                        choice.text
                    )));
                }
                return Ok((bands, consumed));
            };
            let mut handles = vec![provider];
            handles.extend(others);
            let band = if handles.len() > 1 {
                let attackers = handles
                    .iter()
                    .map(|&handle| scenario.bind(actor, handle))
                    .collect::<Result<Vec<_>>>()?;
                Some(AttackBand { attackers })
            } else {
                None
            };
            consumed += 1;
            if refused {
                let mut trial = bands.clone();
                trial.extend(band);
                let command = attack_command(scenario, actor, attackers, default, trial)?;
                prove_refusal(scenario, actor, choice, command)?;
            } else {
                if let Some(band) = band {
                    assigned.extend(handles);
                    bands.push(band);
                }
                break;
            }
        }
    }
    Ok((bands, consumed))
}

pub(super) fn refuse(scenario: &mut Scenario, actor: PlayerId, action: &ActionStep) -> Result<()> {
    let attacking = action.verb == ScriptVerb::Attack;
    let (step, kind) = if attacking {
        (
            StepKind::DeclareAttackers,
            VisibleActionKind::DeclareAttackers,
        )
    } else {
        (
            StepKind::DeclareBlockers,
            VisibleActionKind::DeclareBlockers,
        )
    };
    let bare = !action.text.contains('(');
    let start = scenario.read(actor, |view| view.turn.ordinal)?;
    for _ in 0..MAX_ADVANCE {
        let (ordinal, at_boundary, offer) = scenario.read(actor, |view| {
            let participating = if attacking {
                view.turn.active_player == Some(actor)
            } else {
                view.combat.as_ref().is_some_and(|combat| {
                    combat
                        .attackers
                        .iter()
                        .any(|attack| attack.defender == actor)
                })
            };
            (
                view.turn.ordinal,
                view.turn.step == Some(step) && participating && view.priority.holder.is_some(),
                view.actions
                    .iter()
                    .find(|offer| offer.kind == kind)
                    .cloned(),
            )
        })?;
        if ordinal > start + u64::from(cantrip_script::run::TURNS_TO_WAIT) {
            break;
        }
        if let Some(offer) = offer {
            if bare {
                let preview = offer.preview.ok_or_else(|| {
                    ComplianceError::unsupported("combat prompt lacks visible legal pairings")
                })?;
                let eligible = if attacking {
                    !preview.attacks.is_empty()
                } else {
                    preview.blocks.iter().any(|option| {
                        option
                            .groups
                            .iter()
                            .any(|group| group.members.len() >= group.requirement_count as usize)
                    })
                };
                if !eligible {
                    return Ok(());
                }
                return Err(ComplianceError::invalid(format!(
                    "declaration was offered: {}",
                    action.text
                )));
            }
            validate_refusal_names(scenario, actor, action)?;
            let command = match declaration(scenario, actor, action, kind) {
                Ok(Some(Declaration::Attack {
                    attackers, default, ..
                })) => attack_command(scenario, actor, &attackers, default, Vec::new())?,
                Ok(Some(Declaration::Block(blocks))) => block_command(scenario, actor, blocks)?,
                Ok(None) => return Ok(()),
                Err(error) if error.kind() == ComplianceErrorKind::Invalid => return Ok(()),
                Err(error) => return Err(error),
            };
            return prove_refusal(scenario, actor, action, command);
        }
        if at_boundary {
            return validate_refusal_names(scenario, actor, action);
        }
        scenario.idle()?;
    }
    Err(ComplianceError::unsupported(
        "did not observe the declaration boundary",
    ))
}

fn prove_refusal(
    scenario: &Scenario,
    actor: PlayerId,
    action: &ActionStep,
    command: MagicCommand,
) -> Result<()> {
    let mut fork = scenario.engine.clone();
    let mut clients = PlayerViewSession::new(&fork)?;
    let accepted = match clients.submit(&mut fork, actor, command) {
        Ok(MagicOutcome::Rejected(_)) => false,
        Err(error) if error.kind() == ComplianceErrorKind::RecipientRejected => false,
        Ok(MagicOutcome::SuspendedPayment(payment)) => {
            clients.read(&fork, payment.authority, |recipient| {
                super::payment::has_complete_quote(recipient, fork.card_pack())
            })??
        }
        Ok(MagicOutcome::Faulted(fault)) => {
            return Err(ComplianceError::fault(format!(
                "Vizier engine fault on combat refusal: {fault:?}"
            )));
        }
        Err(error) => return Err(error),
        Ok(_) => true,
    };
    if accepted {
        Err(ComplianceError::invalid(format!(
            "declaration was accepted: {}",
            action.text
        )))
    } else {
        Ok(())
    }
}

fn validate_refusal_names(
    scenario: &mut Scenario,
    actor: PlayerId,
    action: &ActionStep,
) -> Result<()> {
    let pack = scenario.engine.card_pack().clone();
    scenario.read_recipient(actor, |recipient| {
        for piece in action.positional() {
            let (first, second) = piece
                .split_once('>')
                .map_or((piece, None), |(a, b)| (a.trim(), Some(b.trim())));
            let controller = (action.verb == ScriptVerb::Attack).then_some(actor);
            if objects(recipient, &pack, controller, first).is_empty() {
                return Err(ComplianceError::invalid(format!(
                    "no visible combatant named {first:?}"
                )));
            }
            if let Some(second) = second
                && action.verb == ScriptVerb::Block
                && attacking_objects(recipient, &pack, Some(actor), second).is_empty()
            {
                return Err(ComplianceError::invalid(format!(
                    "no attacking combatant named {second:?}"
                )));
            }
        }
        Ok(())
    })?
}

enum Declaration {
    Attack {
        attackers: Vec<(u64, PlayerId)>,
        default: PlayerId,
        providers: Vec<u64>,
    },
    Block(Vec<(u64, u64)>),
}

fn objects<'a>(
    recipient: &'a PlayerView,
    pack: &'a CardPack,
    controller: Option<PlayerId>,
    name: &'a str,
) -> Vec<&'a VisiblePermanent> {
    let spec = ObjectSpec::parse(name);
    if spec.zone.is_some_and(|zone| zone != ZoneKind::Battlefield)
        || controller
            .zip(spec.holder)
            .is_some_and(|(owner, holder)| owner != holder)
    {
        return Vec::new();
    }
    let mut by_controller = BTreeMap::<PlayerId, usize>::new();
    matching_permanents(recipient, pack, spec.name, controller.or(spec.holder))
        .filter(|permanent| {
            spec.copy.is_none_or(|copy| {
                let count = by_controller.entry(permanent.controller).or_default();
                *count += 1;
                *count == copy
            })
        })
        .collect()
}

fn attacking_objects<'a>(
    recipient: &'a PlayerView,
    pack: &'a CardPack,
    defender: Option<PlayerId>,
    name: &'a str,
) -> Vec<&'a VisiblePermanent> {
    let Some(combat) = recipient.view().combat.as_ref() else {
        return Vec::new();
    };
    // The copy number is relative to the controller's battlefield, including
    // creatures that did not attack. Apply it before testing the declaration.
    objects(recipient, pack, None, name)
        .into_iter()
        .filter(|permanent| {
            combat.attackers.iter().any(|attack| {
                attack.attacker == permanent.handle
                    && defender.is_none_or(|player| attack.defender == player)
            })
        })
        .collect()
}

pub(super) fn assign(
    scenario: &mut Scenario,
    actor: PlayerId,
    step: Option<&ActionStep>,
) -> Result<bool> {
    use vizier_magic::{CombatDamageChoice, CombatDamageTarget, VisibleTarget};
    let pack = scenario.engine.card_pack().clone();
    let assignments = scenario.read_recipient(actor, |recipient| {
        let view = recipient.view();
        let offers = view
            .actions
            .iter()
            .filter(|offer| offer.kind == VisibleActionKind::AssignCombatDamage)
            .collect::<Vec<_>>();
        if offers.is_empty() {
            return Ok(None);
        }
        let mut chosen = Vec::new();
        for spec in step.into_iter().flat_map(ActionStep::positional) {
            let (source, share) = spec.split_once('>').ok_or_else(|| {
                ComplianceError::invalid("combat assignment needs Source > Recipient: amount")
            })?;
            let (target, amount) = share
                .rsplit_once(':')
                .ok_or_else(|| ComplianceError::invalid("combat assignment has no amount"))?;
            let amount = i64::from(
                amount
                    .trim()
                    .parse::<u32>()
                    .map_err(|_| ComplianceError::invalid("invalid combat damage amount"))?,
            );
            let sources = objects(recipient, &pack, None, source.trim());
            let offer = offers
                .iter()
                .find(|offer| {
                    sources
                        .iter()
                        .any(|object| offer.source == Some(object.handle))
                })
                .ok_or_else(|| ComplianceError::invalid("combat damage source is not offered"))?;
            let candidates = offer
                .object_candidates
                .iter()
                .copied()
                .map(VisibleTarget::Handle)
                .chain(
                    offer
                        .player_candidates
                        .iter()
                        .copied()
                        .map(VisibleTarget::Player),
                )
                .collect::<Vec<_>>();
            let target = super::select_target(recipient, &pack, Some(target.trim()), &candidates)?
                .ok_or_else(|| {
                    ComplianceError::invalid("combat damage recipient is not offered")
                })?;
            chosen.push((offer.source.expect("offered source"), target, amount));
        }
        let scripted = chosen.len();
        for offer in offers {
            let source = offer
                .source
                .ok_or_else(|| ComplianceError::fault("combat damage offer lacks source"))?;
            let has_scripted_share = chosen[..scripted]
                .iter()
                .any(|&(assigned, _, _)| assigned == source);
            if !has_scripted_share {
                chosen.extend(
                    offer
                        .damage_defaults
                        .iter()
                        .map(|default| (source, default.recipient, default.amount)),
                );
            } else if offer.damage_defaults.len() > 1 {
                // Cantrip omits zero shares. The host's checked default
                // exposes all components of a divided allocation. A
                // single-choice redirection never contributes extra shares.
                for default in &offer.damage_defaults {
                    if !chosen[..scripted].iter().any(|&(assigned, recipient, _)| {
                        assigned == source && recipient == default.recipient
                    }) {
                        chosen.push((source, default.recipient, 0));
                    }
                }
            }
        }
        Ok(Some(chosen))
    })??;
    let Some(assignments) = assignments else {
        return Ok(false);
    };
    let assignments = assignments
        .into_iter()
        .map(|(source, recipient, amount)| {
            let recipient = match recipient {
                VisibleTarget::Player(player) => CombatDamageTarget::Player(player),
                VisibleTarget::Handle(handle) => {
                    CombatDamageTarget::Object(scenario.bind(actor, handle)?)
                }
                VisibleTarget::Team(_) => {
                    return Err(ComplianceError::unsupported("team combat damage"));
                }
            };
            Ok(CombatDamageChoice {
                source: scenario.bind(actor, source)?,
                recipient,
                amount,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    scenario.commit(actor, MagicCommand::AssignCombatDamage { assignments })?;
    Ok(true)
}
