//! Owner of `ir::TokenRecipe::Copy`: tokens that copy an object (rule 707).
//! One proposal reads the object as the instruction resolves, or its last
//! known information (rule 608.2h). The token definition holds the
//! exceptions to the copied values (rule 707.9).
#![forbid(clippy::wildcard_enum_match_arm)]

use crate::gather::Gather as _;

use oracle_ir_grammar::model::ir;
use vizier_content_magic::token_copy_program::CopyChange;
use vizier_rules::{Capability, Operation, ProposalKind, QueryKind, Register, ValueType};

use super::super::bindings::{Resolution, Scope};
use super::super::context::{Host, Lowered, Lowering, NodeCapability};
use super::super::{card_choice, choose, objects, players, vocabulary};
use crate::{GrantedKeyword, PermanentType, TokenSpec};

#[path = "copy_defenders.rs"]
mod defenders;
pub(in crate::oracle_node) use defenders::by_defender;

/// How the creating instruction puts the tokens onto the battlefield.
#[derive(Clone, Copy)]
pub(super) struct Entry {
    pub tapped: bool,
    pub attacking: bool,
    /// The instruction puts counters on the tokens as they enter.
    pub counted: bool,
}

pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    players: &ir::PlayerSet,
    token: &ir::TokenSpec,
    entry: Entry,
    object: &ir::ObjectRef,
    exceptions: &[ir::CopyException],
) -> Lowered<()> {
    if !matches!(token.words, ir::TokenWords::CreatingEffect) {
        return Err(lowering.refuse(
            "TokenRecipe",
            &token.recipe,
            NodeCapability::Engine("token copy that names no creating effect"),
        ));
    }
    let single = matches!(token.amount, ir::Expr::Constant(1)) && !entry.tapped && !entry.attacking;
    if single && deployed_receipt(lowering, scope, players, object, exceptions) {
        return Ok(());
    }
    let first_instruction = scope.emitter.body_is_empty();
    // "The exiled card" and "that card" name what another instruction or
    // ability holds. Each card that it holds is copied (rule 607.3).
    let attacking_card = attacking_exiled_card(scope, players, token, entry, object);
    // Do not fall back to a sole-object query for this move: that would
    // bypass the bound on attacking creations or read an earlier incarnation.
    if entry.attacking
        && !attacking_card
        && matches!(object, ir::ObjectRef::Result { result, .. }
            if scope.transition_producers.contains(&result.0))
    {
        return Err(lowering.refuse(
            "ObjectRef",
            object,
            NodeCapability::Engine("attacking copy of this exiled result"),
        ));
    }
    let held = matches!(
        object,
        ir::ObjectRef::Query { .. } | ir::ObjectRef::Result { .. } | ir::ObjectRef::Earlier { .. }
    ) && (!entry.attacking || attacking_card);
    // An object that a cost took is gone, so the copy reads it as it last
    // was. A target value of it would name nothing (rule 608.2h).
    let paid = super::super::payment_input::object(scope, object);
    let copied = if let Some(paid) = paid {
        Ok(Copied::Object(paid))
    } else if held {
        let objects = ir::ObjectSet::One(object.clone());
        match objects::lower_objects(lowering, scope, &objects)? {
            objects::Objects::One(card) if card.value_type == ValueType::Target => {
                Ok(Copied::Target(card))
            }
            objects::Objects::One(card) => Ok(Copied::Object(card)),
            objects::Objects::Set(set, _) => {
                return each_of(
                    lowering,
                    scope,
                    players,
                    token,
                    entry,
                    (set, attacking_card),
                    exceptions,
                );
            }
        }
    } else {
        copied_object(lowering, scope, object)
    };
    let mut spec = crate::compiler_token_copy::creature_copy_token();
    // The definition only stands in until the copy state replaces it. A
    // noncreature source keeps its deployed placeholder.
    if objects::is_source(scope, object) {
        if lowering.source_creature {
            spec.self_reference_is_creature = true;
        } else {
            spec.permanent_types = vec![PermanentType::Artifact];
        }
    }
    let links = lowering.field("exceptions", |lowering| {
        lower_exceptions(lowering, Some(scope), &mut spec, exceptions)
    });
    let definition = scope.emitter.parameter(ValueType::Definition);
    let visited = lowering.field("players", |lowering| {
        players::visited_players(lowering, scope, players)
    });
    let (copied, (links, size), visited) = (copied?, links?, visited?);
    let single_player = match visited {
        players::Visited::One(player) => Some(player),
        players::Visited::LegalTarget(_) | players::Visited::Each(_) => None,
    };
    // A sole copy of the first target by the ability's controller keeps the
    // canonical three-operand program, which other owners match exactly.
    let canonical = match (copied, single_player) {
        (Copied::Target(target), Some(_))
            if single
                && !entry.counted
                && first_instruction
                && exceptions.is_empty()
                && matches!(
                    object,
                    ir::ObjectRef::Target {
                        slot: ir::TargetSlot(0),
                        index: 0
                    }
                )
                && scope.bindings.single_permanent_target()
                && matches!(
                    players,
                    ir::PlayerSet::One(ir::PlayerRef::AbilityController)
                ) =>
        {
            Some(target)
        }
        (Copied::Target(_) | Copied::Object(_), _) => None,
    };
    if let Some(player) = single_player {
        let inputs = if let Some(target) = canonical {
            vec![target, definition, player]
        } else {
            let object = copied_register(scope, copied);
            let count = lowering.field("amount", |lowering| {
                super::count(lowering, scope, &token.amount)
            })?;
            let mut inputs = vec![object, definition, player, count];
            push_entry_flags(scope, entry, size, &mut inputs);
            inputs
        };
        insert_links(lowering, token, &spec, links)?;
        scope.tokens.push(spec);
        scope.emitter.require(Capability::CreateTokenProposal);
        super::created::record(scope, &inputs);
        scope.emitter.push(Operation::ProposeEvent {
            kind: ProposalKind::CreateTokenCopy,
            inputs,
        });
        return Ok(());
    }
    let object = copied_register(scope, copied);
    let count = lowering.field("amount", |lowering| {
        super::count(lowering, scope, &token.amount)
    })?;
    let mut flags = Vec::new();
    push_entry_flags(scope, entry, size, &mut flags);
    insert_links(lowering, token, &spec, links)?;
    scope.tokens.push(spec);
    scope.emitter.require(Capability::CreateTokenProposal);
    players::each_player(
        scope,
        visited,
        players::Timing::TurnOrder,
        |scope, player| {
            let mut inputs = vec![object, definition, player, count];
            inputs.extend_from_slice(&flags);
            scope.emitter.push(Operation::ProposeEvent {
                kind: ProposalKind::CreateTokenCopy,
                inputs,
            });
        },
    );
    Ok(())
}

