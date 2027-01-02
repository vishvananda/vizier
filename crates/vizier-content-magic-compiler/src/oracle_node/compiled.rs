//! Bridge from a node-lowered ability to the catalog's compiled ability.
//!
//! The catalog builder still reads an ability's frame from `AbilitySpec`.
//! This bridge fills that frame from the node frame and leaves the effect
//! list empty: the program is the ability's behavior and its display
//! template is its text. Phase 3 deletes the bridge with `AbilitySpec`.

use crate::gather::Gather as _;
use vizier_rules::{Program, Ruleset, RulesetError};

use super::group::{GroupKind, NodeGroup, PartRole};
use super::trigger::NodeTrigger;
use super::{
    NodeAbility, NodeActivated, NodeActivation, NodeBody, NodeModes, NodeReplacement, NodeStatic,
    NodeTriggered,
};
use crate::catalog_builder::display::{
    NODE_ACTIVATED, NODE_ENCHANT, NODE_REPLACEMENT, NODE_SPELL, NODE_STATIC, NODE_TRIGGERED,
};
use crate::{
    AbilityAst, AbilitySpec, ActivationSpec, CompiledAbility, CompiledMode, ModeChoiceExtension,
    ModeChoiceSpec, ModeSpec, SourceDisplay, SpellEffectSpec,
};

/// The compiled abilities of one node-lowered printed ability: none for a
/// printed keyword, which the face's keyword list holds, and one for each
/// event of an ability that waits for any of several events.
///
/// # Errors
/// Returns the verifier's error when an emitted program does not verify.
pub(crate) fn compiled_ability(
    face: usize,
    ordinal: usize,
    link_group: u32,
    source: String,
    display: SourceDisplay,
    ability: NodeAbility,
    ruleset: &Ruleset,
) -> Result<Vec<CompiledAbility>, RulesetError> {
    let printed = Printed {
        face,
        ordinal,
        link_group,
        source,
        display,
    };
    let mut abilities = compiled_node(printed.clone(), ability, &[], None, ruleset)?;
    if abilities.iter().any(|part| {
        std::iter::once(&part.program)
            .chain(part.modes.iter().map(|mode| &mode.program))
            .chain(part.payment_alternate_program.iter())
            .chain(part.event_body.iter())
            .any(places_exalted_counter)
    }) {
        let mut payload = compiled_node(
            printed,
            super::mechanic_trigger::exalted_ability(),
            &[],
            None,
            ruleset,
        )?;
        let [trigger] = payload.as_mut_slice() else {
            return Err(RulesetError::InvalidSemantic);
        };
        trigger.ordinal = vizier_content_magic::EXALTED_COUNTER_ORDINAL
            + u32::from(u16::try_from(ordinal).map_err(|_| RulesetError::InvalidSemantic)?);
        trigger.intrinsic = false;
        trigger.display = None;
        abilities.extend(payload);
    }
    // A conjure reads the definition that its own ability links, so a program
    // that a frame built without the name, or beside the ability's resolution,
    // is no program.
    if abilities.iter().any(unlinked_conjure) {
        return Err(RulesetError::InvalidSemantic);
    }
    if unlinked_follow_up(&abilities) {
        return Err(RulesetError::UnlinkedFollowUp);
    }
    Ok(abilities)
}

// Inspect the typed kind operand, never the amount or the printed text.
fn places_exalted_counter(program: &Program) -> bool {
    use vizier_rules::{Operation, ProposalKind};
    program.operations.iter().enumerate().any(|(index, op)| {
        let Operation::ProposeEvent {
            kind: ProposalKind::CounterChange,
            inputs,
        } = op
        else {
            return false;
        };
        let [_, kind, _] = inputs.as_slice() else {
            return false;
        };
        program.operations[..index].iter().any(|op| {
            matches!(op, Operation::ConstInt { out, value }
                if out == kind && *value == crate::CounterKind::Exalted.runtime_tag())
        })
    })
}

/// Whether an ability arms a delayed or reflexive ability that its link group
/// does not hold. The engine finds the armed ability by that group only.
fn unlinked_follow_up(abilities: &[CompiledAbility]) -> bool {
    let arms = |program: &Program| {
        [
            vizier_rules::ActionKind::CreateDelayedTriggeredAbility,
            vizier_rules::ActionKind::ScheduleCancellableProgram,
        ]
        .into_iter()
        .any(|kind| {
            program
                .required_capabilities
                .contains(&vizier_rules::Capability::CoreAction(kind))
        })
    };
    abilities.iter().any(|ability| {
        let armed = std::iter::once(&ability.program)
            .chain(ability.modes.iter().map(|mode| &mode.program))
            .chain(ability.payment_alternate_program.iter())
            .any(arms);
        armed
            && !ability.link.is_some_and(|link| {
                abilities.iter().any(|other| {
                    other.link.is_some_and(|child| {
                        child.group == link.group
                            && child.role != link.role
                            && child.role != crate::AbilityLinkRole::LinkedReference
                    })
                })
            })
    })
}

fn unlinked_conjure(ability: &CompiledAbility) -> bool {
    let conjures = |program: &Program| {
        program
            .required_capabilities
            .contains(&vizier_rules::Capability::CoreAction(
                vizier_rules::ActionKind::ConjureCards,
            ))
    };
    (ability.named_conjure.is_empty()
        && std::iter::once(&ability.program)
            .chain(ability.modes.iter().map(|mode| &mode.program))
            .any(conjures))
        || ability
            .payment_preparation_program
            .iter()
            .chain(ability.payment_alternate_program.iter())
            .chain(ability.event_body.iter())
            .any(conjures)
}

/// A static ability and the abilities that it grants.
fn static_abilities(
    printed: &Printed,
    ability: NodeStatic,
    ruleset: &Ruleset,
) -> Result<Vec<CompiledAbility>, RulesetError> {
    let NodeStatic {
        contribution,
        effects,
        program,
        zones,
        grant,
        additional_costs,
        event_body,
    } = ability;
    let mut abilities = Vec::new();
    let active_zones = zones.unwrap_or_else(|| vec![crate::AbilityZone::Battlefield]);
    // A static ability whose only change is a grant compiles to the
    // grant alone. A mechanic's static ability, such as toxic, has
    // no catalog effect and keeps its program.
    if !effects.is_empty() || contribution.is_some() || grant.is_none() {
        let ast = AbilityAst::StaticEffects {
            active_zones: active_zones.clone(),
            effects,
            duration: Some(crate::EffectDuration::WhileSource),
        };
        let mut ability = compiled(
            printed.clone(),
            NODE_STATIC,
            ast,
            (program, Vec::new()),
            ruleset,
        )?;
        let restriction = crate::decode_static_restriction(&ability.program);
        if matches!(
            restriction,
            Ok(vizier_content_magic::StaticRestriction::AuraSacrificeForIndestructible)
        ) {
            ability.keywords.push(crate::GrantedKeyword::Indestructible);
        }
        // The catalog indexes the dependency even when the static
        // program never reads a resolution-time object parameter.
        ability.uses_attached_object = matches!(
            restriction,
            Ok(crate::StaticRestriction::DamageInterception {
                source: crate::StaticDamageSource::AttachedObject,
                ..
            })
        );
        // A permission's added cost is the cost of its ability.
        ability.spec.additional_costs = additional_costs;
        if let Some(contribution) = contribution {
            ability.uses_attached_object |= contribution.selector.object_relation
                == crate::StaticObjectRelation::AttachedToSource;
            ability.static_selector = Some(contribution.selector);
            ability.static_condition = contribution.condition;
            ability.keywords.extend(contribution.keywords);
            if let Some(value) = &contribution.value {
                ruleset.verify(&value.program)?;
            }
            ability.static_value = contribution.value;
        }
        let mut companion = None;
        if let Some(mut body) = event_body {
            companion = body.scheduled.take();
            attach_event_body(&mut ability, *body, ruleset)?;
        }
        if let Some(guard) = guard_program(&ability) {
            ruleset.verify(&guard)?;
            ability.condition_program = Some(guard);
        }
        abilities.push(ability);
        if let Some(part) = companion {
            body_companion(printed, &mut abilities, *part, ruleset)?;
        }
    }
    if let Some(grant) = grant {
        abilities.extend(granting(printed, &active_zones, *grant, ruleset)?);
    }
    Ok(abilities)
}

