//! Ongoing visibility and play permissions on the affected player's
//! current top card (rules 401.5, 611.3, 305.1 and 601.3).
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::{ir, mtg_types::CardType};
use vizier_content_magic::{LookControllers, StaticLookRule, static_look_rule_program};
use vizier_rules::{Program, RestrictionKind};

#[path = "graveyard_permission.rs"]
mod graveyard_permission;

#[path = "play_permission.rs"]
pub(super) mod play_permission;
pub(super) use play_permission::predicate as permission_predicate;

use vizier_rules::StandingSpan;

use super::context::{AbilityOrigin, Lowered, Lowering, NodeCapability};
use super::{objects, vocabulary};
use crate::{PermanentType, compiler_effects::constant_restriction_program};

use super::group::{self, GroupKind, NodeGroup, NodePart, PartRole};
use super::{NodeAbility, NodeStatic, rule_change};

/// "Until you exile another card with [this]": a permission that a later exile
/// by the same object ends. No duration states that, so the permission keeps a
/// program of its own with the move that it follows.
pub(super) fn top_exile_permission(
    lowering: &mut Lowering,
    scope: &mut super::bindings::Scope,
    effect: &super::continuous::Effect<'_>,
) -> Option<Lowered<()>> {
    let result = scope.top_play_move.take()?;
    Some((|| {
        let [
            ir::Change::PlayerRule(ir::PlayerRule::PlayPermission {
                action: ir::CardPlayAction::Either,
                cards,
                origins,
                filter: ir::ObjectFilter::Any,
                terms: None,
                cast_effects: None,
                counter_payment: None,
            }),
        ] = effect.changes
        else {
            return Err(lowering.refuse(
                "Change",
                &effect.changes,
                NodeCapability::Slot("top exile play permission"),
            ));
        };
        let arrivals = matches!(cards, ir::ObjectSet::Transition { result: id, phase: ir::ObjectPhase::After } if id.0 == result)
            || matches!(cards, ir::ObjectSet::One(object) if objects::after_singleton(object, result));
        let until_another = matches!(
            effect.duration,
            ir::Duration::UntilAnotherExiled {
                by: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                with: ir::ObjectRef::Source,
            }
        );
        if !arrivals
            || !until_another
            || !matches!(origins.0.as_slice(), [ir::EventZone::Exile])
            || !matches!(effect.source, ir::ObjectRef::Source)
            || !matches!(
                effect.affected,
                ir::EffectSubjects::Players(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
            )
            || !matches!(effect.evaluation, ir::EffectEvaluation::LiveObjects)
        {
            return Err(lowering.refuse(
                "PlayerRule",
                &effect.changes[0],
                NodeCapability::Slot("bound top exile permission"),
            ));
        }
        let player = scope.controller();
        let kind = vizier_rules::ActionKind::RegisterTopExilePlayGrant;
        for capability in kind.contract().required_capabilities {
            scope.emitter.require(*capability);
        }
        scope
            .emitter
            .require(vizier_rules::Capability::CoreAction(kind));
        scope.emitter.push(vizier_rules::Operation::ApplyAction {
            kind,
            inputs: vec![player],
            continuation_slot: None,
            item_bound: 1,
        });
        Ok(())
    })())
}

/// A resolving effect may grant its controller a spell timing rule. Keep
/// its subject and deadline explicit; this rule does not grant land plays.
pub(super) fn temporary_player_rule(
    lowering: &mut Lowering,
    scope: &mut super::bindings::Scope,
    effect: &super::continuous::Effect<'_>,
) -> Option<Lowered<()>> {
    let [ir::Change::PlayerRule(ir::PlayerRule::SpellTiming { spells, timing })] = effect.changes
    else {
        return None;
    };
    Some((|| {
        let span = if matches!(effect.duration, ir::Duration::EndOfTurn) {
            StandingSpan::ThisTurn
        } else if matches!(
            effect.duration,
            ir::Duration::UntilNextTurn(ir::PlayerRef::AbilityController)
        ) {
            StandingSpan::UntilYourNextTurn
        } else {
            return Err(refused(lowering, effect));
        };
        if !matches!(timing, ir::SpellTiming::Flash) {
            return Err(refused(lowering, effect));
        }
        if !matches!(effect.source, ir::ObjectRef::Source)
            || !matches!(
                effect.affected,
                ir::EffectSubjects::Players(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
            )
            || !matches!(effect.evaluation, ir::EffectEvaluation::LiveObjects)
        {
            return Err(refused(lowering, effect));
        }
        let player = scope.controller();
        if span != StandingSpan::ThisTurn || !matches!(spells, ir::ObjectFilter::Any) {
            // A rule with a description of spells, or one that lasts to the
            // next turn, is a standing spell change (rule 611.2a).
            let (predicate, words) = lowering.field("spells", |lowering| {
                super::next_spell::described(lowering, scope, spells)
            })?;
            let mut inputs = vec![player];
            inputs.extend(words);
            scope.emitter.push(vizier_rules::Operation::ChangeSpell {
                inputs,
                next: Some(vizier_rules::NextSpell {
                    predicate,
                    this_turn: false,
                    standing: Some(vizier_rules::StandingSpells {
                        players: vizier_rules::ProhibitedPlayers::Controller,
                        frequency: vizier_rules::SpellFrequency::Every,
                        origin: None,
                        span,
                    }),
                    origin: None,
                }),
                changes: vec![vizier_rules::SpellChange::AsThoughFlash],
            });
            return Ok(());
        }
        let target = scope.emitter.register(vizier_rules::ValueType::Target);
        scope.emitter.push(vizier_rules::Operation::AsTarget {
            out: target,
            input: player,
        });
        super::continuous::apply_rule(
            scope,
            vizier_rules::CapturedRuleKind::CastSpellsAsThoughFlash,
            target,
            vizier_rules::DurationKind::UntilEndOfTurn,
        );
        Ok(())
    })())
}

fn refused(
    lowering: &mut Lowering,
    effect: &super::continuous::Effect<'_>,
) -> super::context::Refused {
    lowering.refuse(
        "PlayerRule",
        &effect.changes[0],
        NodeCapability::Engine("no timed spell timing rule of this form"),
    )
}

/// The face-down objects of a look rule that is not the top of a library.
fn look_rule(objects: &ir::ObjectSet) -> Option<StaticLookRule> {
    if super::exile_record::zone(objects).is_some_and(|rest| rest.is_empty()) {
        return Some(StaticLookRule::ExiledWithSource);
    }
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: ir::ObjectFilter::AllOf(parts),
    } = objects
    else {
        return None;
    };
    let [first, second] = parts.as_slice() else {
        return None;
    };
    let players = [(first, second), (second, first)]
        .into_iter()
        .find_map(|(kind, control)| {
            if matches!(kind, ir::ObjectFilter::CardType(CardType::Creature))
                && let ir::ObjectFilter::ControlledBy(players) = control
            {
                Some(players)
            } else {
                None
            }
        })?;
    let controllers = if matches!(
        players,
        ir::PlayerSet::OthersThan(ir::PlayerRef::AbilityController)
    ) {
        LookControllers::OtherPlayers
    } else if matches!(
        players,
        ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)
    ) {
        LookControllers::Opponents
    } else {
        return None;
    };
    Some(StaticLookRule::FaceDownCreatures(controllers))
}