/// An announced card has one successor, unlike a permanent that can split.
/// `transition_producers` is set only by the face-up exile owner. The pending
/// move's target must be the announced card, not a selection or a permanent.
fn attacking_exiled_card(
    scope: &Scope,
    players: &ir::PlayerSet,
    token: &ir::TokenSpec,
    entry: Entry,
    object: &ir::ObjectRef,
) -> bool {
    entry.attacking
        && matches!(token.amount, ir::Expr::Constant(1))
        && matches!(
            players,
            ir::PlayerSet::One(ir::PlayerRef::AbilityController)
        )
        && matches!(object, ir::ObjectRef::Result {
            result, index: 0, phase: ir::ObjectPhase::After
        } if scope.transition_producers.contains(&result.0)
            && scope.emitter.pending_move_subject(result.0)
                .is_some_and(|target| scope.bindings.card_targets.contains(&target)))
}

fn copied_register(scope: &mut Scope, copied: Copied) -> Register {
    match copied {
        Copied::Object(object) => object,
        Copied::Target(target) => {
            scope.emitter.require(Capability::StateQuery);
            let out = scope.emitter.register(ValueType::Object);
            // Name the permanent before an earlier instruction moves it,
            // so the copy reads it as it last existed (rule 608.2h).
            scope.emitter.read_property(
                target,
                Operation::Query {
                    out,
                    kind: QueryKind::TargetObject,
                    inputs: vec![target],
                },
            );
            out
        }
    }
}

fn push_entry_flags(
    scope: &mut Scope,
    entry: Entry,
    size: Option<[Register; 2]>,
    inputs: &mut Vec<Register>,
) {
    // The fifth input enters the tokens tapped, the sixth attacking.
    let used = if entry.attacking || size.is_some() {
        2
    } else {
        usize::from(entry.tapped)
    };
    for value in [entry.tapped, entry.attacking].into_iter().take(used) {
        let out = scope.emitter.register(ValueType::Bool);
        scope.emitter.push(Operation::ConstBool { out, value });
        inputs.push(out);
    }
    if let Some(size) = size {
        inputs.extend(size);
    }
}