/// The reflexive trigger that an event body creates (rule 603.12), linked to
/// the rule that runs the body.
fn body_companion(
    printed: &Printed,
    abilities: &mut Vec<CompiledAbility>,
    part: super::group::NodePart,
    ruleset: &Ruleset,
) -> Result<(), RulesetError> {
    let group = printed.link_group;
    let role = vizier_content_magic::REFLEXIVE_LINK_ROLE;
    if let Some(rule) = abilities.last_mut() {
        rule.link = Some(crate::AbilityLink {
            group,
            role: crate::AbilityLinkRole::LinkedReference,
        });
    }
    let ordinal = crate::compiler_schedule::linked_ordinal(group);
    for mut companion in compiled_ability(
        printed.face,
        usize::try_from(ordinal).expect("linked ordinal fits usize"),
        group,
        printed.source.clone(),
        printed.display.clone(),
        part.ability,
        ruleset,
    )? {
        companion.intrinsic = false;
        companion.display = None;
        "internal.scheduled_resolution".clone_into(&mut companion.syntax_form);
        companion.link = Some(crate::AbilityLink { group, role });
        abilities.push(companion);
    }
    Ok(())
}

/// The compiled abilities of one node ability. Grouped parts pass the
/// catalog effects and duration their declaration names through this path.
fn compiled_node(
    printed: Printed,
    ability: NodeAbility,
    effects: &[crate::EffectSpec],
    duration: Option<&crate::EffectDuration>,
    ruleset: &Ruleset,
) -> Result<Vec<CompiledAbility>, RulesetError> {
    match super::group::with_companion(ability, printed.ordinal) {
        NodeAbility::Group(group) => group_abilities(&printed, *group, ruleset),
        NodeAbility::Keyword(_) | NodeAbility::DeckRule(_) | NodeAbility::Prototype => {
            Ok(Vec::new())
        }
        NodeAbility::Static(ability) => static_abilities(&printed, ability, ruleset),
        NodeAbility::Replacement(NodeReplacement {
            program,
            counter_keyword,
            entry_subtype,
            tokens,
        }) => {
            // The program kind puts an entry replacement in the catalog's
            // replacement slot.
            let ast = AbilityAst::StaticEffects {
                active_zones: vec![crate::AbilityZone::Battlefield],
                effects: Vec::new(),
                duration: Some(crate::EffectDuration::WhileSource),
            };
            compiled(printed, NODE_REPLACEMENT, ast, (program, tokens), ruleset).map(
                |mut ability| {
                    // Riot can grant haste on entry even when the printed
                    // face has no other reference to that keyword (702.136).
                    if vizier_content_magic::riot::decode(&ability.program).is_some() {
                        ability.keywords.push(crate::GrantedKeyword::Haste);
                    }
                    // A keyword counter gives the keyword that it names (122.1b).
                    if let Ok(Some(choice)) =
                        vizier_content_magic::entry_counter_choice::decode(&ability.program)
                    {
                        ability.keywords.extend(
                            choice
                                .offered()
                                .filter_map(crate::GrantedKeyword::from_counter),
                        );
                    }
                    if let Ok(Some(choice)) =
                        vizier_content_magic::decode_entry_characteristics(&ability.program)
                    {
                        ability.keywords.extend(
                            choice
                                .options
                                .into_iter()
                                .flat_map(|option| option.keywords),
                        );
                    }
                    ability.keywords.extend(counter_keyword);
                    ability.entry_subtype = entry_subtype;
                    vec![ability]
                },
            )
        }
        NodeAbility::Triggered(triggered) => {
            let NodeTriggered {
                condition,
                trigger,
                body,
                zones,
            } = *triggered;
            if let Some(program) = &condition {
                ruleset.verify(program)?;
            }
            let payment = body.payment.as_deref().cloned();
            let mana_restriction = body.mana_restriction;
            // The two observers use different recipes for the same object
            // parameter. Select the recipe for this occurrence, not for the
            // first event of the printed ability.
            let observed_entry_and_face_up = body.observed_permanent
                == Some(super::event_subject::ObservedPermanent::Tapped)
                && trigger.captures.as_deref() == Some(&[])
                && super::event_subject::entry_and_face_up(&trigger);
            let NodeTrigger {
                spec,
                alternatives,
                captures,
                optional_resolution,
                reads_source: _,
                damage_subject: _,
                attacker_is_active: _,
            } = trigger;
            std::iter::once(spec)
                .chain(alternatives)
                .map(|spec| {
                    let event_captures = if observed_entry_and_face_up {
                        Some(super::event_subject::entry_and_face_up_capture(&spec).to_vec())
                    } else {
                        captures.clone()
                    };
                    let active_zones = event_zones(&spec, zones.as_deref());
                    compiled_body(
                        printed.clone(),
                        NODE_TRIGGERED,
                        body.clone(),
                        ruleset,
                        |frame| AbilityAst::TriggeredEffects {
                            // A trigger's own payment, such as ward's or
                            // echo's, stands unless the body asks for one.
                            trigger: Box::new(crate::TriggerSpec {
                                resolution_payment: payment
                                    .clone()
                                    .or_else(|| spec.resolution_payment.clone()),
                                ..spec
                            }),
                            active_zones,
                            targets: frame.targets,
                            mode_choice: frame.mode_choice,
                            effects: effects.to_vec(),
                            duration: duration.cloned(),
                        },
                    )
                    .map(|mut ability| {
                        // An event condition holds the condition program
                        // already, so the intervening "if" goes beside it.
                        if let Some(beside) = &condition {
                            if ability.condition_program.is_none() {
                                ability.condition_program = Some(beside.clone());
                            } else if let Some(trigger) = ability.spec.trigger.as_mut() {
                                trigger.intervening_condition = Some(
                                    crate::TriggerConditionSpec::Program(Box::new(beside.clone())),
                                );
                            }
                        }
                        if ability.program.required_capabilities.contains(
                            &vizier_rules::Capability::CoreAction(
                                vizier_rules::ActionKind::InspectLibraryTop,
                            ),
                        ) && ability
                            .program
                            .operations
                            .starts_with(&vizier_content_magic::kinship::prefix())
                            // Any other payoff keeps its printed text.
                            && vizier_content_magic::decode_kinship_payoff(&ability.program)
                                .is_ok()
                        {
                            "trigger.kinship".clone_into(&mut ability.mechanic_id);
                            ability.display = None;
                        }
                        if matches!(
                            captures.as_deref(),
                            Some([crate::TriggerCapture::ExploitedBySource])
                        ) {
                            "trigger.other_controlled_creature_dies_counter"
                                .clone_into(&mut ability.mechanic_id);
                            ability.display = None;
                        }
                        // The attached-source renderers also verify the successor
                        // capture, trigger scope and optionality of the return.
                        if matches!(
                            captures.as_deref(),
                            Some([crate::TriggerCapture::SourceZoneChangeSuccessor])
                        ) && ability.spec.trigger.as_ref().is_none_or(|trigger| {
                            trigger.subject != crate::TriggerSubject::AttachedObjectMatching
                        }) {
                            let mechanic =
                                if vizier_content_magic::attached_source_return::is_program(
                                    &ability.program,
                                    true,
                                ) {
                                    "trigger.attached_source_optional_owner_hand_return"
                                } else if ability.tokens.is_empty() {
                                    "trigger.attached_source_owner_hand_return"
                                } else {
                                    "trigger.attached_return_token"
                                };
                            mechanic.clone_into(&mut ability.mechanic_id);
                            ability.display = None;
                        }
                        ability.trigger_captures = event_captures;
                        ability
                            .spec
                            .resolution_mana_spend_restrictions
                            .extend(mana_restriction);
                        ability.trigger_optional = optional_resolution || body.optional_resolution;
                        ability.resolves_with_illegal_targets = body.resolves_with_illegal_targets;
                        ability
                    })
                })
                .gather()
        }
        NodeAbility::Spell(body) => {
            let cipher = body.keyword_actions.contains("Cipher");
            let paradigm = body.keyword_actions.contains("Paradigm");
            let epic = body.keyword_actions.contains("Epic");
            let mut abilities = vec![spell(printed.clone(), NODE_SPELL, body, ruleset)?];
            if cipher {
                let mut companion = compiled(
                    printed.clone(),
                    "internal.cipher_cast_copy",
                    crate::compiler_cipher::granted_trigger(),
                    (
                        vizier_content_magic::cipher_program::cast_copy_program(),
                        Vec::new(),
                    ),
                    ruleset,
                )?;
                companion.ordinal = (u32::MAX / 2)
                    .checked_sub(u32::try_from(printed.ordinal).expect("ability ordinal"))
                    .expect("cipher ordinal");
                companion.intrinsic = false;
                companion.display = None;
                abilities.push(companion);
            }
            if paradigm {
                let mut companion = compiled(
                    printed.clone(),
                    "internal.paradigm_cast_copy",
                    super::paradigm::companion_ast(),
                    (
                        vizier_content_magic::cipher_program::cast_copy_program(),
                        Vec::new(),
                    ),
                    ruleset,
                )?;
                companion.ordinal = vizier_content_magic::cipher_program::PARADIGM_ORDINAL;
                companion.intrinsic = false;
                companion.display = None;
                abilities.push(companion);
            }
            if epic {
                let mut companion = compiled(
                    printed.clone(),
                    "internal.epic_copy",
                    super::epic::companion_ast(),
                    (vizier_content_magic::casualty::copy_program(), Vec::new()),
                    ruleset,
                )?;
                companion.ordinal = vizier_content_magic::cipher_program::EPIC_ORDINAL;
                companion.intrinsic = false;
                companion.display = None;
                abilities.push(companion);
            }
            Ok(abilities)
        }
        NodeAbility::Enchant(body) => {
            spell(printed, NODE_ENCHANT, body, ruleset).map(|ability| vec![ability])
        }
        NodeAbility::Activated(NodeActivated {
            activation,
            body,
            mana_ability,
            keyword: _,
            equip,
        }) => {
            let mana_kinds = body.mana_kinds.clone();
            let mana_colors_among = body.mana_colors_among.clone();
            let mana_restriction = body.mana_restriction;
            let payment = body.payment.clone();
            let single_choice = if body.program
                == vizier_content_magic::aura_reattachment::program()
                || body.single_library_search
                || body.object_choice.as_ref().is_some_and(|choice| {
                    matches!(
                        choice.predicate,
                        crate::TargetSpecPredicate::ZoneCards {
                            zone: crate::AbilityZone::Hand,
                            ..
                        } | crate::TargetSpecPredicate::ZonePermanentCards {
                            zone: crate::AbilityZone::Hand,
                            ..
                        }
                    )
                }) {
                body.object_choice.clone()
            } else {
                None
            };
            // Equip attaches its source (rule 702.6a).
            let effects = if !effects.is_empty() {
                effects.to_vec()
            } else if equip {
                vec![crate::EffectSpec::AttachSourceToTarget { optional: false }]
            } else {
                Vec::new()
            };
            let condition = activation.condition_program.clone();
            if let Some(program) = &condition {
                ruleset.verify(program)?;
            }
            let x_mana = activation.x_mana;
            let cost_adjustment = activation.cost_adjustment.clone();
            if let Some(adjustment) = &cost_adjustment {
                ruleset.verify(&adjustment.program)?;
            }
            let x_not_zero = activation.x_not_zero;
            let chosen_cost_objects = activation.chosen_cost_objects;
            let resolution_objects = body.resolution_objects.clone();
            let notes_paid_mana_kind = body.notes_paid_mana_kind;
            compiled_body(printed, NODE_ACTIVATED, body, ruleset, |frame| {
                let mut activation = activation;
                let additional_costs = std::mem::take(&mut activation.additional_costs);
                let mut spec = activation_spec(activation, mana_ability, mana_kinds);
                spec.equip = equip;
                if notes_paid_mana_kind {
                    spec.notes_mana_kind_slot = Some(super::bindings::PAID_MANA_KIND_SLOT);
                }
                spec.mana_spend_restrictions.extend(mana_restriction);
                spec.resolution_object_choice = single_choice;
                spec.resolution_objects = resolution_objects;
                // A variable counter payment uses the announcement-time
                // cost path, which requires an explicit mana cost even
                // when tapping and removing counters are the only costs.
                if mana_ability
                    && payment.as_ref().is_some_and(|payment| {
                        matches!(
                            payment.cost,
                            crate::ResolutionPaymentCostSpec::SourceCounters { .. }
                        )
                    })
                {
                    spec.mana_cost.get_or_insert_with(|| crate::ManaCostExpr {
                        symbols: Vec::new(),
                    });
                }
                spec.resolution_payment = payment;
                AbilityAst::ActivatedEffects {
                    activation: spec,
                    additional_costs,
                    targets: frame.targets,
                    mode_choice: frame.mode_choice,
                    effects,
                    duration: None,
                }
            })
            .map(|mut ability| {
                if condition.is_some() {
                    debug_assert!(ability.condition_program.is_none());
                    ability.condition_program.clone_from(&condition);
                }
                ability.activation_cost_adjustment = cost_adjustment;
                ability.x_not_zero = x_not_zero;
                ability.chosen_cost_objects = chosen_cost_objects;
                ability.spec.variable_mana_requirement = x_mana;
                ability
                    .activation_mana_colors_among
                    .clone_from(&mana_colors_among);
                ability.spec.duration = duration.cloned();
                // The typed renderers check the live number bounds and the
                // scheduled attack rule, including changes to the program.
                if ability.resolution_number_choice.is_some() {
                    ability.display = None;
                    "counter.source_bounded_resolution_choice".clone_into(&mut ability.mechanic_id);
                } else if matches!(ability.spec.targets.as_slice(), [target] if matches!(target.predicate,
                    crate::TargetSpecPredicate::ActivePlayerContinuousCreatureWithoutSubtype(_))) {
                    ability.display = None;
                    if matches!(ability.spec.resolution_payment.as_ref().map(|payment| &payment.cost),
                        Some(crate::ResolutionPaymentCostSpec::DynamicGeneric(crate::ResolutionNumberExpression::ObjectManaValue { object_index: 0 }))) {
                        "attack.requirement_unless_paid".clone_into(&mut ability.mechanic_id);
                    } else {
                        "effects.ordered".clone_into(&mut ability.mechanic_id);
                    }
                }
                vec![ability]
            })
        }
    }
}

