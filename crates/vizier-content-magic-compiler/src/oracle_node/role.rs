//! Attached Roles share one checked token definition and one entry action
//! per legal target (rules 111.10 and 608.2b).
use super::bindings::Scope;
use super::context::{Lowered, Lowering};
use super::objects::Objects;
use crate::PermanentType;
use oracle_ir_grammar::model::{
    ir,
    mtg_types::{CardType, SubType},
};
use vizier_rules::{ActionKind, Capability, IterationAuthority, Operation, ValueType};

pub(super) fn for_each_target(
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    binding: &ir::LoopBinding,
    body: &ir::Program,
) -> Option<()> {
    let ir::ObjectSet::Targets(slot) = objects else {
        return None;
    };
    let group = scope.bindings.group(slot.0)?;
    if !group.permanent || !scope.tokens.is_empty() {
        return None;
    }
    let (definition, attached) = attached_role(single_operation(body)?)?;
    if !matches!(attached,ir::ObjectRef::Bound(id) if id.0 == binding.0) {
        return None;
    }

    emit_group(scope, group, definition)
}

pub(super) fn to_target(scope: &mut Scope, operation: &ir::Operation) -> Option<()> {
    let (definition, ir::ObjectRef::Target { slot, index: 0 }) = attached_role(operation)? else {
        return None;
    };
    if let Some(group) = scope.bindings.group(slot.0) {
        if group.maximum != 1 || !group.permanent || !scope.tokens.is_empty() {
            return None;
        }
        return emit_group(scope, group, definition);
    }
    let target = scope.bindings.target(slot.0, 0)?;
    if !target.permanent || !scope.tokens.is_empty() {
        return None;
    }
    record_role(scope, definition)?;
    let definition = scope.emitter.parameter(ValueType::Definition);
    let controller = scope.controller();
    super::operation::apply(
        scope,
        ActionKind::TokenCreationAttached,
        vec![target.register, definition, controller],
        1,
    );
    Some(())
}

/// A source attachment is not an announced target. Read its incarnation
/// without validating the whole program: a departed host prevents this
/// attachment, but must not cancel independent instructions.
pub(super) fn to_attached(scope: &mut Scope, operation: &ir::Operation) -> Option<()> {
    let (definition, attached) = attached_role(operation)?;
    if !matches!(attached, ir::ObjectRef::Source) {
        return to_target(scope, operation);
    }
    if !scope.tokens.is_empty() || role_name(definition).is_none() {
        return None;
    }
    let source = scope.source_object()?;
    record_role(scope, definition)?;
    let target = super::objects::as_target(scope, source);
    let definition = scope.emitter.parameter(ValueType::Definition);
    let controller = scope.controller();
    super::operation::apply(
        scope,
        ActionKind::TokenCreationAttached,
        vec![target, definition, controller],
        1,
    );
    Some(())
}