/// A visit creates one ordinary copy of a permanent the visitor controls.
/// Only that domain lets us recover the creator from the gathered object.
/// No permanent changes controller between the choices and the batch.
pub(in crate::oracle_node) fn chosen_by_controller(
    binding: u32,
    body: &ir::Program,
) -> Option<&ir::ObjectSet> {
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::CreateTokens {
                    players: ir::PlayerSet::One(ir::PlayerRef::Bound(creator)),
                    tokens,
                    entry,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let [
        ir::TokenSpec {
            amount: ir::Expr::Constant(1),
            recipe:
                ir::TokenRecipe::CopyOne {
                    objects,
                    exceptions,
                },
            words: ir::TokenWords::CreatingEffect,
        },
    ] = tokens.as_slice()
    else {
        return None;
    };
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter,
    } = objects
    else {
        return None;
    };
    (creator.0 == binding
        && super::super::each_player_choice::controlled_by_visit(filter, binding)
        && exceptions.is_empty()
        && !entry.tapped
        && entry.states.is_empty()
        && entry.counters.is_empty()
        && entry.controller.is_none())
    .then_some(objects)
}

/// Each current controller creates a copy of the permanent they chose.
/// Use one simultaneous block so all the entrants see one another and no
/// later instruction runs until the batch commits (rules 603.6a and 707.2).
pub(in crate::oracle_node) fn create_by_controllers(scope: &mut Scope, collection: Register) {
    use vizier_rules::{IterationAuthority, MAXIMUM_BOUNDED_ITEMS};

    let definition = scope.emitter.parameter(ValueType::Definition);
    scope
        .tokens
        .push(crate::compiler_token_copy::creature_copy_token());
    scope.emitter.require(Capability::CreateTokenProposal);
    let count = scope.emitter.constant(1);
    let item = scope.emitter.register(ValueType::Object);
    scope.emitter.open_block();
    let creator = players::query_player(
        scope,
        QueryKind::Controller,
        Capability::ControllerQuery,
        item,
    );
    scope.emitter.push(Operation::ProposeEvent {
        kind: ProposalKind::CreateTokenCopy,
        inputs: vec![item, definition, creator, count],
    });
    let operations = scope.emitter.close_block();
    scope.emitter.push(Operation::Simultaneous {
        maximum: MAXIMUM_BOUNDED_ITEMS,
        operations: vec![Operation::ForEach {
            collection,
            item,
            maximum: MAXIMUM_BOUNDED_ITEMS,
            authority: IterationAuthority::FiniteCollection,
            operations,
        }],
    });
}

/// Which members of the printed set get a copy.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Members {
    Each,
    /// One member, which the creating player picks as the instruction
    /// resolves (rule 608.2d).
    Chosen,
}

/// One token copy of each object of a set, or of one object chosen from it
/// (rule 707.2). The proposals of the iteration are part of one program, so
/// the tokens enter together (rule 608.2f). The set bounds the work.
pub(super) fn of_set(
    lowering: &mut Lowering,
    scope: &mut Scope,
    players: &ir::PlayerSet,
    token: &ir::TokenSpec,
    entry: Entry,
    (members, objects): (Members, &ir::ObjectSet),
    exceptions: &[ir::CopyException],
) -> Lowered<()> {
    if !matches!(token.words, ir::TokenWords::CreatingEffect) {
        return Err(lowering.refuse(
            "TokenRecipe",
            &token.recipe,
            NodeCapability::Engine("token copy that names no creating effect"),
        ));
    }
    // A set is one proposal. Its members share a combat plan and each
    // entrant chooses a defender (508.4). One copy per member keeps the
    // receipt bounded by the selected set before replacements.
    let attacking_set = entry.attacking
        && members == Members::Each
        && scope.loop_player.is_none()
        && matches!(
            objects,
            ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                kind: ir::ObjectKind::Permanent,
                ..
            }
        );
    if entry.attacking
        && !((members == Members::Chosen || attacking_set)
            && matches!(
                players,
                ir::PlayerSet::One(ir::PlayerRef::AbilityController)
            )
            && matches!(token.amount, ir::Expr::Constant(1)))
    {
        return Err(lowering.refuse(
            "TokenRecipe",
            &token.recipe,
            NodeCapability::Engine("several creations of attacking tokens in one event"),
        ));
    }
    let set = lowering.field("objects", |lowering| match members {
        // Each member of a grouped event is copied, also one that left, as
        // it last existed (rule 608.2h).
        Members::Each => match super::super::event_members::all(lowering, scope, objects) {
            Some(all) => Ok((all, vizier_rules::MAXIMUM_BOUNDED_ITEMS)),
            None => set_of(lowering, scope, objects),
        },
        Members::Chosen => chosen(lowering, scope, players, objects),
    })?;
    each_of(
        lowering,
        scope,
        players,
        token,
        entry,
        (set.0, attacking_set),
        exceptions,
    )
}