/// The zones in which the trigger of one event of an ability functions.
fn event_zones(
    spec: &crate::TriggerSpec,
    stated: Option<&[crate::AbilityZone]>,
) -> Vec<crate::AbilityZone> {
    use crate::AbilityZone as Zone;
    // Only the exiled card observes a haunted creature dying.
    if spec.observation_condition == Some(crate::TriggerObservationCondition::HauntedCreatureDies) {
        return vec![Zone::Exile];
    }
    if let Some(stated) = stated {
        return stated.to_vec();
    }
    // A card that arrives from a hand or a library sees that from the
    // graveyard, also where the same ability has a departure from the
    // battlefield among its events (rules 113.6k and 603.6c).
    if spec.event == crate::TriggerEventKind::ZoneChange
        && spec.subject == crate::TriggerSubject::Source
        && matches!(spec.from_zone, Some(Zone::Hand | Zone::Library))
        && spec.to_zone == Some(Zone::Graveyard)
    {
        return vec![Zone::Graveyard];
    }
    vec![Zone::Battlefield]
}

/// The condition program of a static ability, wherever its changes hold it.
fn guard_program(ability: &CompiledAbility) -> Option<Program> {
    let program = |condition: &crate::EffectCondition| condition.program().cloned();
    ability
        .static_condition
        .as_ref()
        .and_then(program)
        .or_else(|| {
            ability.spec.effects.iter().find_map(|effect| {
                if let crate::EffectSpec::Conditional { condition, .. } = effect {
                    program(condition)
                } else {
                    None
                }
            })
        })
}