enum Access {
    Alternative(super::mechanic_cast::AlternativeCast),
    GraveyardDiscard(vizier_content_magic::GraveyardDiscard),
    Look,
    Reveal,
    Types(u32),
    CastSubtype(&'static str),
    Other(Program),
    Permission(Box<play_permission::StaticPermission>),
}

/// Lower every change once. Preserve separate rights until the face binds
/// printed ordinals. A merged grammar node can own several printed abilities.
pub(super) fn player_rules(
    lowering: &mut Lowering,
    players: &ir::PlayerSet,
    changes: &[ir::Change],
) -> Lowered<NodeAbility> {
    if matches!(players, ir::PlayerSet::All)
        && matches!(
            changes,
            [ir::Change::PlayerRule(ir::PlayerRule::Prohibit(
                ir::PlayerAction::PlayLand {
                    from: None,
                    filter: ir::ObjectFilter::Any
                }
            ))]
        )
    {
        return Ok(restriction(constant_restriction_program(
            Vec::new(),
            RestrictionKind::PlayersCantPlayLands,
        )));
    }
    if let Some(program) =
        super::guarded::untap_limit(players, changes, crate::SourceTapCondition::Any)
    {
        return Ok(restriction(program));
    }
    if let Some(program) = super::player_rule::spell_limit(players, changes) {
        return Ok(restriction(program));
    }
    if let Some(program) = super::player_rule::draw_limit(players, changes) {
        return Ok(restriction(program));
    }
    if let Some(program) = super::attack_cap::demand(players, changes) {
        return Ok(restriction(program));
    }
    if matches!(players, ir::PlayerSet::All)
        && let Some(program) = super::player_rule::prohibited_expansion(changes)
    {
        return Ok(restriction(program));
    }
    let mut look = false;
    let mut reveal = false;
    let mut types = 0;
    let mut separate = false;
    let parts = lowering.each("changes", changes, |lowering, node| {
        if let Some(part) = super::rule_change::ordinal_spell_cost(lowering, players, node) {
            separate = true;
            return part;
        }
        if let Some(part) = super::rule_change::offered_with_parts(lowering, players, node) {
            separate = true;
            return part;
        }
        // A counted change of a spell cost beside another rule keeps its
        // own count.
        if let Some(counted) =
            super::rule_change::counted_spell_cost(lowering, players, std::slice::from_ref(node))
        {
            separate = true;
            return counted.map(|node| group::part(node, PartRole::Printed));
        }
        let access = change(lowering, players, node)?;
        if let Access::Alternative(kind) = access {
            return Ok(group::part(
                NodeAbility::Group(Box::new(NodeGroup {
                    kind: GroupKind::Cast,
                    keyword: "",
                    listed: false,
                    declaration: Some(if kind == super::mechanic_cast::AlternativeCast::Mutate {
                        super::mechanic_cast::NodeDeclaration::MutateGraveyardPermission
                    } else {
                        super::mechanic_cast::NodeDeclaration::AlternativeCast(kind)
                    }),
                    parts: Vec::new(),
                    catalog: None,
                })),
                PartRole::Printed,
            ));
        }
        if let Access::GraveyardDiscard(count) = access {
            return Ok(group::part(
                NodeAbility::Group(Box::new(NodeGroup {
                    kind: GroupKind::Cast,
                    keyword: "",
                    listed: false,
                    declaration: Some(
                        super::mechanic_cast::NodeDeclaration::GraveyardDiscardPermission(count),
                    ),
                    parts: Vec::new(),
                    catalog: None,
                })),
                PartRole::Printed,
            ));
        }
        if let Access::Permission(permission) = access {
            separate = true;
            let permission = *permission;
            let mut node = restriction(permission.program);
            if let NodeAbility::Static(ability) = &mut node {
                ability.additional_costs = permission.added;
            }
            if let Some(gift) = permission.gift {
                node = group::printed_parts(vec![group::part(node, PartRole::Printed), gift]);
            }
            return Ok(group::part(node, PartRole::Printed));
        }
        let program = match access {
            Access::Look if !look && !reveal => {
                look = true;
                constant_restriction_program(Vec::new(), RestrictionKind::LookAtLibraryTop)
            }
            Access::Reveal if !look && !reveal => {
                reveal = true;
                separate = true;
                constant_restriction_program(Vec::new(), RestrictionKind::RevealLibraryTop)
            }
            Access::Types(mask) if types & mask == 0 => {
                types |= mask;
                playable(false, mask)
            }
            Access::CastSubtype(name) => {
                separate = true;
                crate::compiler_static::static_subtype_restriction_program(
                    name,
                    RestrictionKind::CastLibraryTopSubtype,
                )
            }
            Access::Other(program) => {
                separate = true;
                program
            }
            Access::Alternative(_) | Access::GraveyardDiscard(_) | Access::Permission(_) => {
                unreachable!("handled above")
            }
            Access::Reveal | Access::Look | Access::Types(_) => {
                return Err(lowering.refuse(
                    "Change",
                    node,
                    NodeCapability::Slot("duplicate library access"),
                ));
            }
        };
        Ok(group::part(restriction(program), PartRole::Printed))
    })?;
    if parts.len() != 1 && parts.iter().any(|part| matches!(&part.ability, NodeAbility::Group(group) if matches!(group.declaration, Some(super::mechanic_cast::NodeDeclaration::AlternativeCast(_) | super::mechanic_cast::NodeDeclaration::GraveyardDiscardPermission(_) | super::mechanic_cast::NodeDeclaration::MutateGraveyardPermission)))) {
        return Err(lowering.refuse("Change", &changes, NodeCapability::Slot("combined alternative permission")));
    }
    if parts.len() == 1 {
        // A part with a condition keeps its group, which carries it.
        return Ok(if parts[0].condition.is_some() {
            group::printed_parts(parts)
        } else {
            parts.into_iter().next().expect("one part").ability
        });
    }
    Ok(NodeAbility::Group(Box::new(NodeGroup {
        kind: GroupKind::PlayerRules {
            joined: (!separate && types != 0).then_some((look, types)),
        },
        keyword: "",
        listed: false,
        declaration: None,
        parts,
        catalog: None,
    })))
}

/// A look at the top card of one's own library that a resolution gives for a
/// time (rules 401.5 and 611.2a).
pub(in crate::oracle_node) fn timed_look(
    lowering: &mut Lowering,
    objects: &ir::ObjectSet,
) -> Lowered<Program> {
    let owner = lowering.field("objects", |lowering| {
        objects::library_prefix(lowering, objects)
    })?;
    if !matches!(
        owner,
        (
            ir::PlayerRef::Affected | ir::PlayerRef::AbilityController,
            1
        )
    ) {
        return Err(lowering.refuse(
            "ObjectSet",
            objects,
            NodeCapability::Slot("affected player's top card"),
        ));
    }
    Ok(constant_restriction_program(
        Vec::new(),
        RestrictionKind::LookAtLibraryTop,
    ))
}

/// The permission for a zone that a resolving spell or ability gives for a
/// time (rules 601.3 and 611.2c). It is the program of the static rule, which
/// the timed player rule owner creates for one player.
pub(super) fn timed_permission(
    lowering: &mut Lowering,
    rule: &ir::PlayerRule,
    this_turn: bool,
) -> Lowered<Program> {
    // The engine ends a rule with a use limit as it is used, so the limit is
    // one use of a rule that ends with the turn.
    let limited = matches!(
        rule,
        ir::PlayerRule::PlayPermission { terms: Some(terms), .. } if terms.limit.is_some()
    );
    if limited && !this_turn {
        return Err(lowering.refuse(
            "PlayerRule",
            rule,
            NodeCapability::Engine(crate::oracle_node::play_terms::USE_LIMIT),
        ));
    }
    let permission = play_permission::lower(lowering, rule, play_permission::ScopeKind::Timed)?;
    // A permission over the hand is the offered cost of the static sentence.
    // Its reader takes no use limit or added part of a rule of a resolution.
    if let Some(offer) = vizier_content_magic::decode_spell_cost_offer(&permission.program) {
        if offer.once_each_turn || offer.computed || !permission.added.is_empty() {
            return Err(lowering.refuse(
                "PlayerRule",
                rule,
                NodeCapability::Engine("limit or part of a timed offered cost"),
            ));
        }
        return Ok(permission.program);
    }
    let priced = vizier_content_magic::decode_permission_price(&permission.program).is_some();
    if !permission.added.is_empty() || priced {
        return Err(lowering.refuse(
            "PlayerRule",
            rule,
            NodeCapability::Engine("added cost of a timed permission"),
        ));
    }
    // A rule of a player keeps no receipt of an entry change or of an exile.
    let changes = vizier_content_magic::contributed_play_permissions(&permission.program)
        .is_some_and(|rows| {
            rows.iter().any(|row| {
                row.permission.terms.graveyard != vizier_rules::SpellGraveyard::Unchanged
                    || row.permission.terms.entry != vizier_rules::EntryTerm::None
            })
        });
    if changes {
        return Err(lowering.refuse(
            "PlayerRule",
            rule,
            NodeCapability::Engine("entry or exile change of a timed permission"),
        ));
    }
    Ok(permission.program)
}

pub(super) fn restriction(program: Program) -> NodeAbility {
    NodeAbility::Static(NodeStatic {
        contribution: None,
        effects: Vec::new(),
        program,
        zones: None,
        grant: None,
        additional_costs: Vec::new(),
        event_body: None,
    })
}

fn playable(look: bool, types: u32) -> Program {
    constant_restriction_program(
        vec![i64::from(look), i64::from(types)],
        RestrictionKind::PlayLibraryTopTypes,
    )
}

impl NodeGroup {
    /// The sentence about the top card keeps its own line. `first` is that
    /// printed line and confirms the boundary: every later rule of the group
    /// belongs to the next one.
    pub(crate) fn split_visibility_line(&mut self, first: &str) -> Option<()> {
        use vizier_content_magic::{
            StaticLibraryTopPermission, decode_static_library_top_permission,
        };
        let NodeAbility::Static(initial) = &self.parts.first()?.ability else {
            return None;
        };
        let rule = decode_static_library_top_permission(&initial.program).ok()?;
        if !matches!(
            rule,
            StaticLibraryTopPermission::Reveal | StaticLibraryTopPermission::Look
        ) || rule.rules_text() != first
        {
            return None;
        }
        let joined = one_ability(self.parts.split_off(1))?;
        self.parts.push(group::part(joined, PartRole::Printed));
        Some(())
    }