/// The creations over a set that is already in a register.
fn each_of(
    lowering: &mut Lowering,
    scope: &mut Scope,
    players: &ir::PlayerSet,
    token: &ir::TokenSpec,
    entry: Entry,
    source: (Register, bool),
    exceptions: &[ir::CopyException],
) -> Lowered<()> {
    let (set, retain_creation) = source;
    let mut spec = crate::compiler_token_copy::creature_copy_token();
    let links = lowering.field("exceptions", |lowering| {
        lower_exceptions(lowering, Some(scope), &mut spec, exceptions)
    });
    let definition = scope.emitter.parameter(ValueType::Definition);
    let visited = lowering.field("players", |lowering| {
        players::visited_players(lowering, scope, players)
    });
    let count = lowering.field("amount", |lowering| {
        super::count(lowering, scope, &token.amount)
    });
    let ((links, size), visited, count) = (links?, visited?, count?);
    insert_links(lowering, token, &spec, links)?;
    scope.tokens.push(spec);
    scope.emitter.require(Capability::CreateTokenProposal);
    let mut flags = Vec::new();
    push_entry_flags(scope, entry, size, &mut flags);
    // One proposal names the whole set, so its tokens enter at one time.
    players::each_player(
        scope,
        visited,
        players::Timing::TurnOrder,
        |scope, player| {
            let mut inputs = vec![set, definition, player, count];
            inputs.extend_from_slice(&flags);
            if retain_creation {
                super::created::record(scope, &inputs);
            }
            scope.emitter.push(Operation::ProposeEvent {
                kind: ProposalKind::CreateTokenCopy,
                inputs,
            });
        },
    );
    Ok(())
}

/// The members of a printed set that names more than one object.
fn set_of(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
) -> Lowered<(Register, u16)> {
    match objects::lower_objects(lowering, scope, objects)? {
        objects::Objects::Set(set, maximum) => Ok((set, maximum)),
        objects::Objects::One(object) => objects::singleton(scope, object)
            .map(|set| (set, 1))
            .ok_or_else(|| {
                lowering.refuse(
                    "ObjectSet",
                    objects,
                    NodeCapability::Engine("copy of one object that no set can hold"),
                )
            }),
    }
}

/// The creating player's choice of one member of the set.
fn chosen(
    lowering: &mut Lowering,
    scope: &mut Scope,
    players: &ir::PlayerSet,
    objects: &ir::ObjectSet,
) -> Lowered<(Register, u16)> {
    // A program retains one chosen set (`Emitter::capture_available`).
    if !scope
        .emitter
        .capture_available(vizier_rules::SELECTED_OBJECTS_CAPTURE)
    {
        return Err(lowering.refuse(
            "ObjectSet",
            objects,
            NodeCapability::Engine("second object choice in one resolution"),
        ));
    }
    let chooser = players::lower_single_player(lowering, scope, players)?;
    let domain = if let Some(cards) = card_choice::domain(objects) {
        // A card domain can be a hand, which only its owner may see.
        if !matches!(
            players,
            ir::PlayerSet::One(ir::PlayerRef::AbilityController)
        ) || card_choice::hand(cards)
            .is_some_and(|(owner, _)| !matches!(owner, ir::PlayerRef::AbilityController))
        {
            return Err(lowering.refuse(
                "ObjectSet",
                objects,
                NodeCapability::Engine("copy of a card that only another player may see"),
            ));
        }
        card_choice::candidates(lowering, scope, cards)?
    } else {
        set_of(lowering, scope, objects)?.0
    };
    Ok((choose::select(scope, chooser, domain, 1, true), 1))
}

fn insert_links(
    lowering: &mut Lowering,
    token: &ir::TokenSpec,
    spec: &TokenSpec,
    links: Links,
) -> Lowered<()> {
    for (ordinal, link) in links {
        lowering
            .token_links
            .insert(spec, ordinal, link)
            .map_err(|detail| {
                lowering.refuse("TokenRecipe", &token.recipe, NodeCapability::Slot(detail))
            })?;
    }
    Ok(())
}