/// Added to the place of a printed ability for the companion of a static
/// ability that an effect grants. No card prints this many abilities.
const NESTED_GRANT_PLACE: usize = 64;

/// A static ability that grants an ability (rule 113.3): the static
/// ability whose contribution names the companion, then the companion
/// itself, the granted ability. The companion is not an ability of the
/// card (rule 113.3d): the permanent that gains it has it.
fn granting(
    printed: &Printed,
    active_zones: &[crate::AbilityZone],
    grant: super::attachment::StaticGrant,
    ruleset: &Ruleset,
) -> Result<Vec<CompiledAbility>, RulesetError> {
    let mut abilities = Vec::new();
    let condition = grant.condition;
    let mut grants = grant.preceding;
    grants.push(grant.granted);
    if grants.len() > 1 {
        attribute_grants(printed, &mut grants);
    }
    for (offset, granted) in grants.into_iter().enumerate() {
        abilities.extend(grant_at(
            printed.clone(),
            active_zones.to_vec(),
            (grant.selector.clone(), condition.clone()),
            granted,
            printed.ordinal + offset,
            ruleset,
        )?);
    }
    Ok(abilities)
}

/// Give each of several grants on one line its own text. A line that quotes
/// every ability gives the quotations in order. Otherwise a keyword ability
/// keeps the line, and the quotations belong to the other abilities.
fn attribute_grants(printed: &Printed, grants: &mut [super::attachment::GrantedAbility]) {
    let quoted = super::attachment::granted_displays(&printed.display);
    let every = quoted.len() == grants.iter().filter(|grant| !grant.joined).count();
    let mut quoted = quoted.into_iter();
    let mut previous = None;
    for grant in grants {
        if grant.joined {
            grant.display.clone_from(&previous);
            continue;
        }
        if every || grant.needs_quotation() {
            grant.display = quoted.next();
        } else if grant.display.is_none() {
            grant.display = Some(printed.display.clone());
        }
        previous.clone_from(&grant.display);
    }
}

fn grant_at(
    printed: Printed,
    active_zones: Vec<crate::AbilityZone>,
    (selector, condition): (
        crate::StaticPermanentSelector,
        Option<crate::EffectCondition>,
    ),
    granted: super::attachment::GrantedAbility,
    index: usize,
    ruleset: &Ruleset,
) -> Result<Vec<CompiledAbility>, RulesetError> {
    let ordinal = super::attachment::companion_ordinal(index);
    let scavenge = selector.object_relation
        == crate::StaticObjectRelation::CardsInSourceControllerGraveyard
        && matches!(&granted.ability, NodeAbility::Group(group) if group.keyword == "Scavenge");
    // A condition needs the contribution form, which names the selector and
    // the condition beside an empty effect list.
    let contribution = condition.map(|condition| (selector.clone(), condition));
    let (effect, program) = super::attachment::grant_static(selector, ordinal);
    let effects = match &contribution {
        Some(_) => Vec::new(),
        None => vec![effect],
    };
    let ast = AbilityAst::StaticEffects {
        active_zones,
        effects,
        duration: Some(crate::EffectDuration::WhileSource),
    };
    let display = granted
        .display
        .or_else(|| super::attachment::granted_display(&printed.display))
        .unwrap_or_else(|| printed.display.clone());
    let source = printed.source.clone();
    let face = printed.face;
    let link_group = printed.link_group;
    let mut abilities = vec![compiled(
        printed,
        NODE_STATIC,
        ast,
        (program, Vec::new()),
        ruleset,
    )?];
    if let Some((selector, condition)) = contribution {
        abilities[0].static_selector = Some(selector);
        abilities[0].static_condition = Some(condition);
        if let Some(guard) = guard_program(&abilities[0]) {
            ruleset.verify(&guard)?;
            abilities[0].condition_program = Some(guard);
        }
    }
    if scavenge {
        abilities[0].display = None;
        "continuous.grant_ability".clone_into(&mut abilities[0].mechanic_id);
    }
    let ordinal = usize::try_from(ordinal).expect("companion ordinal fits usize");
    for mut companion in compiled_ability(
        face,
        ordinal,
        link_group,
        source,
        display,
        granted.ability,
        ruleset,
    )? {
        companion.intrinsic = false;
        abilities.push(companion);
    }
    Ok(abilities)
}

/// A part whose resolution grants an ability to its target adds that grant to
/// its body.
fn add_target_grant(role: PartRole, ability: &mut NodeAbility, ordinal: usize) {
    if let PartRole::TargetGrant { only_if_absent } = role {
        let body = match ability {
            NodeAbility::Spell(body)
            | NodeAbility::Activated(super::frame::NodeActivated { body, .. }) => body,
            NodeAbility::Triggered(triggered) => &mut triggered.body,
            NodeAbility::Keyword(_)
            | NodeAbility::Prototype
            | NodeAbility::DeckRule(_)
            | NodeAbility::Enchant(_)
            | NodeAbility::Static(_)
            | NodeAbility::Replacement(_)
            | NodeAbility::Group(_) => unreachable!("target grants have a resolution"),
        };
        body.continuous
            .push(crate::compiler_static::targeted_grant_ability_program(
                super::attachment::companion_ordinal(ordinal),
                only_if_absent,
            ));
    }
    if role == PartRole::EquivalentTargetGrant {
        let body = match ability {
            NodeAbility::Activated(activated) => &mut activated.body,
            NodeAbility::Spell(body) => body,
            NodeAbility::Triggered(triggered) => &mut triggered.body,
            NodeAbility::Keyword(_)
            | NodeAbility::Prototype
            | NodeAbility::DeckRule(_)
            | NodeAbility::Enchant(_)
            | NodeAbility::Static(_)
            | NodeAbility::Replacement(_)
            | NodeAbility::Group(_) => unreachable!("grant must resolve"),
        };
        let mut contribution = crate::compiler_static::targeted_grant_ability_program(
            super::attachment::companion_ordinal(ordinal),
            true,
        );
        if let vizier_rules::Operation::EmitContribution { kind, .. } =
            &mut contribution.operations[2]
        {
            *kind = vizier_rules::ContributionKind::GrantAbilityInstance;
        }
        body.continuous.push(contribution);
    }
}