    /// Simultaneous rules expressed in one printed ability share its ordinal.
    pub(crate) fn joined_player_rule(&self) -> Option<NodeAbility> {
        let GroupKind::PlayerRules { joined } = self.kind else {
            return None;
        };
        match joined {
            Some((look, types)) => Some(restriction(playable(look, types))),
            None => one_ability(self.parts.clone()),
        }
    }
}

/// The rules of one sentence. Play permissions share one program. Other rules
/// keep a program each, which only a rule without a use limit can do: the
/// engine counts uses for one ability.
pub(super) fn one_ability(parts: Vec<NodePart>) -> Option<NodeAbility> {
    if let Some(types) = disjoint_types(&parts) {
        return Some(restriction(playable(false, types)));
    }
    if let Some(program) = play_permission::joined(&parts) {
        return Some(restriction(program));
    }
    parts
        .iter()
        .all(|part| {
            matches!(&part.ability, NodeAbility::Static(node)
                if !play_permission::is_limited(&node.program))
        })
        .then(|| group::printed_parts(parts))
}

/// The card types of permissions for the top card that name types alone.
fn disjoint_types(parts: &[NodePart]) -> Option<u32> {
    use vizier_content_magic::{StaticLibraryTopPermission, decode_static_library_top_permission};
    parts.iter().try_fold(0, |types, part| {
        let NodeAbility::Static(node) = &part.ability else {
            return None;
        };
        match decode_static_library_top_permission(&node.program).ok()? {
            StaticLibraryTopPermission::PlayTypes {
                look: false,
                types: more,
            } if types & more == 0 => Some(types | more),
            StaticLibraryTopPermission::PlayTypes { .. }
            | StaticLibraryTopPermission::Look
            | StaticLibraryTopPermission::Reveal
            | StaticLibraryTopPermission::CastSubtype(_) => None,
        }
    })
}

fn change(
    lowering: &mut Lowering,
    players: &ir::PlayerSet,
    change: &ir::Change,
) -> Lowered<Access> {
    let ir::Change::PlayerRule(rule) = change else {
        return Err(lowering.refuse("Change", change, NodeCapability::Lowering));
    };
    if let ir::PlayerRule::Visibility { objects, audience } = rule
        && matches!(audience, ir::VisibilityAudience::Everyone)
        && matches!(
            objects,
            ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Players {
                    players: ir::PlayerSet::One(ir::PlayerRef::Affected),
                    zone: ir::EventZone::Hand,
                },
                kind: ir::ObjectKind::Card,
                filter: ir::ObjectFilter::Any,
            }
        )
    {
        let kind = if matches!(players, ir::PlayerSet::All) {
            Some(RestrictionKind::PlayersPlayWithHandsRevealed)
        } else if matches!(
            players,
            ir::PlayerSet::One(ir::PlayerRef::AbilityController)
        ) {
            Some(RestrictionKind::PlayWithHandRevealed)
        } else if matches!(
            players,
            ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)
        ) {
            Some(RestrictionKind::OpponentsPlayWithHandsRevealed)
        } else {
            None
        };
        if let Some(kind) = kind {
            return Ok(Access::Other(constant_restriction_program(
                Vec::new(),
                kind,
            )));
        }
    }
    // "Players play with the top card of their libraries revealed."
    if let ir::PlayerRule::Visibility {
        objects,
        audience: ir::VisibilityAudience::Everyone,
    } = rule
        && matches!(players, ir::PlayerSet::All)
    {
        lowering.field("objects", |lowering| top(lowering, objects))?;
        return Ok(Access::Other(constant_restriction_program(
            Vec::new(),
            RestrictionKind::PlayersPlayWithTopCardsRevealed,
        )));
    }
    // A play of a card with a use limit is a permission of its own.
    if matches!(rule, ir::PlayerRule::SpecialAction { cost: None, .. })
        && matches!(
            players,
            ir::PlayerSet::One(ir::PlayerRef::AbilityController)
        )
    {
        return play_permission::special_action(lowering, rule)
            .map(|permission| Access::Permission(Box::new(permission)));
    }
    if !matches!(
        rule,
        ir::PlayerRule::Visibility { .. } | ir::PlayerRule::PlayPermission { .. }
    ) {
        return rule_change::player_static(lowering, players, rule).map(Access::Other);
    }
    if matches!(players, ir::PlayerSet::All)
        && matches!(rule, ir::PlayerRule::PlayPermission { .. })
    {
        return play_permission::lower(lowering, rule, play_permission::ScopeKind::All)
            .map(|permission| Access::Permission(Box::new(permission)));
    }
    if !matches!(
        players,
        ir::PlayerSet::One(ir::PlayerRef::AbilityController)
    ) {
        return Err(lowering.refuse(
            "PlayerSet",
            players,
            NodeCapability::Engine("look or play permission for the library of other players"),
        ));
    }
    if let ir::PlayerRule::Visibility {
        objects,
        audience: ir::VisibilityAudience::AffectedPlayer,
    } = rule
        && let Some(rule) = look_rule(objects)
    {
        return Ok(Access::Other(static_look_rule_program(rule)));
    }
    if let ir::PlayerRule::Visibility { objects, audience } = rule {
        lowering.field("objects", |lowering| top(lowering, objects))?;
        return Ok(match audience {
            ir::VisibilityAudience::AffectedPlayer => Access::Look,
            ir::VisibilityAudience::Everyone => Access::Reveal,
        });
    }
    if let Some(kind) = graveyard_permission::source_alternative(rule) {
        if lowering.zones.as_deref() == Some(&[crate::AbilityZone::Graveyard]) {
            return Ok(Access::Alternative(kind));
        }
        return Err(lowering.refuse(
            "PlayerRule",
            rule,
            NodeCapability::Slot("graveyard alternative scope"),
        ));
    }
    if let Some(count) = graveyard_permission::source_discard_cast(rule) {
        if lowering.zones.as_deref() == Some(&[crate::AbilityZone::Graveyard]) {
            return Ok(Access::GraveyardDiscard(count));
        }
        return Err(lowering.refuse(
            "PlayerRule",
            rule,
            NodeCapability::Slot("graveyard discard scope"),
        ));
    }
    // No reader of land permissions asks an emblem, so its rule is a play
    // permission, which the emblem's player reads.
    if lowering.origin != AbilityOrigin::Emblem
        && let Some(program) = graveyard_permission::lower(rule)
    {
        return Ok(Access::Other(program));
    }
    if let ir::PlayerRule::PlayPermission {
        cards,
        origins,
        action,
        filter,
        terms: None,
        cast_effects: None,
        counter_payment: None,
    } = rule
        && matches!(origins.0.as_slice(), [ir::EventZone::Library])
    {
        lowering.field("cards", |lowering| top(lowering, cards))?;
        // A permission of one card type mask or one creature type keeps its
        // own program. Every other filter is a permission over the shared
        // object predicate, which the general owner lowers.
        if let (ir::CardPlayAction::CastSpell, ir::ObjectFilter::Subtype(kind)) = (action, filter) {
            if matches!(kind, oracle_ir_grammar::model::mtg_types::SubType::Arcane) {
                return Ok(Access::CastSubtype(
                    vocabulary::spell_subtype_name(kind).expect("known spell subtype"),
                ));
            }
            if let Some(name) = lowering.trial(|lowering| vocabulary::creature_type(lowering, kind))
            {
                return Ok(Access::CastSubtype(name));
            }
        }
        let types = match action {
            ir::CardPlayAction::PlayLand
                if matches!(
                    filter,
                    ir::ObjectFilter::Any | ir::ObjectFilter::CardType(CardType::Land)
                ) =>
            {
                Some(u32::from(PermanentType::Land.runtime_bit()))
            }
            ir::CardPlayAction::CastSpell => cast_mask(filter),
            ir::CardPlayAction::PlayLand | ir::CardPlayAction::Either => None,
        };
        if let Some(types) = types {
            return Ok(Access::Types(types));
        }
    }
    play_permission::lower(lowering, rule, play_permission::ScopeKind::Controller)
        .map(|permission| Access::Permission(Box::new(permission)))
}

fn top(lowering: &mut Lowering, cards: &ir::ObjectSet) -> Lowered<()> {
    if matches!(
        objects::library_prefix(lowering, cards)?,
        (ir::PlayerRef::Affected, 1)
    ) {
        Ok(())
    } else {
        Err(lowering.refuse(
            "ObjectSet",
            cards,
            NodeCapability::Slot("affected player's top card"),
        ))
    }
}

fn cast_mask(filter: &ir::ObjectFilter) -> Option<u32> {
    let filters = if let ir::ObjectFilter::AnyOf(filters) = filter {
        filters.as_slice()
    } else {
        std::slice::from_ref(filter)
    };
    let mut mask = 0;
    for item in filters {
        let ir::ObjectFilter::CardType(kind) = item else {
            return None;
        };
        let ty = vocabulary::permanent_type(kind)?;
        if ty == PermanentType::Land {
            return None;
        }
        mask |= u32::from(ty.runtime_bit());
    }
    (mask != 0).then_some(mask)
}

#[cfg(test)]
#[path = "library_access_tests.rs"]
mod tests;