/// The two creations whose receipt a later instruction of the same ability
/// consumes. Neither emits a proposal of its own.
fn deployed_receipt(
    lowering: &Lowering,
    scope: &mut Scope,
    players: &ir::PlayerSet,
    object: &ir::ObjectRef,
    exceptions: &[ir::CopyException],
) -> bool {
    if !matches!(
        players,
        ir::PlayerSet::One(ir::PlayerRef::AbilityController)
    ) || scope.resolution != Resolution::Triggered
        || !scope.whole_step
        || scope.final_step
    {
        return false;
    }
    // The executable copy action takes its creation receipt and delayed
    // move together. Publish only this instruction's independently checked facts.
    if let [
        ir::CopyException::AddAbilities(added),
        ir::CopyException::RemoveAbilities(ir::AbilityPattern::Mechanic(ir::Mechanic::Soulbond)),
    ] = exceptions
        && matches!(added.as_slice(), [ir::Ability::Keyword(ir::Keyword::Haste)])
        && matches!(object, ir::ObjectRef::Source)
        && lowering.source_creature
        && scope.before_delay
        && scope.emitter.program_is_empty()
        && let Some(result) = scope.result.filter(|result| *result != u32::MAX)
    {
        let mut definition = crate::compiler_token_copy::creature_copy_token();
        definition.self_reference_is_creature = true;
        definition.keywords.push(GrantedKeyword::Haste);
        scope.tokens.push(definition);
        scope.copy_creation = Some((result, GrantedKeyword::Haste));
        return true;
    }
    // This creation has a deployed staged consumer: it commits the copy
    // before evaluating a later name-group condition.
    if exceptions.is_empty()
        && lowering.host == Some(Host::Typed(PermanentType::Artifact))
        && matches!(object, ir::ObjectRef::AttachedToCurrentOrLastKnown(source)
            if matches!(source.as_ref(), ir::ObjectRef::Source))
        && scope.emitter.body_is_empty()
        && scope.tokens.is_empty()
    {
        let mut definition = crate::compiler_token_copy::creature_copy_token();
        definition.permanent_types = vec![PermanentType::Artifact];
        scope.tokens.push(definition);
        scope.attached_artifact_copy = Some(super::super::bindings::AttachedArtifactCopy);
        return true;
    }
    false
}

/// The object to copy: a validated target, or a reference that keeps last
/// known information.
#[derive(Clone, Copy)]
enum Copied {
    Target(Register),
    Object(Register),
}

/// The object that a reference names, read when the copy is made. A copy of an
/// Aura takes its host as it enters (rule 303.4f).
fn copied_object(
    lowering: &mut Lowering,
    scope: &mut Scope,
    object: &ir::ObjectRef,
) -> Lowered<Copied> {
    if objects::is_source(scope, object) {
        // "When you cast this spell": the source is the spell that the event
        // captured, also after it has left the stack (rule 608.2h).
        if scope.subject_role == super::super::event_subject::Role::OwnCast {
            return Ok(Copied::Object(super::super::stack_target::observed_spell(
                scope,
            )));
        }
        let Some(source) = scope.bindings.source_characteristics(&mut scope.emitter) else {
            return Err(lowering.refuse(
                "ObjectRef",
                object,
                NodeCapability::Engine("the source as an object in this frame"),
            ));
        };
        if scope.bindings.source_departed()
            && scope
                .emitter
                .capture_available(super::super::emit::EXPLICIT_SOURCE.tag)
        {
            scope.emitter.capture_source(source);
        }
        return Ok(Copied::Object(source));
    }
    if matches!(object, ir::ObjectRef::Target { .. }) {
        let target = objects::lower_object(lowering, scope, object)?;
        if target.value_type != ValueType::Target {
            return Err(lowering.refuse(
                "ObjectRef",
                object,
                NodeCapability::Engine("copy of a target that is not announced"),
            ));
        }
        return Ok(Copied::Target(target));
    }
    // Copying reads the card as it last existed if it has left the zone
    // where the discard put it (608.2h). Moving it would require a live card.
    if matches!(object, ir::ObjectRef::Discarded) && scope.discarded_card.is_some() {
        return Ok(Copied::Object(super::super::event_successor::parameter(
            scope,
        )));
    }
    if matches!(object, ir::ObjectRef::EventSubject) {
        return super::super::object_refs::event_object(scope, object)
            .map(Copied::Object)
            .ok_or_else(|| {
                lowering.refuse(
                    "ObjectRef",
                    object,
                    NodeCapability::Engine("no record of the event's object in this frame"),
                )
            });
    }
    if let ir::ObjectRef::AttachedTo(attachment)
    | ir::ObjectRef::AttachedToCurrentOrLastKnown(attachment) = object
    {
        return super::super::attachment::attached_host_object(lowering, scope, object, attachment)
            .map(Copied::Object);
    }
    // Every other reference means what it means to any instruction, and its
    // owner names what a frame lacks for it.
    let named = objects::lower_object(lowering, scope, object)?;
    if named.value_type == ValueType::Target {
        Ok(Copied::Target(named))
    } else if named.value_type == ValueType::Object {
        Ok(Copied::Object(named))
    } else {
        Err(lowering.refuse(
            "ObjectRef",
            object,
            NodeCapability::Engine("copy of an object that this reference does not give"),
        ))
    }
}

pub(in crate::oracle_node) type Links = Vec<(usize, super::token_links::TokenAbility)>;