/// A trigger that waits for any of several events is one ability for each
/// event. When it arms further abilities, each of those abilities links its
/// own copy of them, because the engine finds an armed ability by the link
/// group of the ability that arms it (rules 603.7 and 603.12).
fn per_event(group: &NodeGroup) -> Option<Vec<NodeGroup>> {
    let (first, armed) = group.parts.split_first()?;
    let NodeAbility::Triggered(event) = &first.ability else {
        return None;
    };
    let linked = armed.iter().all(|part| {
        matches!(
            part.role,
            PartRole::Scheduled
                | PartRole::ScheduledFollowup
                | PartRole::RandomOutcome
                | PartRole::CreatedWatch(_)
        )
    });
    if event.trigger.alternatives.is_empty() || armed.is_empty() || !linked {
        return None;
    }
    let specs = std::iter::once(&event.trigger.spec).chain(&event.trigger.alternatives);
    Some(
        specs
            .map(|spec| {
                let mut one = group.clone();
                if let Some(NodeAbility::Triggered(event)) =
                    one.parts.first_mut().map(|part| &mut part.ability)
                {
                    event.trigger.spec = spec.clone();
                    event.trigger.alternatives.clear();
                }
                one
            })
            .collect(),
    )
}

/// These keywords have typed renderers that validate their programs and
/// supply the standard reminder text.
fn renders_from_program(mechanic_id: Option<&str>, kind: GroupKind, keyword: &str) -> bool {
    matches!(
        mechanic_id,
        Some(
            "craft.return_transformed"
                | "copy.enter_as_copy_with_exceptions"
                | "copy.upkeep_recopy_with_exceptions"
                | "amplify.entry"
                | "trigger.gift_entry"
                | "trigger.attached_creature_and_aura_return_next_end_step"
                | "attachment.reconfigure_attach"
                | "attachment.reconfigure_detach"
                | "station.grant"
                | "station.continuation.grant"
                | "continuous.attached_object_animation"
                | "continuous.attached_land_animation"
        )
    ) || matches!(
        (kind, keyword),
        (
            GroupKind::Mechanic,
            "Scavenge"
                | "Outlast"
                | "Conspire"
                | "Replicate"
                | "Graft"
                | "Increment"
                | "Riot"
                | "Tribute"
                | "Devour"
                | "Sunburst"
                | "Mentor"
                | "Decayed"
                | "Enlist"
                | "Living weapon"
                | "For Mirrodin!"
                | "Battle cry"
                | "Vanishing"
                | "Myriad"
                | "Mobilize"
                | "Extort"
                | "Reinforce"
                | "Champion"
                | "Embalm"
                | "Eternalize"
                | "Transmute"
                | "Melee"
                | "Training"
                | "Dethrone"
                | "Provoke"
                | "Firebending"
                | "Afflict"
                | "Annihilator"
                | "Ravenous"
        ) | (GroupKind::Cast, "Blitz" | "Warp")
            | (GroupKind::Keyword, "Backup")
            | (GroupKind::Station, "Station")
    )
}