/// A Role whose host is another object that the ordinary object owner
/// reads, such as what an earlier instruction returned (rule 303.7).
pub(super) fn to_object(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Option<Lowered<()>> {
    let (definition, host) = attached_role(operation)?;
    // A target names the object that was announced, which `to_target` reads.
    // A target card in another zone is not the permanent that it becomes
    // (rule 400.7).
    if matches!(host, ir::ObjectRef::Target { .. })
        || !scope.tokens.is_empty()
        || role_name(definition)
            .and_then(crate::compiler_role_token::role)
            .is_none()
    {
        return None;
    }
    let host = ir::ObjectSet::One(host.clone());
    record_role(scope, definition)?;
    Some(attach_each(lowering, scope, "entry", &host))
}

/// "Create an Aura token attached to it": the definition that the instruction
/// describes enters attached to the permanent that the instruction names. A
/// token that cannot enchant that permanent is not created (rule 303.4i).
pub(super) fn aura(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Option<Lowered<()>> {
    let (definition, host, _) = attached_token(operation)?;
    if !scope.tokens.is_empty() {
        return None;
    }
    let types = enchanted_types(definition)?;
    let host = ir::ObjectSet::One(host.clone());
    Some(
        record_aura(lowering, scope, definition, &types)
            .and_then(|()| attach_each(lowering, scope, "entry", &host)),
    )
}

/// The card types of the permanents that an Aura token can enchant, when no
/// Role recipe describes the token and its enchant ability names only card
/// types. The engine tests a new token against those only.
fn enchanted_types(definition: &ir::TokenDefinition) -> Option<Vec<PermanentType>> {
    use ir::ObjectFilter as Filter;
    let aura = |wanted: fn(&SubType) -> bool| definition.subtypes.iter().any(wanted);
    if !aura(|kind| matches!(kind, SubType::Aura)) || aura(|kind| matches!(kind, SubType::Role)) {
        return None;
    }
    let mut enchants = definition.abilities.iter().filter_map(|ability| {
        if let ir::Ability::Enchant {
            hosts: ir::EnchantHosts::Permanents(filter),
        } = ability
        {
            Some(filter)
        } else {
            None
        }
    });
    let filter = enchants.next().filter(|_| enchants.next().is_none())?;
    let parts = if let Filter::AnyOf(parts) = filter {
        parts.as_slice()
    } else {
        std::slice::from_ref(filter)
    };
    parts
        .iter()
        .map(|part| {
            if let Filter::CardType(kind) = part {
                super::vocabulary::permanent_type(kind)
            } else {
                None
            }
        })
        .collect()
}

fn record_aura(
    lowering: &mut Lowering,
    scope: &mut Scope,
    definition: &ir::TokenDefinition,
    types: &[PermanentType],
) -> Lowered<()> {
    let token = super::tokens::defined_aura(lowering, definition, types)?;
    scope.tokens.push(token);
    Ok(())
}

/// "For each creature, create a Role token attached to that creature": one
/// attachment for each object of the set (rule 303.7). The instruction is the
/// whole program, so no earlier effect can change the set before it commits.
pub(super) fn for_each_object(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    binding: &ir::LoopBinding,
    body: &ir::Program,
) -> Option<Lowered<()>> {
    let (definition, attached) = attached_role(single_operation(body)?)?;
    if !matches!(attached, ir::ObjectRef::Bound(id) if id.0 == binding.0)
        || !super::player_loop::last(scope)
    {
        return None;
    }
    if let Some(types) = enchanted_types(definition) {
        return Some(
            record_aura(lowering, scope, definition, &types)
                .and_then(|()| attach_each(lowering, scope, "objects", objects)),
        );
    }
    role_name(definition).and_then(crate::compiler_role_token::role)?;
    record_role(scope, definition)?;
    Some(attach_each(lowering, scope, "objects", objects))
}

/// Create the recorded token attached to each host.
fn attach_each(
    lowering: &mut Lowering,
    scope: &mut Scope,
    field: &'static str,
    hosts: &ir::ObjectSet,
) -> Lowered<()> {
    let hosts = lowering.field(field, |lowering| {
        super::objects::lower_objects(lowering, scope, hosts)
    })?;
    let definition = scope.emitter.parameter(ValueType::Definition);
    let controller = scope.controller();
    let attach = |scope: &mut Scope, host| {
        super::operation::apply(
            scope,
            ActionKind::TokenCreationAttached,
            vec![host, definition, controller],
            1,
        );
    };
    match hosts {
        Objects::One(object) => {
            let host = super::objects::as_target(scope, object);
            attach(scope, host);
            Ok(())
        }
        Objects::Set(set, maximum) => {
            super::objects::for_each_selected(lowering, scope, set, maximum, |_, scope, host| {
                attach(scope, host);
                Ok(())
            })
        }
    }
}

/// Rule 603.12. The creation action binds its host as the source
/// of the follow-up. The second target is chosen on the new trigger.
pub(super) fn reflexive_fight(scope: &mut Scope, program: &ir::Program) -> Option<()> {
    use super::bindings::{Extent, Resolution};
    use ir::{
        Instruction::Effect, ObjectRef::Target, PlayerRef::AbilityController, PlayerSet::One,
        TargetSlot,
    };
    if scope.extent != Extent::Whole
        || scope.resolution != Resolution::Spell
        || !scope.emitter.body_is_empty()
        || scope.scheduled.is_some()
        || !scope.bindings.single_permanent_target()
    {
        return None;
    }
    let [
        Effect {
            operation: creation,
            result,
        },
        Effect {
            operation:
                ir::Operation::ReflexiveTrigger {
                    performed: Some(performed),
                    condition: None,
                    announcement,
                    body,
                },
            ..
        },
    ] = program.instructions.as_slice()
    else {
        return None;
    };
    let [target] = announcement.targets.as_slice() else {
        return None;
    };
    if performed.0 != result.0
        || result.0 == u32::MAX
        || announcement.modes.is_some()
        || target.slot.0 != 1
        || target.chooser.is_some()
        || !target.constraints.is_empty()
        || target.distribute.is_some()
        || target.players.is_some()
        || !matches!(target.count, ir::Count::UpTo(ir::Expr::Constant(1)))
        || !matches!(&target.kind,ir::TargetKind::Object(domain) if domain.kind==ir::ObjectKind::Permanent && domain.zones==[ir::EventZone::Battlefield])
        || !matches!(
            super::targets::creature_refinement(&target.filter),
            Some(ir::ObjectFilter::ControlledBy(ir::PlayerSet::OthersThan(
                AbilityController
            )))
        )
        || !matches!(
            single_operation(body)?,
            ir::Operation::Keyword {
                actor: One(AbilityController),
                action: ir::KeywordAction::Fight {
                    first: Target {
                        slot: TargetSlot(0),
                        index: 0
                    },
                    second: Target {
                        slot: TargetSlot(1),
                        index: 0
                    }
                }
            }
        )
        || !matches!(
            attached_role(creation)?.1,
            Target {
                slot: TargetSlot(0),
                index: 0
            }
        )
    {
        return None;
    }
    let mut spec = super::trigger::spec(
        crate::TriggerEventKind::ZoneChange,
        crate::TriggerSubject::Any,
    );
    spec.to_zone = Some(crate::AbilityZone::Battlefield);
    let mut followup = super::group::triggered(
        spec,
        vec![crate::AbilityZone::Battlefield],
        crate::compiler_fight::source_fight_program(false),
    );
    let super::frame::NodeAbility::Triggered(trigger) = &mut followup else {
        return None;
    };
    let mut target = crate::ability_spec::one(crate::compiler_fight::fight_creature(
        crate::TargetSpecControllerRelation::NotSourceController,
        false,
    ));
    target.minimum = 0;
    trigger.body.targets.push(target);
    to_target(scope, creation)?;
    scope.keyword_actions.insert("Fight");
    scope.scheduled = Some(Box::new(super::group::part(
        followup,
        super::group::PartRole::AttachedFight,
    )));
    Some(())
}

/// A Sorcerer Role grants scry to its host. Attribute that keyword
/// only after checking the full token recipe and attachment binding.
fn record_role(scope: &mut Scope, definition: &ir::TokenDefinition) -> Option<()> {
    let name = role_name(definition)?;
    scope.tokens.push(crate::compiler_role_token::role(name)?);
    scope.keyword_actions.insert("Role token");
    if name == "Sorcerer" {
        scope.keyword_actions.insert("Scry");
    }
    Some(())
}

fn emit_group(
    scope: &mut Scope,
    group: super::bindings::TargetGroup,
    definition: &ir::TokenDefinition,
) -> Option<()> {
    record_role(scope, definition)?;
    let definition = scope.emitter.parameter(ValueType::Definition);
    let controller = scope.controller();
    let item = scope.emitter.register(ValueType::Target);
    scope
        .emitter
        .require(Capability::CoreAction(ActionKind::TokenCreationAttached));
    scope.emitter.require(Capability::CreateTokenProposal);
    scope.emitter.push(Operation::ForEach {
        collection: group.targets,
        item,
        maximum: group.maximum,
        authority: IterationAuthority::FiniteCollection,
        operations: vec![Operation::ApplyAction {
            kind: ActionKind::TokenCreationAttached,
            inputs: vec![item, definition, controller],
            continuation_slot: None,
            item_bound: 1,
        }],
    });
    Some(())
}

fn is_source_death(event: &ir::EventSpec) -> bool {
    use ir::{
        ObjectFilter::{AllOf, OwnedBy, SameObject},
        ObjectRef::Source,
    };
    let ir::EventSpec::ZoneChange {
        from: Some(ir::EventZone::Battlefield),
        to: ir::EventZone::Graveyard,
        objects,
    } = event
    else {
        return false;
    };
    matches!(objects, SameObject(Source))
        || matches!(objects, AllOf(filters)
        if matches!(filters.as_slice(), [OwnedBy(ir::PlayerSet::All), SameObject(Source)]
            | [SameObject(Source), OwnedBy(ir::PlayerSet::All)]))
}

fn single_operation(program: &ir::Program) -> Option<&ir::Operation> {
    let [ir::Instruction::Effect { operation, .. }] = program.instructions.as_slice() else {
        return None;
    };
    Some(operation)
}

fn unannounced(announcement: &ir::Announcement) -> bool {
    announcement.modes.is_none() && announcement.targets.is_empty()
}

pub(crate) fn attached_role(
    operation: &ir::Operation,
) -> Option<(&ir::TokenDefinition, &ir::ObjectRef)> {
    let (definition, host, words) = attached_token(operation)?;
    matches!(words, ir::TokenWords::Rules).then_some((definition, host))
}

/// One untapped token that you create attached to one object, and who
/// describes it.
fn attached_token(
    operation: &ir::Operation,
) -> Option<(&ir::TokenDefinition, &ir::ObjectRef, &ir::TokenWords)> {
    use ir::{Expr::Constant, PlayerRef, PlayerSet};
    let ir::Operation::CreateTokens {
        players: PlayerSet::One(PlayerRef::AbilityController),
        tokens,
        entry:
            ir::BattlefieldArrival {
                controller: None,
                tapped: false,
                counters,
                states,
            },
    } = operation
    else {
        return None;
    };
    let [
        ir::TokenSpec {
            amount: Constant(1),
            words,
            recipe: ir::TokenRecipe::Defined(definition),
        },
    ] = tokens.as_slice()
    else {
        return None;
    };
    let [ir::BattlefieldState::AttachedTo(attachment)] = states.as_slice() else {
        return None;
    };
    counters
        .is_empty()
        .then_some((definition, attachment, words))
}

pub(crate) fn role_name(definition: &ir::TokenDefinition) -> Option<&str> {
    use ir::{
        Ability, Change, EffectSubjects, Expr::Constant, ObjectFilter as Filter, ObjectRef,
        ObjectSet,
    };
    let ir::TokenDefinition {
        name: ir::TokenName::Explicit(name),
        colors,
        chosen_color: false,
        chosen_creature_type: false,
        supertypes,
        card_types,
        subtypes,
        power_toughness: None,
        abilities,
        abilities_of: None,
    } = definition
    else {
        return None;
    };
    if !colors.is_empty()
        || !supertypes.is_empty()
        || !matches!(card_types.as_slice(), [CardType::Enchantment])
        || !matches!(subtypes.as_slice(), [SubType::Aura, SubType::Role])
    {
        return None;
    }
    let [
        Ability::Enchant {
            hosts: ir::EnchantHosts::Permanents(Filter::CardType(CardType::Creature)),
        },
        Ability::Static {
            kind: ir::StaticKind::Ordinary,
            affected: EffectSubjects::Objects(ObjectSet::One(ObjectRef::AttachedTo(source))),
            changes,
        },
        remaining @ ..,
    ] = abilities.as_slice()
    else {
        return None;
    };
    if !matches!(source.as_ref(), ObjectRef::Source) {
        return None;
    }
    let valid = match (name.as_str(), changes.as_slice(), remaining) {
        (
            "Cursed",
            [
                Change::SetBasePowerToughness {
                    power: Some(Constant(1)),
                    toughness: Some(Constant(1)),
                },
            ],
            [],
        )
        | (
            "Monster",
            [
                Change::Pump {
                    power: Constant(1),
                    toughness: Constant(1),
                },
                Change::GrantKeyword(ir::Keyword::Trample),
            ],
            [],
        ) => true,
        (
            "Sorcerer",
            [
                Change::Pump {
                    power: Constant(1),
                    toughness: Constant(1),
                },
                Change::GrantAbility(ability),
            ],
            [],
        ) => role_attack(ability, false),
        ("Young Hero", [Change::GrantAbility(ability)], []) => role_attack(ability, true),
        ("Virtuous", [Change::Pump { power, toughness }], []) => {
            controlled_enchantment_count(power) && controlled_enchantment_count(toughness)
        }
        (
            "Royal",
            [
                Change::Pump {
                    power: Constant(1),
                    toughness: Constant(1),
                },
                Change::GrantKeyword(ir::Keyword::Ward(cost)),
            ],
            [],
        ) => matches!(
            cost.parts.as_slice(),
            [ir::CostPart::Mana(symbols)] if matches!(symbols.as_slice(), [ir::ManaSymbol::Generic(1)])
        ),
        (
            "Wicked",
            [
                Change::Pump {
                    power: Constant(1),
                    toughness: Constant(1),
                },
            ],
            [
                Ability::Triggered {
                    event,
                    announcement,
                    intervening_if: None,
                    body,
                    limits,
                    resolution_exception: None,
                },
            ],
        ) => {
            is_source_death(event)
                && unannounced(announcement)
                && limits.per_turn.is_none()
                && limits.total.is_none()
                && matches!(
                    single_operation(body),
                    Some(ir::Operation::LoseLife {
                        players: ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController),
                        amount: Constant(1)
                    })
                )
        }
        _ => false,
    };
    valid.then_some(name)
}

fn role_attack(ability: &ir::Ability, young_hero: bool) -> bool {
    use ir::{
        Condition, Expr::Constant, ObjectFilter as Filter, ObjectRef, ObjectSet, Operation,
        PlayerRef, PlayerSet,
    };
    let ir::Ability::Triggered {
        event:
            ir::EventSpec::Object {
                event: ir::ObjectEvent::Attacks,
                objects: Filter::SameObject(ObjectRef::Source),
            },
        intervening_if,
        announcement,
        body,
        limits: ir::TriggerLimits {
            total: None,
            per_turn: None,
        },
        resolution_exception: None,
    } = ability
    else {
        return false;
    };
    if !unannounced(announcement) {
        return false;
    }
    match (young_hero, intervening_if, single_operation(body)) {
        (
            false,
            None,
            Some(Operation::Scry {
                players: PlayerSet::One(PlayerRef::AbilityController),
                amount: Constant(1),
            }),
        ) => true,
        (
            true,
            Some(Condition::ObjectMatches {
                object: ObjectRef::Source,
                filter:
                    Filter::Property {
                        property: ir::Property::Toughness,
                        test:
                            ir::NumberTest::Compare {
                                comparison: ir::Comparison::LessOrEqual,
                                value: Constant(3),
                            },
                    },
            }),
            Some(Operation::PutCounters { placements }),
        ) => matches!(
            placements.as_slice(),
            [ir::CounterPlacement {
                recipients: ir::Recipients::Objects(ObjectSet::One(
                    ObjectRef::Source | ObjectRef::EventSubject
                )),
                kind: oracle_ir::counter::CounterKind::PowerToughness(1, 1),
                amount: Constant(1),
                selection: None,
            }]
        ),
        _ => false,
    }
}

fn controlled_enchantment_count(count: &ir::Expr) -> bool {
    use ir::{ObjectFilter as Filter, ObjectSet, PlayerRef, PlayerSet};
    let ir::Expr::CountObjects(objects) = count else {
        return false;
    };
    matches!(objects.as_ref(), ObjectSet::Zone {
        filter: Filter::AllOf(filters), kind: ir::ObjectKind::Permanent,
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
    } if matches!(filters.as_slice(), [Filter::CardType(CardType::Enchantment), Filter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController))]
        | [Filter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController)), Filter::CardType(CardType::Enchantment)]))
}