/// The exceptions as one list of typed changes. Each change takes its values
/// from the field of the definition that it names, so a combination needs no
/// variant of its own. An exception that the definition cannot hold refuses.
/// Token copies and entry copies both lower their exceptions here.
pub(in crate::oracle_node) fn apply_exceptions(
    lowering: &mut Lowering,
    spec: &mut TokenSpec,
    exceptions: &[ir::CopyException],
) -> Lowered<Links> {
    lower_exceptions(lowering, None, spec, exceptions).map(|(links, _)| links)
}

/// Only a creation proposal has resolution registers. Keep other copies
/// confined to exceptions their definition can supply on its own.
fn lower_exceptions(
    lowering: &mut Lowering,
    mut scope: Option<&mut Scope>,
    spec: &mut TokenSpec,
    exceptions: &[ir::CopyException],
) -> Lowered<(Links, Option<[Register; 2]>)> {
    let mut size = None;
    let mut links = Vec::new();
    // "It has haste and dethrone" can name each ability in an exception of
    // its own. Together they are one change of the copy.
    let mut added = Vec::new();
    for exception in exceptions {
        if let ir::CopyException::AddAbilities(abilities) = exception {
            added.extend(abilities.iter().cloned());
        } else {
            apply_exception(
                lowering,
                spec,
                &mut links,
                exception,
                scope.as_deref_mut(),
                &mut size,
            )?;
        }
    }
    if !added.is_empty() {
        let added = ir::CopyException::AddAbilities(added);
        apply_exception(lowering, spec, &mut links, &added, None, &mut size)?;
    }
    // "It's a Dinosaur creature" names a card type that a change that sets
    // the card types names too. Setting them says all of it (rule 205.1a).
    if spec.copy_changes.contains(&CopyChange::SetCardTypes)
        && exceptions
            .iter()
            .all(|exception| !matches!(exception, ir::CopyException::AddCardTypes(_)))
    {
        spec.copy_changes
            .retain(|change| *change != CopyChange::AddCardTypes);
    }
    // One change for each field of the definition.
    spec.copy_changes.sort_unstable();
    let shared = spec
        .copy_changes
        .windows(2)
        .any(|pair| field(pair[0]) == field(pair[1]));
    if shared {
        return Err(lowering.refuse(
            "CopyException",
            &exceptions,
            NodeCapability::Engine("two copy exceptions that change one value"),
        ));
    }
    Ok((links, size))
}

/// The exceptions of a copy that is not a token, as the changes of one
/// definition. `node` owns the exceptions.
pub(in crate::oracle_node) fn exception_definition<N: serde::Serialize>(
    lowering: &mut Lowering,
    form: &'static str,
    node: &N,
    exceptions: &[ir::CopyException],
) -> Lowered<TokenSpec> {
    let mut definition = crate::compiler_token_copy::creature_copy_token();
    definition.self_reference_is_creature = lowering.source_creature;
    let links = apply_exceptions(lowering, &mut definition, exceptions)?;
    for (ordinal, link) in links {
        lowering
            .token_links
            .insert(&definition, ordinal, link)
            .map_err(|detail| lowering.refuse(form, node, NodeCapability::Slot(detail)))?;
    }
    Ok(definition)
}

/// The definition field that a change reads.
fn field(change: CopyChange) -> u8 {
    match change {
        CopyChange::RemoveSupertypes | CopyChange::AddSupertypes => 0,
        CopyChange::SetCardTypes | CopyChange::AddCardTypes => 1,
        CopyChange::SetCreatureTypes
        | CopyChange::AddCreatureTypes
        | CopyChange::SetArtifactTypes => 2,
        CopyChange::SetColors | CopyChange::AddColors => 3,
        CopyChange::SetPowerToughness => 4,
        CopyChange::AddAbilities => 5,
        CopyChange::SetName => 6,
    }
}