/// The compiled abilities of a group. The first printed part
/// links the ability it schedules, which is a definition of the card but
/// not an intrinsic one (rule 603.7). An internal ability has no text of
/// its own.
fn group_abilities(
    printed: &Printed,
    group: NodeGroup,
    ruleset: &Ruleset,
) -> Result<Vec<CompiledAbility>, RulesetError> {
    if let Some(events) = per_event(&group) {
        let mut compiled = Vec::new();
        for (number, one) in (0_u32..).zip(events) {
            // A group of its own for each event, which no printed clause has.
            let printed = Printed {
                link_group: printed.link_group ^ (number << 24),
                ..printed.clone()
            };
            compiled.extend(group_abilities(&printed, one, ruleset)?);
        }
        return Ok(compiled);
    }
    let ordinal = u32::try_from(printed.ordinal).expect("ability ordinal fits u32");
    // Several instances can share a printed line. Each creates a
    // separate delayed trigger and must link only its own payload.
    let mut link_group = printed.link_group;
    let mut created = (0, None::<crate::AbilityLink>);
    let schedules = group.parts.iter().any(|part| {
        matches!(
            part.role,
            PartRole::Scheduled | PartRole::RandomOutcome | PartRole::CreatedWatch(_)
        )
    });
    let host_grant = group
        .parts
        .iter()
        .any(|part| part.mechanic_id == Some("continuous.attached_land_animation"));
    // A declaration can own a separate spell body in the same grammar
    // node. Preserve each attributed line on the corresponding definition.
    let split_cast = group.kind == GroupKind::Cast
        && group.declaration.is_some()
        && group
            .parts
            .iter()
            .any(|part| matches!(part.ability, NodeAbility::Spell(_)));
    let displays = split_cast.then(|| split_display(&printed.display));
    let sources = split_cast.then(|| printed.source.split_once('\n'));
    let granted = group
        .parts
        .iter()
        .filter(|part| part.role == PartRole::ContinuousGrantCompanion)
        .count();
    let mut grants_compiled = 0;
    let mut compiled = Vec::new();
    let reads_number = group.parts.iter().any(|part| {
        part.mechanic_id
            .is_some_and(|id| id.rsplit('.').next() == Some("read"))
    });
    let entry_grant = group
        .parts
        .iter()
        .any(|part| part.role == PartRole::EntryGrant);
    for mut part in group.parts {
        // What a created ability creates is a linked group of its own.
        if part.depth > created.0 {
            link_group = created
                .1
                .and_then(crate::AbilityLink::created_group)
                .expect("bounded tree of created abilities");
            created.0 = part.depth;
        }
        let granted_before = grants_compiled;
        if part.role == PartRole::ContinuousGrantCompanion {
            grants_compiled += 1;
        }
        let spell_part = matches!(part.ability, NodeAbility::Spell(_));
        if matches!(part.role, PartRole::RampageGrant | PartRole::SourceGrant)
            && let NodeAbility::Static(static_ability) = &mut part.ability
        {
            static_ability.program = super::attachment::grant_program(
                super::attachment::companion_ordinal(printed.ordinal),
            );
        }
        if let PartRole::IndependentGrant(index) = part.role
            && let NodeAbility::Triggered(triggered) = &mut part.ability
        {
            let ordinal = super::attachment::companion_ordinal(printed.ordinal);
            triggered.body.continuous.insert(
                index,
                crate::compiler_ability_grant::independent_contribution(ordinal),
            );
        }
        if let PartRole::IndependentGrant(index) = part.role
            && let NodeAbility::Activated(activated) = &mut part.ability
        {
            activated.body.continuous.insert(
                index,
                crate::compiler_ability_grant::independent_contribution(
                    super::attachment::companion_ordinal(printed.ordinal),
                ),
            );
        }
        if part.role == PartRole::EntryGrant
            && let NodeAbility::Replacement(replacement) = &mut part.ability
        {
            crate::compiler_kicked_entry::bind_ability(
                &mut replacement.program,
                super::attachment::companion_ordinal(printed.ordinal),
            );
        }
        add_target_grant(part.role, &mut part.ability, printed.ordinal);
        let mut part_printed = printed.clone();
        if let (Some(displays), Some(Some((header, body)))) = (&displays, sources)
            && let [header_display, body_display] = displays.as_slice()
        {
            if matches!(part.ability, NodeAbility::Spell(_)) {
                body.clone_into(&mut part_printed.source);
                part_printed.display = body_display.clone();
            } else {
                header.clone_into(&mut part_printed.source);
                part_printed.display = header_display.clone();
            }
        }
        // A granted trigger with a delayed ability is a linked group of its
        // own on the granting line.
        if part.role == PartRole::ContinuousGrantCompanion
            && matches!(part.ability, NodeAbility::Group(_))
        {
            part_printed.link_group =
                crate::compiler_ability_grant::grant_ordinal(printed.ordinal, granted_before);
        }
        // A granted static ability that grants in turn would name its
        // companion with its own ordinal, so that companion takes a place
        // behind the printed abilities.
        if part.role == PartRole::ContinuousGrantCompanion
            && matches!(&part.ability, NodeAbility::Static(node) if node.grant.is_some())
        {
            part_printed.ordinal += NESTED_GRANT_PLACE + granted_before * NESTED_GRANT_PLACE;
            // An inner quotation belongs to the activated companion.
            if let Some(outer) = super::attachment::granted_display(&printed.display)
                && let Some(index) = granted_before.checked_sub(1)
                && let Some(inner) = super::attachment::inner_display(&outer, index)
            {
                part_printed.display = inner;
            }
        }
        let abilities = compiled_node(
            part_printed,
            part.ability,
            &part.effects,
            part.duration.as_ref(),
            ruleset,
        )?;
        if let Some(preparation) = &part.preparation {
            ruleset.verify(preparation)?;
        }
        if let Some(condition) = &part.condition {
            ruleset.verify(condition)?;
        }
        for (position, mut ability) in abilities.into_iter().enumerate() {
            // The delayed ability of a granted trigger keeps its link and its
            // ordinal; the grant names the trigger. An ability that a created
            // trigger grants keeps its own as well.
            if position > 0
                && matches!(
                    part.role,
                    PartRole::ContinuousGrantCompanion | PartRole::CreatedWatch(_)
                )
            {
                compiled.push(ability);
                continue;
            }
            if let Some(syntax) = part.syntax_form {
                syntax.clone_into(&mut ability.syntax_form);
            }
            if let Some(mechanic) = part.mechanic_id {
                mechanic.clone_into(&mut ability.mechanic_id);
            }
            ability
                .payment_preparation_program
                .clone_from(&part.preparation);
            if part.condition.is_some() {
                ability.condition_program.clone_from(&part.condition);
            }
            if split_cast
                && spell_part
                && ability.ordinal != vizier_content_magic::cipher_program::PARADIGM_ORDINAL
            {
                ability.ordinal = ability.ordinal.saturating_add(1);
            }
            if group.kind == GroupKind::Cast && !spell_part {
                let mechanic = match (group.keyword, part.role) {
                    ("Disguise", PartRole::Internal) => "disguise.ward",
                    (_, PartRole::Named(_)) => "",
                    _ => cast_mechanic(group.keyword),
                };
                if !mechanic.is_empty() {
                    mechanic.clone_into(&mut ability.mechanic_id);
                }
            }
            if let Some((syntax, mechanic)) = group.catalog {
                syntax.clone_into(&mut ability.syntax_form);
                mechanic.clone_into(&mut ability.mechanic_id);
            }
            // A keyword whose number the card defines keeps the printed
            // line: the renderers below state only a printed number.
            let printed_line = reads_number.then(|| ability.display.clone());
            if renders_from_program(part.mechanic_id, group.kind, group.keyword) {
                ability.display = None;
            }
            if let Some(line) = printed_line {
                ability.display = line;
            }
            match part.role {
                PartRole::Printed
                | PartRole::RampageGrant
                | PartRole::TargetGrant { .. }
                | PartRole::EquivalentTargetGrant
                | PartRole::IndependentGrant(_)
                | PartRole::EntryGrant
                | PartRole::SourceGrant => {
                    if part.role == PartRole::RampageGrant {
                        // Render from the typed grant graph, including mutation checks.
                        ability.display = None;
                    }
                    if schedules && compiled.is_empty() {
                        ability.link = Some(crate::AbilityLink {
                            group: link_group,
                            role: crate::AbilityLinkRole::LinkedReference,
                        });
                    }
                }
                PartRole::ContinuousGrantCompanion => {
                    ability.ordinal = crate::compiler_ability_grant::grant_ordinal(
                        printed.ordinal,
                        granted_before,
                    );
                    ability.intrinsic = false;
                    // A keyword grant quotes no text, so the companion
                    // keeps the line that grants it. Several grants take
                    // the quotation at their place when each quotes one.
                    let quoted = super::attachment::granted_displays(&printed.display);
                    ability.display = if quoted.len() == granted {
                        quoted.into_iter().nth(granted_before)
                    } else if granted == 1 {
                        quoted.into_iter().next()
                    } else {
                        None
                    }
                    .or_else(|| Some(printed.display.clone()));
                }
                PartRole::SourceCompanion => {
                    ability.ordinal = super::attachment::companion_ordinal(printed.ordinal);
                    ability.intrinsic = false;
                    // An entry grant quotes the ability that it gives.
                    if entry_grant {
                        ability.display = super::attachment::granted_display(&printed.display);
                    }
                    if matches!(group.kind, GroupKind::StationSymbol { .. }) {
                        super::station::bind_companion_renderer(&mut ability);
                        if let Some(body) = crate::compiler_station::symbol(&ability.source)
                            .map(|(_, body)| body.to_owned())
                        {
                            ability.source = body;
                            if let Some(display) = &mut ability.display {
                                super::station::companion_display(display);
                            }
                        }
                    }
                }
                PartRole::Solved => ability.solved = true,
                // A granted ability belongs to its recipient, which has no
                // level of this Class. The level gates the grant itself.
                PartRole::ClassLevel(level) => {
                    if ability.intrinsic {
                        ability.class_level = Some(level);
                    }
                }
                // The band gates the grant, not the ability that another
                // permanent gains, which has no level.
                PartRole::LevelBand {
                    minimum, maximum, ..
                } => ability.level_range = ability.intrinsic.then_some((minimum, maximum)),
                PartRole::Linked(role) => {
                    ability.link = Some(crate::AbilityLink {
                        group: link_group,
                        role,
                    });
                }
                PartRole::RandomOutcome => {
                    ability.ordinal = (u32::MAX / 2)
                        .checked_sub(ordinal)
                        .expect("random outcome ordinal");
                    ability.intrinsic = false;
                    ability.display = None;
                    "internal.random_binary_outcome".clone_into(&mut ability.syntax_form);
                    ability.link = Some(crate::AbilityLink {
                        group: link_group,
                        role: crate::AbilityLinkRole::Pair,
                    });
                }
                PartRole::CreatedWatch(role) => {
                    let second = role == vizier_content_magic::SECOND_CREATED_WATCH_LINK_ROLE
                        || role == vizier_content_magic::SECOND_CREATED_NEXT_LINK_ROLE;
                    ability.ordinal = if second {
                        crate::compiler_schedule::followup_ordinal(link_group)
                    } else {
                        crate::compiler_schedule::linked_ordinal(link_group)
                    };
                    ability.intrinsic = false;
                    ability.display = None;
                    "internal.scheduled_resolution".clone_into(&mut ability.syntax_form);
                    ability.link = Some(crate::AbilityLink {
                        group: link_group,
                        role,
                    });
                }
                PartRole::Scheduled | PartRole::ScheduledFollowup => {
                    let followup = part.role == PartRole::ScheduledFollowup;
                    ability.ordinal = if followup {
                        crate::compiler_schedule::followup_ordinal(link_group)
                    } else {
                        crate::compiler_schedule::linked_ordinal(link_group)
                    };
                    ability.intrinsic = false;
                    ability.display = None;
                    "internal.scheduled_resolution".clone_into(&mut ability.syntax_form);
                    ability.link = Some(crate::AbilityLink {
                        group: link_group,
                        role: if followup {
                            vizier_content_magic::DELAYED_FOLLOWUP_LINK_ROLE
                        } else {
                            crate::AbilityLinkRole::Pair
                        },
                    });
                }
                PartRole::Internal
                | PartRole::EquivalentGrantCompanion
                | PartRole::ArrivalGrantCompanion
                | PartRole::AttachedFight
                | PartRole::Named(_)
                | PartRole::RampageCompanion => {
                    if let PartRole::Named(mechanic) = part.role {
                        mechanic.clone_into(&mut ability.mechanic_id);
                    }
                    ability.ordinal = u32::MAX - ordinal;
                    ability.intrinsic = false;
                    ability.display = if host_grant {
                        super::attachment::granted_display(&printed.display)
                    } else {
                        None
                    };
                    ability.rampage = part.role == PartRole::RampageCompanion;
                }
            }
            if position == 0 && ability.link.is_some_and(|link| link.role.is_created()) {
                created.1 = ability.link;
            }
            compiled.push(ability);
        }
    }
    Ok(compiled)
}

fn split_display(display: &SourceDisplay) -> Vec<SourceDisplay> {
    use crate::SourceToken;
    use vizier_content_magic::RulesTextToken;
    let mut lines = Vec::new();
    let mut current = Vec::new();
    for token in &display.tokens {
        if let SourceToken::Fixed(RulesTextToken::Text(text)) = token {
            for (index, part) in text.split('\n').enumerate() {
                if index != 0 {
                    lines.push(SourceDisplay {
                        tokens: std::mem::take(&mut current),
                    });
                }
                if !part.is_empty() {
                    current.push(SourceToken::Fixed(RulesTextToken::Text(part.to_owned())));
                }
            }
        } else {
            current.push(token.clone());
        }
    }
    lines.push(SourceDisplay { tokens: current });
    lines
}

/// The mechanic id the catalog registers for a casting keyword.
fn cast_mechanic(keyword: &str) -> &'static str {
    match keyword {
        "Cascade" => "casting.cascade",
        "Rebound" => "casting.rebound",
        "Madness" => "casting.madness",
        "Evoke" => "casting.evoke",
        "Split second" => "casting.split_second",
        "Affinity" => "cost.reduction.affinity",
        "Foretell" => "foretell",
        "Morph" => "morph",
        "Megamorph" => "megamorph",
        "Disguise" => "disguise",
        "Surge" => "surge",
        "Impending" => "casting.impending",
        "Plot" => "casting.plot",
        "Ninjutsu" | "Commander ninjutsu" => "combat.ninjutsu",
        "Unearth" => "card_flow.unearth",
        "Dash" => "dash",
        "Warp" => "warp",
        "Emerge" => "emerge",
        "Offering" => "offering",
        "Blitz" => "blitz",
        "Miracle" => "casting.miracle",
        "Storm" => "keyword.storm",
        "Ripple" => "keyword.ripple",
        _ => "",
    }
}

/// Where an ability is printed and its attributed text.
#[derive(Clone)]
struct Printed {
    face: usize,
    ordinal: usize,
    link_group: u32,
    source: String,
    display: SourceDisplay,
}

/// The parts of a body the frame's `AbilityAst` names.
struct BodyFrame {
    targets: Vec<crate::TargetSpec>,
    mode_choice: Option<ModeChoiceSpec>,
}

/// A spell ability: a spell's resolution, or an Aura spell's target.
fn spell(
    printed: Printed,
    mechanic: &str,
    body: NodeBody,
    ruleset: &Ruleset,
) -> Result<CompiledAbility, RulesetError> {
    let resolution_sacrifice = body.controller_sacrifice.clone();
    let additional_costs = body.additional_costs.clone();
    let target_count_cost_increase = body.target_count_cost_increase.clone();
    let variables = body.variables;
    let payment = body.damage_payment;
    let mana_restriction = body.mana_restriction;
    let mut ability = compiled_body(printed, mechanic, body, ruleset, |frame| {
        AbilityAst::SpellEffects(SpellEffectSpec {
            additional_costs,
            targets: frame.targets,
            target_count_cost_increase,
            mode_choice: frame.mode_choice,
            effects: Vec::new(),
            duration: None,
            casting_restriction: None,
            variable_mana_requirement: payment.and_then(|p| p.allowed),
            variable_maximum: variables.maximum,
            variable_definition: variables.definition,
            resolution_payment: None,
            resolution_sacrifice,
            resolution_object_choice: None,
        })
    })?;
    ability
        .spec
        .resolution_mana_spend_restrictions
        .extend(mana_restriction);
    Ok(ability)
}

/// The program that happens in place of an event that a rule of this ability,
/// or an effect of its resolution, replaces.
fn attach_event_body(
    ability: &mut CompiledAbility,
    body: NodeBody,
    ruleset: &Ruleset,
) -> Result<(), RulesetError> {
    let mut program = body.program;
    declare_used(&mut program, ruleset)?;
    crate::compiler::cardpack_ruleset(ruleset, &program)?.verify(&program)?;
    ability.event_body = Some(program);
    ability.tokens.extend(body.tokens);
    Ok(())
}

/// A body's compiled ability: its program, contributions, keywords and
/// modes, in the frame `ast` builds.
fn compiled_body(
    printed: Printed,
    mechanic: &str,
    body: NodeBody,
    ruleset: &Ruleset,
    ast: impl FnOnce(BodyFrame) -> AbilityAst,
) -> Result<CompiledAbility, RulesetError> {
    let NodeBody {
        targets,
        program,
        tokens,
        continuous,
        keywords,
        modes,
        object_choice,
        payment,
        ..
    } = body;
    let (mode_choice, modes) = modes
        .map(|modes| compiled_modes(modes, ruleset))
        .transpose()?
        .unzip();
    for program in &continuous {
        ruleset.verify(program)?;
    }
    let ast = ast(BodyFrame {
        targets,
        mode_choice,
    });
    let mut ability = compiled(printed, mechanic, ast, (program, tokens), ruleset)?;
    // The choice names the cards a library search may find. The catalog
    // reads it from the spec for every kind of ability.
    ability.spec.resolution_object_choice = object_choice.map(|choice| *choice);
    ability.uses_attached_object = body.uses_attached_object;
    ability.named_conjure = body.named_conjure;
    ability.resolution_number_choice = body.number_choice;
    ability.resolution_subgame = body.subgame;
    if let Some(effect_body) = body.effect_body {
        attach_event_body(&mut ability, *effect_body, ruleset)?;
    }
    if ability.resolution_subgame.is_some() {
        ruleset.require_capabilities(&std::collections::BTreeSet::from([
            vizier_rules::Capability::Subgames,
        ]))?;
    }
    // One payment of a casting election takes these parts beside its mana.
    if body.payment_capture.is_some() {
        ability
            .spec
            .additional_costs
            .clone_from(&body.additional_costs);
    }
    ability.payment_capture = body.payment_capture;
    ability.spec.variable_mana_life_gain_bound = body.damage_payment.and_then(|p| p.spent_bound);
    // The catalog reads the payment from the spec for every kind of ability.
    if let Some(payment) = payment {
        ability.spec.resolution_payment = Some(*payment);
    }
    if let Some(branches) = body.payment_branches {
        let (preparation, alternate) = *branches;
        ruleset.verify(&preparation)?;
        ruleset.verify(&alternate)?;
        ability.payment_preparation_program = Some(preparation);
        ability.payment_alternate_program = Some(alternate);
    }
    if let Some(alternate) = body.payment_alternate {
        ruleset.verify(&alternate)?;
        ability.payment_alternate_program = Some(alternate);
    }
    ability.continuous_programs = continuous;
    ability.keywords = keywords;
    ability.modes = modes.unwrap_or_default();
    Ok(ability)
}