fn apply_exception(
    lowering: &mut Lowering,
    spec: &mut TokenSpec,
    links: &mut Links,
    exception: &ir::CopyException,
    scope: Option<&mut Scope>,
    size: &mut Option<[Register; 2]>,
) -> Lowered<()> {
    use ir::CopyException as E;
    match exception {
        E::RemoveSupertypes(kinds) | E::AddSupertypes(kinds) => {
            spec.supertypes = lowering
                .each("supertypes", kinds, vocabulary::token_supertype)?
                .into_iter()
                .map(str::to_owned)
                .gather();
            spec.copy_changes
                .push(if matches!(exception, E::RemoveSupertypes(_)) {
                    CopyChange::RemoveSupertypes
                } else {
                    CopyChange::AddSupertypes
                });
        }
        // "It's an artifact and it loses all other card types" (205.1a).
        E::SetCardTypes(kinds) => {
            spec.permanent_types = card_types(lowering, kinds)?;
            spec.copy_changes.push(CopyChange::SetCardTypes);
        }
        E::AddCardTypes(kinds) => {
            spec.permanent_types = card_types(lowering, kinds)?;
            spec.copy_changes.push(CopyChange::AddCardTypes);
        }
        // "It's a Frog" names creature types, which replace only the copied
        // creature types (205.1a). A replaced card type has no change here.
        E::SetTypes {
            card_types: kinds,
            subtypes,
        } if matches!(
            kinds.as_slice(),
            [oracle_ir_grammar::model::mtg_types::CardType::Creature]
        ) =>
        {
            spec.permanent_types = vec![PermanentType::Creature];
            spec.subtypes = creature_types(lowering, subtypes)?;
            spec.copy_changes
                .extend([CopyChange::AddCardTypes, CopyChange::SetCreatureTypes]);
        }
        // Only the creature types change. Other subtypes and every
        // copied card type stay in place (rules 205.1a and 707.9).
        E::Subtypes(ir::SubtypeEdit::Replace(ir::SubtypeReplacement::Creature(types))) => {
            if types.is_empty() {
                return Err(gap(lowering, exception, "copy that clears creature types"));
            }
            spec.subtypes = lowering.each("subtypes", types, |lowering, kind| {
                vocabulary::registered_creature_name(kind)
                    .map(str::to_owned)
                    .ok_or_else(|| lowering.refuse("CreatureType", kind, NodeCapability::Lowering))
            })?;
            spec.copy_changes.push(CopyChange::SetCreatureTypes);
        }
        E::Subtypes(ir::SubtypeEdit::Add(subtypes)) => {
            spec.subtypes = added_subtypes(lowering, subtypes)?;
            spec.copy_changes.push(CopyChange::AddCreatureTypes);
        }
        E::Colors {
            mode,
            colors: ir::CopyColors::Listed(colors),
        } => {
            spec.colors = lowering
                .each("colors", colors, vocabulary::color)?
                .into_iter()
                .flatten()
                .gather();
            spec.copy_changes.push(match mode {
                ir::ChangeMode::Set => CopyChange::SetColors,
                ir::ChangeMode::Add => CopyChange::AddColors,
            });
        }
        // The printed name replaces the copied name (707.9b).
        E::SetName(name) => {
            spec.name.clone_from(name);
            spec.copy_changes.push(CopyChange::SetName);
        }
        E::SetPowerToughness {
            power: ir::Expr::Constant(power),
            toughness: ir::Expr::Constant(toughness),
        } => {
            spec.power = *power;
            spec.toughness = *toughness;
            spec.copy_changes.push(CopyChange::SetPowerToughness);
        }
        E::AddAbilities(added) => {
            // The copy keeps its copied card types, which this scope does
            // not know. A token copy of this kind is read as a creature.
            let face = super::abilities::Face {
                aura: None,
                name: "",
                card_types: &[oracle_ir_grammar::model::mtg_types::CardType::Creature],
                subtypes: &[],
            };
            let granted = super::abilities::lower(lowering, face, added)?;
            spec.keywords = granted.keywords;
            spec.abilities = granted.abilities;
            spec.ability_identities = granted.identities;
            links.extend(granted.links);
            spec.copy_changes.push(CopyChange::AddAbilities);
        }
        E::SetPowerToughness { power, toughness } => {
            let Some(scope) = scope else {
                return Err(gap(
                    lowering,
                    exception,
                    "copy with a computed power or toughness",
                ));
            };
            // The signed values belong to one creation event (107.1b,
            // 608.2h, 707.9b). Evaluate each exactly once for the batch.
            let power = lowering.field("power", |lowering| {
                super::values::lower_int(lowering, scope, power)
            })?;
            let toughness = lowering.field("toughness", |lowering| {
                super::values::lower_int(lowering, scope, toughness)
            })?;
            *size = Some([power, toughness]);
            spec.size_at_creation = [true; 2];
            spec.copy_changes.push(CopyChange::SetPowerToughness);
        }
        E::SetTypes { .. } => {
            return Err(gap(
                lowering,
                exception,
                "copy that sets card types and subtypes of another kind",
            ));
        }
        // "It's a Food artifact": the artifact types replace the copied
        // artifact types (205.1a).
        E::Subtypes(ir::SubtypeEdit::Replace(ir::SubtypeReplacement::Artifact(types))) => {
            spec.subtypes = artifact_types(lowering, types)?;
            spec.copy_changes.push(CopyChange::SetArtifactTypes);
        }
        E::Subtypes(
            ir::SubtypeEdit::Remove(_)
            | ir::SubtypeEdit::Clear(_)
            | ir::SubtypeEdit::Replace(
                ir::SubtypeReplacement::Land(_) | ir::SubtypeReplacement::Enchantment(_),
            ),
        )
        | E::MergeTypeline => {
            return Err(gap(
                lowering,
                exception,
                "copy that removes or replaces subtypes",
            ));
        }
        E::Colors {
            colors:
                ir::CopyColors::ChosenColor | ir::CopyColors::ChosenColors | ir::CopyColors::ManaFrom(_),
            ..
        } => {
            return Err(gap(
                lowering,
                exception,
                "copy with chosen or derived colors",
            ));
        }
        E::KeepColors | E::KeepName | E::KeepPowerToughness => {
            return Err(gap(
                lowering,
                exception,
                "copy that keeps a value of the object that becomes the copy",
            ));
        }
        E::SetLoyalty(_) => {
            return Err(gap(lowering, exception, "copy with a set loyalty"));
        }
        E::RemoveManaCost => {
            return Err(gap(lowering, exception, "copy without a mana cost"));
        }
        E::AddCurrentAbility | E::AddChosenAbilities | E::AddAbilitiesFrom { .. } => {
            return Err(gap(
                lowering,
                exception,
                "copy that gains this, chosen or other objects' abilities",
            ));
        }
        E::AddAbilityIfAbsent { .. } => {
            return Err(gap(
                lowering,
                exception,
                "copy ability that depends on the copied abilities",
            ));
        }
        E::RemoveAbilities(_) | E::RemoveCurrentAbility => {
            return Err(gap(lowering, exception, "copy that loses abilities"));
        }
        E::IfPermanentSpell(_) => {
            return Err(gap(
                lowering,
                exception,
                "copy exception for a permanent spell only",
            ));
        }
    }
    Ok(())
}