/// The catalog's activation for a node-lowered cost and limits.
fn activation_spec(
    activation: NodeActivation,
    mana_ability: bool,
    mana_kinds: Vec<crate::ManaColor>,
) -> ActivationSpec {
    let NodeActivation {
        mana_cost,
        dynamic_mana_cost,
        variable_mana_cost_counter,
        variable_mana_cost_value,
        taps_source,
        untaps_source,
        source_disposition,
        source_counter_cost,
        loyalty_cost,
        additional_costs: _,
        timing,
        conditions,
        condition_program: _,
        cost_adjustment: _,
        graveyard_subtype,
        tracking,
        authority,
        zones,
        x_mana: _,
        x_not_zero: _,
        chosen_cost_objects: _,
    } = activation;
    let mut spec = crate::ability_spec::ordinary_activation(
        crate::ManaCostExpr {
            symbols: Vec::new(),
        },
        taps_source,
    );
    // The catalog names no mana cost for a mana ability without mana in its
    // cost, nor for an ability that removes counters from its source without
    // paying mana, and an empty one for any other ability.
    spec.mana_cost = if loyalty_cost.is_some()
        || matches!(
            dynamic_mana_cost,
            Some(
                crate::ActivationManaCost::AttachedObjectManaCost
                    | crate::ActivationManaCost::SourceObjectManaCost
                    | crate::ActivationManaCost::SourceObjectManaValue
            )
        )
        || mana_ability
        || (source_counter_cost.is_some() && mana_cost.is_none())
    {
        mana_cost
    } else {
        Some(mana_cost.unwrap_or(crate::ManaCostExpr {
            symbols: Vec::new(),
        }))
    };
    spec.dynamic_mana_cost = dynamic_mana_cost;
    spec.variable_mana_cost_counter = variable_mana_cost_counter;
    spec.variable_mana_cost_value = variable_mana_cost_value;
    spec.loyalty_cost = loyalty_cost;
    spec.source_counter_cost = source_counter_cost;
    spec.untaps_source = untaps_source;
    spec.source_disposition = source_disposition;
    spec.mana_ability = mana_ability;
    spec.mana_kind_choices = mana_kinds;
    spec.timing = timing;
    spec.conditions = conditions;
    spec.graveyard_subtype = graveyard_subtype;
    spec.authority = authority;
    spec.active_zones = zones;
    spec.tracking = tracking;
    spec
}

/// The catalog's mode choice and compiled modes. A mode's program is its behavior.
fn compiled_modes(
    mut modes: NodeModes,
    ruleset: &Ruleset,
) -> Result<(ModeChoiceSpec, Vec<CompiledMode>), RulesetError> {
    use super::CastingForm;
    let mut branch = None;
    let (overload, cleave, awaken) = match modes.casting_form {
        Some(CastingForm::Branch(fact)) => {
            branch = Some(fact);
            (None, None, None)
        }
        Some(CastingForm::Overload(cost)) => (Some(cost), None, None),
        Some(CastingForm::Cleave(mana_cost)) => (
            None,
            Some(crate::CleaveCostSpec {
                mana_cost,
                mechanic: "casting.cleave".to_owned(),
            }),
            None,
        ),
        Some(CastingForm::Awaken(spec)) => (None, None, Some(spec)),
        None => (None, None, None),
    };
    if let Some(program) = modes
        .maximum_condition
        .as_ref()
        .and_then(|count| count.program())
    {
        ruleset.verify(program)?;
    }
    let choice = ModeChoiceSpec {
        allow_repetition: modes.allow_repetition,
        minimum: modes.minimum,
        maximum: modes.maximum,
        modes: modes
            .modes
            .iter()
            .map(|mode| ModeSpec {
                targets: mode.targets.clone(),
                effects: Vec::new(),
                duration: None,
            })
            .collect(),
        extension: ModeChoiceExtension {
            branch,
            tokens: if modes.modes.iter().any(|mode| !mode.tokens.is_empty()) {
                modes
                    .modes
                    .iter_mut()
                    .map(|mode| std::mem::take(&mut mode.tokens))
                    .gather()
            } else {
                Vec::new()
            },
            object_choices: if modes.modes.iter().any(|mode| mode.object_choice.is_some()) {
                modes
                    .modes
                    .iter()
                    .map(|mode| mode.object_choice.clone())
                    .collect()
            } else {
                Vec::new()
            },
            choose_on_resolution: modes.decision.on_resolution,
            unchosen: modes.unchosen,
            commander_both: modes.commander_both,
            distinct_players: modes.distinct_players,
            chooser: modes.decision.chooser,
            maximum_condition: modes.maximum_condition.map(|count| *count),
            overload,
            cleave,
            awaken,
            spree_costs: modes.spree_costs,
            weights: modes.weights,
            entwine: modes.entwine,
            escalate: modes.escalate,
        },
    };
    let compiled = modes
        .modes
        .into_iter()
        .zip(1..)
        .map(|(mut mode, ordinal)| {
            declare_used(&mut mode.program, ruleset)?;
            let verification =
                crate::compiler::cardpack_ruleset(ruleset, &mode.program)?.verify(&mode.program)?;
            for program in &mode.continuous {
                ruleset.verify(program)?;
            }
            Ok(CompiledMode {
                continuous_programs: mode.continuous,
                ordinal,
                targets: mode.targets,
                program: mode.program,
                verification,
            })
        })
        .gather::<Result<Vec<_>, RulesetError>>()?;
    Ok((choice, compiled))
}

/// A body is the work of several owners and compositions, and each declares
/// capabilities by hand. The operations decide the list here.
fn declare_used(program: &mut Program, ruleset: &Ruleset) -> Result<(), RulesetError> {
    program.required_capabilities =
        vizier_rules::used_capabilities(program, ruleset.native_registry())
            .map_err(RulesetError::Verification)?;
    Ok(())
}

fn compiled(
    Printed {
        face,
        ordinal,
        link_group: _,
        source,
        display,
    }: Printed,
    mechanic: &str,
    ast: AbilityAst,
    (mut program, tokens): (Program, Vec<crate::TokenSpec>),
    ruleset: &Ruleset,
) -> Result<CompiledAbility, RulesetError> {
    declare_used(&mut program, ruleset)?;
    let verification = crate::compiler::cardpack_ruleset(ruleset, &program)?.verify(&program)?;
    let spec = AbilitySpec::from_ast(&ast);
    // An intervening "if" the catalog cannot name as a flag is a program
    // the engine runs as the event happens and as the ability resolves
    // (rule 603.4).
    let condition_program = crate::compiler_trigger_condition::program(&spec);
    if let Some(condition) = &condition_program {
        ruleset.verify(condition)?;
    }
    Ok(CompiledAbility {
        face_index: u32::try_from(face).expect("face index fits u32"),
        ordinal: u32::try_from(ordinal).expect("ability ordinal fits u32"),
        intrinsic: true,
        class_level: None,
        solved: false,
        level_range: None,
        source,
        syntax_origin: None,
        x_not_zero: false,
        chosen_cost_objects: None,
        context_syntax: Vec::new(),
        syntax_form: mechanic.to_owned(),
        mechanic_id: mechanic.to_owned(),
        link: None,
        spec,
        ast,
        program,
        condition_program,
        activation_cost_adjustment: None,
        activation_mana_colors_among: None,
        static_value: None,
        payment_preparation_program: None,
        payment_alternate_program: None,
        event_body: None,
        continuous_programs: Vec::new(),
        verification,
        modes: Vec::new(),
        display: Some(display),
        tokens,
        keywords: Vec::new(),
        trigger_captures: None,
        payment_capture: None,
        entry_subtype: None,
        trigger_optional: false,
        resolves_with_illegal_targets: false,
        uses_attached_object: false,
        resolution_number_choice: None,
        resolution_subgame: None,
        static_selector: None,
        static_condition: None,
        named_conjure: Vec::new(),
        rampage: false,
    })
}