/// Refuse an exception that no change of the copiable values expresses.
fn gap(
    lowering: &mut Lowering,
    exception: &ir::CopyException,
    name: &'static str,
) -> super::super::context::Refused {
    lowering.refuse("CopyException", exception, NodeCapability::Engine(name))
}

fn card_types(
    lowering: &mut Lowering,
    kinds: &[oracle_ir_grammar::model::mtg_types::CardType],
) -> Lowered<Vec<PermanentType>> {
    lowering.each("card_types", kinds, |lowering, kind| {
        vocabulary::permanent_type(kind)
            .ok_or_else(|| lowering.refuse("CardType", kind, NodeCapability::Lowering))
    })
}

fn artifact_types(
    lowering: &mut Lowering,
    types: &[oracle_ir_grammar::model::mtg_types::ArtifactType],
) -> Lowered<Vec<String>> {
    lowering.each("subtypes", types, |lowering, kind| {
        serde_json::to_value(kind)
            .ok()
            .and_then(|value| value.as_str().map(str::to_owned))
            .filter(|name| {
                vizier_content_magic::noncreature_subtype_card_type(name)
                    == Some(PermanentType::Artifact)
            })
            .ok_or_else(|| lowering.refuse("SubType", kind, NodeCapability::Lowering))
    })
}

/// "In addition to its other types" may name a type of any card type that
/// the copy has (rule 205.1b).
fn added_subtypes(
    lowering: &mut Lowering,
    subtypes: &[oracle_ir_grammar::model::mtg_types::SubType],
) -> Lowered<Vec<String>> {
    Ok(lowering
        .each(
            "subtypes",
            subtypes,
            |lowering, kind| match vocabulary::permanent_subtype_name(kind) {
                Some(name) => Ok(name),
                None => vocabulary::creature_type(lowering, kind),
            },
        )?
        .into_iter()
        .map(str::to_owned)
        .gather())
}

fn creature_types(
    lowering: &mut Lowering,
    subtypes: &[oracle_ir_grammar::model::mtg_types::SubType],
) -> Lowered<Vec<String>> {
    // A copy change that sets types sets creature types (rule 205.1a).
    Ok(lowering
        .each("subtypes", subtypes, |lowering, kind| {
            if vocabulary::creature_type_name(kind).is_none()
                && vocabulary::permanent_subtype_name(kind).is_some()
            {
                return Err(lowering.refuse(
                    "SubType",
                    kind,
                    NodeCapability::Engine("copy that adds a subtype of another card type"),
                ));
            }
            vocabulary::creature_type(lowering, kind)
        })?
        .into_iter()
        .map(str::to_owned)
        .gather())
}

#[cfg(test)]
#[path = "copy_set_receipt_tests.rs"]
mod set_receipt_tests;

#[cfg(test)]
#[path = "copy_exiled_attacker_tests.rs"]
mod exiled_attacker_tests;
