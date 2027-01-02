//! Lowering state shared by every owner: the node path and the refusals.

use std::fmt;

use oracle_ir_grammar::model::ir;

/// What node lowering lacks for one AST node.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum NodeCapability {
    /// The owner of this AST type does not lower this variant yet.
    Lowering,
    /// The engine has no operation for this rule-level effect.
    Engine(&'static str),
    /// A reference in this node cannot bind in its scope.
    Binding(&'static str),
    /// The consuming slot records a restriction that refuses this form.
    Slot(&'static str),
}

impl NodeCapability {
    /// A stable spelling for reports.
    #[must_use]
    pub fn code(self) -> String {
        match self {
            Self::Lowering => "lowering".to_owned(),
            Self::Engine(detail) => format!("engine:{detail}"),
            Self::Binding(detail) => format!("binding:{detail}"),
            Self::Slot(detail) => format!("slot:{detail}"),
        }
    }
}

/// One AST node that node lowering refuses, with its place in the ability.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NodeRefusal {
    /// The refused form, as `Type::Variant`.
    pub form: String,
    /// Field names and list indices from the ability root.
    pub path: NodePath,
    pub capability: NodeCapability,
    /// Variant names that occur beneath the refused node.
    pub beneath: Vec<String>,
}

/// One step from a parent node to a child.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathStep {
    Field(&'static str),
    Index(usize),
}

/// The path from the ability root to a node.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NodePath(pub Vec<PathStep>);

impl fmt::Display for NodePath {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut first = true;
        for step in &self.0 {
            match step {
                PathStep::Field(name) if first => formatter.write_str(name)?,
                PathStep::Field(name) => write!(formatter, ".{name}")?,
                PathStep::Index(index) => write!(formatter, "[{index}]")?,
            }
            first = false;
        }
        Ok(())
    }
}

/// A refusal was recorded. The owner returns this and its caller continues
/// with sibling nodes, so one run names every refusing node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Refused;

pub type Lowered<T> = Result<T, Refused>;

/// A single known host type, or a permanent whose eligibility is determined by Enchant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Host {
    Typed(crate::PermanentType),
    /// The Enchant predicate supplies the subtype for a live host restriction.
    CreatureSubtype(&'static str),
    EquippedCreature,
    /// The enchanted card becomes a creature on its linked arrival.
    GraveyardCreature,
    /// An Aura may enchant a creature or a Vehicle, including an uncrewed Vehicle.
    CreatureOrVehicle,
    AnyPermanent,
}

impl Host {
    pub(super) fn admits_noncreature(self) -> bool {
        matches!(self, Self::AnyPermanent | Self::CreatureOrVehicle)
    }
}

/// Which object supplies the current ability.
#[derive(Clone, Copy, Default, Eq, PartialEq)]
pub(super) enum AbilityOrigin {
    #[default]
    Printed,
    Granted,
    /// A resolving effect gives the ability to an object. No granting
    /// object stays linked to it.
    Recipient,
    /// An emblem has the ability. Its source has no characteristics, so no
    /// reference in the ability binds it (rule 114.5).
    Emblem,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CraftInput {
    Characteristics,
    Mana,
}

/// What the entry abilities of a face take.
#[derive(Clone, Copy, Default)]
pub(super) struct EntryTakes {
    /// A devour ability takes permanents that are no creature.
    pub other_than_creatures: bool,
    /// The sole recorded entry producer is ordinary creature devour.
    pub creature_devour: bool,
    /// The face sacrifices untapped Forests (rule 614.1c).
    pub forests: bool,
}

/// Facts from the printed face. A granted ability may have a different
/// source, so its consumer must also check the ability origin.
pub(super) struct PrintedFace {
    pub name: String,
    /// A spell ability of the face has modes.
    pub modal_spell: bool,
    pub optional_cost: Option<super::cast_facts::OptionalCost>,
    pub card_types: Vec<oracle_ir_grammar::model::mtg_types::CardType>,
    /// The face plays with the top card of its controller's library
    /// revealed (rule 401.5).
    pub reveals_top: bool,
    pub entry: EntryTakes,
}

/// Whether a static ability of the face shows the top card to everyone.
pub(super) fn reveals_top(ability: &ir::Ability) -> bool {
    if let ir::Ability::WithPresentation { ability, .. } = ability {
        return reveals_top(ability);
    }
    // The library is of the player whom the ability affects, so the players
    // must hold the controller.
    let ir::Ability::Static {
        affected:
            ir::EffectSubjects::Players(
                ir::PlayerSet::All | ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            ),
        changes,
        ..
    } = ability
    else {
        return false;
    };
    changes.iter().any(|change| {
        matches!(
            change,
            ir::Change::PlayerRule(ir::PlayerRule::Visibility {
                objects,
                audience: ir::VisibilityAudience::Everyone,
            }) if matches!(
                super::objects::prefix(objects),
                Ok((ir::PlayerRef::Affected | ir::PlayerRef::AbilityController, 1))
            )
        )
    })
}

/// Whether a devour ability takes anything but creatures (rule 702.82b).
pub(super) fn devours_other_than_creatures(ability: &ir::Ability) -> bool {
    if let ir::Ability::WithPresentation { ability, .. } | ir::Ability::Scoped { ability, .. } =
        ability
    {
        return devours_other_than_creatures(ability);
    }
    matches!(
        ability,
        ir::Ability::Mechanic {
            mechanic: ir::Mechanic::Devour,
            cost: _,
            amount: _,
            filter,
        } if !matches!(
            filter.as_ref(),
            Some(ir::ObjectFilter::CardType(
                oracle_ir_grammar::model::mtg_types::CardType::Creature
            ))
        )
    )
}

/// Whether the ability sacrifices any number of untapped Forests as its
/// permanent enters.
pub(super) fn sacrifices_forests(ability: &ir::Ability) -> bool {
    if let ir::Ability::WithPresentation { ability, .. } | ir::Ability::Scoped { ability, .. } =
        ability
    {
        return sacrifices_forests(ability);
    }
    let ir::Ability::Replacement { body, .. } = ability else {
        return false;
    };
    matches!(
        body.instructions.as_slice(),
        [ir::Instruction::Effect {
            operation:
                ir::Operation::Sacrifice {
                    objects: ir::ObjectSet::Zone { filter, .. },
                    choose: Some(ir::Count::AnyNumber),
                    ..
                },
            ..
        }] if super::replacement::takes_untapped_forests(filter)
    )
}

/// Whether the ability is a spell with modes. A cost branch counts for the
/// keywords whose payment selects a spell form, and for a modal branch.
pub(super) fn modal_spell(ability: &ir::Ability) -> bool {
    if let ir::Ability::Spell { announcement, .. } = ability {
        return announcement.modes.is_some();
    }
    if let ir::Ability::Scoped { ability, .. } = ability {
        return modal_spell(ability);
    }
    if let ir::Ability::CostBranch {
        keyword,
        paid,
        unpaid,
        ..
    } = ability
    {
        return matches!(
            keyword.as_str(),
            "Awaken" | "Cleave" | "Overload" | "Entwine"
        ) || modal_spell(paid)
            || modal_spell(unpaid);
    }
    matches!(ability, ir::Ability::Spree { .. })
}

/// A printed ability can supply a stored number or read the number
/// produced by an entry choice elsewhere on the same face.
#[derive(Default)]
pub(super) struct StoredNumber {
    pub(super) entry: bool,
    pub(super) reader: bool,
}

/// Branch-local facts available to static ability consumers.
#[derive(Default, Clone, Copy)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is one independent fact about the branch"
)]
pub(super) struct StaticGuards {
    /// Source-state guard available to a battlefield damage replacement.
    pub(super) damage: Option<crate::StaticDamageCondition>,
    /// A turn predicate permits the deployed guarded characteristic definition.
    pub(super) turn_characteristics: bool,
    /// The attached object is not attacking its owner or that owner's permanent.
    pub(super) owner_evasion: bool,
    /// A condition gates the ability, so a rule takes a form that the
    /// condition can guard.
    pub(super) conditional: bool,
    /// The condition gates a change of the attached permanent only, so it
    /// decides nothing when the source is attached to nothing: a negated
    /// test of the host can be read.
    pub(super) changes_host_only: bool,
}

/// The announced target that a prevention body names.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum RiderTarget {
    /// No body of a prevention is being lowered.
    #[default]
    Closed,
    /// A body is being lowered and has named no target.
    Open,
    /// The body names this target slot.
    Named(u16),
}

/// The state of one lowering run over one ability.
#[derive(Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is one independent fact about the ability"
)]
pub struct Lowering<'a> {
    /// The ability casts the cards that it offers transformed, which no
    /// grammar node states: a Siege's defeat (rule 310.12b).
    pub(super) casts_transformed: bool,
    /// An existential target condition can be applied to one candidate at a time.
    pub(super) single_spell_target: bool,
    pub(super) player_link: Option<super::player_link::Role>,
    pub(super) meld: Option<super::meld::Stage>,
    pub(super) forest_guard: Option<super::conditional_stats::CombatRole>,
    pub(super) forest_definition: Option<super::conditional_stats::ForestDefinition>,
    path: Vec<PathStep>,
    /// The names that the modes of the current ability conjure, in the order
    /// in which its programs number them. `None` outside modes.
    pub(super) mode_conjured: Option<Vec<String>>,
    /// A distinct spell mode can resolve alongside another mode. Its private
    /// decisions must therefore run on the instruction cursor.
    pub(super) combined_spell_modes: bool,
    /// The current ability is a companion granted by a continuous effect.
    pub(super) origin: AbilityOrigin,
    /// Pending CR 607.2a declarations on this face.
    pub(super) exile: super::linked_exile::Face,
    refusals: Vec<NodeRefusal>,
    /// The frame's payment is made by instructions of its program, not by a
    /// payment stage before it.
    pub(super) payment_in_program: bool,
    /// The changes being lowered affect their source alone, so a test of the
    /// affected object is a test of the source. A nested ability has its own
    /// affected object.
    pub(super) affected_is_source: bool,
    /// The current spell reads the answer that it keeps as it was cast.
    pub(super) held_condition: bool,
    /// The body of the trigger that lowers reads the dealer of its damage, so
    /// its watch keeps it.
    pub(super) keeps_dealer: bool,
    /// An instruction of an enclosing list follows the current one.
    pub(super) follows: bool,
    /// The current instruction is followed only by instructions that cannot
    /// tell where a resolving spell is.
    pub(super) exit_unobserved: bool,
    /// The body being lowered follows the prevention of damage from one
    /// source, so "that source" is a value of the prevention.
    pub(super) replaced_source: bool,
    /// The body being lowered follows the prevention of damage, so it may
    /// name a target that the creating ability announced.
    pub(super) rider_target: RiderTarget,
    /// The body being lowered follows the prevention of damage to objects,
    /// so "that creature" is a value of the prevention.
    pub(super) replaced_recipient: bool,
    /// The body is in place of an action of this object, which "that
    /// creature" names also after it left.
    pub(super) replaced_actor: bool,
    /// The body in place of damage to a player reads that player.
    pub(super) replaced_player: bool,
    /// The body being lowered runs in place of an event. It has no ability of
    /// its own that could choose objects before the program.
    pub(super) event_body: bool,
    /// The body being lowered runs before its permanent enters, so the
    /// entering spell still answers how often it was kicked.
    pub(super) entry_operation: bool,
    /// The type of permanent the card enchants, for the text of an Aura's
    /// static ability.
    pub host: Option<Host>,
    pub(super) enchanted_controller: Option<crate::StaticControllerScope>,
    pub(super) enchanted_land: Option<super::aura_return::EnchantedLand>,
    /// The type of the card's permanent, when it has one type that a static
    /// ability about "this creature" can name.
    pub source_creature: bool,
    /// The card prints a power and toughness, so a change of them has a
    /// recipient once its permanent is a creature (rule 613.4c).
    pub source_has_power: bool,
    /// The card prints a land type, which a land type that replaces the
    /// others would remove (rule 305.7).
    pub(super) printed_land_type: bool,
    pub(super) printed_face: Option<PrintedFace>,
    /// The abilities belong to a token that an instruction creates, where the
    /// object that "granted" an ability is the one that created the token.
    pub(super) token_source: bool,
    /// A source-exile reader requiring a craft producer on the opposite face.
    pub(super) crafted_materials: Option<CraftInput>,
    /// The activated ability being lowered uses the stack, so its choices are
    /// made as it resolves (rules 605.1a and 608.2d).
    pub(super) stack_activation: bool,
    /// The face's unambiguous stored resolution choice, separate from entry values.
    pub(super) last_player: super::chosen::LastPlayer,
    /// A choice made in this resolution cannot read an entry designation.
    pub(super) chooses_player: bool,
    /// Each event of the triggered ability being lowered is an attack, so it
    /// resolves during a combat phase (rule 508.1m).
    pub(super) attack_trigger: bool,
    /// The subject of the event of the triggered ability being lowered is a
    /// card: it left a hand, a library, a graveyard or exile, or it is played
    /// from exile.
    pub(super) card_event: bool,
    /// No token deals the damage that the triggered ability observes, so
    /// each source of that damage is a card.
    pub(super) card_damage_sources: bool,
    /// The starting intensity that the card prints.
    pub(super) starting_intensity: Option<i64>,
    pub(super) guards: StaticGuards,
    /// The mana cost or a mandatory additional cost binds X (rule 107.3a).
    pub spell_x: bool,
    /// The triggered ability reads the X that a keyword cost of its source
    /// announced: turned face up or cycling.
    pub(super) paid_x: bool,
    /// A previously lowered face declaration supplies a freerunning X.
    pub(super) freerunning_x_costs: usize,
    /// Only a chapter nested directly under a Saga may subscribe to lore.
    pub(super) saga: super::saga::Scope,
    /// A level bar grants only the abilities nested in that bar.
    pub(super) class_level: Option<u32>,
    /// Cold linker inputs for literal names referenced by this ability.
    pub card_names: std::collections::BTreeSet<String>,
    /// The name of the card whose spell ability is lowered.
    pub spell_name: Option<String>,
    pub ruleset: Option<&'a vizier_rules::Ruleset>,
    pub token_links: super::TokenLinks,
    /// The zones the scoped ability being lowered functions in (rule
    /// 113.6), or `None` outside a scoped ability.
    pub zones: Option<Vec<crate::AbilityZone>>,
    /// The card prints casualty more than once. Each instance is a cost
    /// the caster elects (rule 702.153b), which the catalog cannot yet
    /// elect independently.
    pub repeated_casualty: bool,
    /// An optional cost of the spell takes an object: bargain or casualty.
    pub(super) optional_object_cost: bool,
    /// Exactly one Emerge declaration can supply the sacrifice receipt.
    pub(super) emerge: Option<usize>,
    /// The mana of each kicker that the card prints, for a condition that
    /// names one of them.
    pub(super) kicker_costs: Vec<Vec<ir::ManaSymbol>>,
    /// A repeatable mana payment whose count may be announced beside X.
    pub(super) multikicker: bool,
    /// The mana of the alternative cost that the card prints.
    pub(super) alternative_cost: Option<Vec<ir::ManaSymbol>>,
    /// A mandatory chosen object paid for this spell.
    pub(super) casting_input: Option<super::payment_input::PaidObject>,
    /// The cost part whose number the announced X states, so that a count of
    /// its paid objects or counters reads X.
    pub(super) counted_part: Option<super::counted_cost::CountedPart>,
    /// The mana cost of the card prints X.
    pub(super) mana_x: bool,
    /// An instruction that can deal damage follows the current one in some
    /// enclosing sequence.
    pub(super) damage_follows: bool,
    /// The condition of a cost rule whose amount or place among the casts is
    /// counted. The rule's own count program takes it (rule 601.2f).
    pub(super) spell_cost_guard: Option<Box<ir::Condition>>,
    /// Refuse random payment reads outside the performed public set.
    /// No chosen hand input exists for this cost (rule 701.9b).
    pub(super) random_discard_cost: bool,
    /// The activation cost unattaches the permanent that grants the ability.
    pub(super) unattaches_grantor: bool,
    /// The part of the activation cost that removes the announced number of
    /// counters from the source.
    pub(super) counter_x_part: Option<u32>,
    /// The first ability's numbers that a reflexive ability reads.
    pub(super) lifting: Option<super::receipt_value::Lifting>,
    /// The unique decision as this permanent entered (rule 607.2d).
    pub(super) entry_value: Option<super::replacement::EntryChoice>,
    pub(super) global_color: Option<super::chosen_color::Fact>,
    pub(super) placement: super::chosen_color::Placement,
    /// Source number slot facts, checked after all printed nodes lower.
    pub(super) stored_number: StoredNumber,
    /// The attributed clause when ordering an already typed operand.
    /// Defer attribution so refused cards do not pay for a display.
    pub display: Option<&'a dyn Fn() -> Option<&'a crate::SourceDisplay>>,
    /// The quoted token abilities of the instruction being lowered.
    pub(super) quotes: Quotes,
    /// The members that the trigger of the body being lowered can keep.
    pub(super) event_group: Option<super::event_members::Members>,
    /// A program of that body read them.
    pub(super) event_members_read: bool,
    /// Which number of the payment of the observed spell the ability reads.
    pub(super) spell_measure: Option<crate::TriggerCapture>,
    /// The triggered ability names the other player of its event.
    pub(super) names_other_player: bool,
    /// Neither the body nor the condition of this trigger names a value of its
    /// event, so events that store different values can share it.
    pub(super) event_unread: bool,
    /// The ability being lowered is the body of a trigger that another
    /// ability creates (rule 603.7), so it is not the ability that the card
    /// prints. It keeps the words of its creator, not those that its source
    /// has as it triggers.
    pub(super) created_ability: bool,
    /// The number of a target spell that the creator of that ability kept, as
    /// its body reads it.
    pub(super) kept_number: Option<super::kept_number::Kept>,
    /// The target slot and index of a permanent that the creator of that
    /// ability kept for it, as its body names it.
    pub(super) held_target: Option<(u16, u16)>,
}

/// Which quotation of a creating instruction the next quoted token ability
/// takes. Recipes are lowered in printed order.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Quotes {
    pub(super) next: usize,
    /// The quoted abilities of all the recipes of one instruction.
    pub(super) total: Option<usize>,
    /// The Saga chapter that lowers, whose line holds the quotations.
    pub(super) chapter: Option<u32>,
}

impl Lowering<'_> {
    pub(super) fn single_entry_value(&self) -> Option<crate::EntryValueKind> {
        if let Some(super::replacement::EntryChoice::Single(kind)) = self.entry_value {
            return Some(kind.quality());
        }
        None
    }

    /// Lower an ability that a resolving effect gives to an object (rule
    /// 113.7a). The facts of this card do not describe that object. Only the
    /// place in the tree, the refusals and the link registries pass through.
    pub(super) fn on_recipient<T>(&mut self, lower: impl FnOnce(&mut Self) -> T) -> T {
        let mut card = std::mem::take(self);
        self.path = std::mem::take(&mut card.path);
        self.refusals = std::mem::take(&mut card.refusals);
        self.card_names = std::mem::take(&mut card.card_names);
        self.spell_name = None;
        self.token_links = std::mem::take(&mut card.token_links);
        self.exile = std::mem::take(&mut card.exile);
        self.ruleset = card.ruleset;
        self.display = card.display;
        self.origin = AbilityOrigin::Recipient;
        let result = lower(self);
        card.path = std::mem::take(&mut self.path);
        card.refusals = std::mem::take(&mut self.refusals);
        card.card_names = std::mem::take(&mut self.card_names);
        card.token_links = std::mem::take(&mut self.token_links);
        card.exile = std::mem::take(&mut self.exile);
        *self = card;
        result
    }

    /// Lower an ability of a token that an instruction creates (rule
    /// 111.3). The token is its source, so no fact of the creating card
    /// describes it. The place in the tree, the refusals, the link
    /// registries and the count of quotations pass through.
    pub(super) fn on_token<T>(
        &mut self,
        host: Option<Host>,
        face: PrintedFace,
        display: Option<&crate::SourceDisplay>,
        lower: impl FnOnce(&mut Lowering) -> T,
    ) -> T {
        let quotation = || display;
        let mut token = Lowering {
            ruleset: self.ruleset,
            display: display.is_some().then_some(&quotation),
            host,
            source_creature: face.card_types.iter().any(|kind| {
                matches!(
                    kind,
                    oracle_ir_grammar::model::mtg_types::CardType::Creature
                )
            }),
            printed_face: Some(face),
            token_source: true,
            path: std::mem::take(&mut self.path),
            refusals: std::mem::take(&mut self.refusals),
            card_names: std::mem::take(&mut self.card_names),
            token_links: std::mem::take(&mut self.token_links),
            ..Lowering::default()
        };
        let result = lower(&mut token);
        self.path = token.path;
        self.refusals = token.refusals;
        self.card_names = token.card_names;
        self.token_links = token.token_links;
        result
    }

    /// The ability read a value that another ability of its card supplies.
    pub(super) fn reads_card_link(&self) -> bool {
        self.stored_number.entry
            || self.stored_number.reader
            || self.crafted_materials.is_some()
            || self.global_color.is_some()
    }

    /// A permanent's default zone, or an explicit grant limited to it.
    pub(super) fn battlefield_only(&self) -> bool {
        self.zones
            .as_deref()
            .is_none_or(|zones| zones == [crate::AbilityZone::Battlefield])
    }

    /// An ability that functions only while its card is in a graveyard.
    pub(super) fn graveyard_only(&self) -> bool {
        self.zones
            .as_deref()
            .is_some_and(|zones| zones == [crate::AbilityZone::Graveyard])
    }

    /// The optional additional cost that the face prints.
    pub(super) fn optional_cost(&self) -> Option<super::cast_facts::OptionalCost> {
        self.printed_face.as_ref()?.optional_cost
    }

    pub fn host_type(&self) -> Option<crate::PermanentType> {
        match self.host {
            Some(Host::Typed(kind)) => Some(kind),
            Some(Host::EquippedCreature | Host::GraveyardCreature) => {
                Some(crate::PermanentType::Creature)
            }
            Some(Host::AnyPermanent | Host::CreatureOrVehicle | Host::CreatureSubtype(_))
            | None => None,
        }
    }

    /// Lower a child node under one more path step.
    pub fn at<T>(&mut self, step: PathStep, lower: impl FnOnce(&mut Self) -> T) -> T {
        self.path.push(step);
        let result = lower(self);
        self.path.pop();
        result
    }

    /// Lower a field of the current node.
    pub fn field<T>(&mut self, name: &'static str, lower: impl FnOnce(&mut Self) -> T) -> T {
        self.at(PathStep::Field(name), lower)
    }

    /// Lower every item of a list field. A refused item does not stop the
    /// items after it; the list is refused when any item is.
    pub fn each<I, T>(
        &mut self,
        name: &'static str,
        items: &[I],
        mut lower: impl FnMut(&mut Self, &I) -> Lowered<T>,
    ) -> Lowered<Vec<T>> {
        self.field(name, |lowering| {
            let mut lowered = Vec::with_capacity(items.len());
            let mut refused = false;
            for (index, item) in items.iter().enumerate() {
                match lowering.at(PathStep::Index(index), |lowering| lower(lowering, item)) {
                    Ok(value) => lowered.push(value),
                    Err(Refused) => refused = true,
                }
            }
            if refused { Err(Refused) } else { Ok(lowered) }
        })
    }

    /// Try a second reading of a node. A refused reading records nothing.
    pub(super) fn trial<T>(&mut self, lower: impl FnOnce(&mut Self) -> Lowered<T>) -> Option<T> {
        let recorded = self.refusals.len();
        let lowered = lower(self).ok();
        self.refusals.truncate(recorded);
        lowered
    }

    /// Lower a frame. A payment stage takes no decision that the program
    /// takes later, so a frame that waits after its payment is lowered again
    /// with the payment as instructions (rules 118.12 and 608.2c). The first
    /// refusals stay if both ways are refused. A frame is lowered at most
    /// twice for each frame around it.
    pub(super) fn or_pay_in_program<T>(
        &mut self,
        mut lower: impl FnMut(&mut Self) -> Lowered<T>,
    ) -> Lowered<T> {
        let (recorded, exile) = (self.refusals.len(), self.exile);
        let first = lower(self);
        if first.is_ok()
            || self.payment_in_program
            || self.refusals[recorded..]
                .iter()
                .all(|refusal| !super::frame::unresumable(refusal.capability))
        {
            return first;
        }
        let refusals = self.refusals.split_off(recorded);
        self.exile = exile;
        self.payment_in_program = true;
        let second = lower(self);
        self.payment_in_program = false;
        if second.is_err() {
            self.refusals.truncate(recorded);
            self.refusals.extend(refusals);
        }
        second
    }

    /// Lower a second way what the first way refused. The second way gets
    /// the refusals of the first one only if it refuses too. `recorded` is
    /// [`Self::recorded`] from before the first way.
    pub(super) fn or_instead<T>(
        &mut self,
        recorded: usize,
        second: impl FnOnce(&mut Self) -> Lowered<T>,
    ) -> Lowered<T> {
        let refusals = self.refusals.split_off(recorded);
        let lowered = second(self);
        if lowered.is_err() {
            self.refusals.truncate(recorded);
            self.refusals.extend(refusals);
        }
        lowered
    }

    /// The number of refusals so far, for [`Self::or_instead`].
    pub(super) fn recorded(&self) -> usize {
        self.refusals.len()
    }

    /// Lower a trigger. A refused one is lowered again with the player of its
    /// event named by role, which more observers supply than the ordinary
    /// bindings (rule 603.2). The first refusals stay if both ways refuse. A
    /// trigger is lowered at most twice.
    pub(super) fn or_by_role<T>(
        &mut self,
        mut lower: impl FnMut(&mut Self, bool) -> Lowered<T>,
    ) -> Lowered<T> {
        let (recorded, exile) = (self.refusals.len(), self.exile);
        let first = lower(self, false);
        if first.is_ok() {
            return first;
        }
        let refusals = self.refusals.split_off(recorded);
        self.exile = exile;
        let second = lower(self, true);
        if second.is_err() {
            self.refusals.truncate(recorded);
            self.refusals.extend(refusals);
        }
        second
    }

    /// Record that `node` is refused. `ty` names its AST type.
    pub fn refuse<N: serde::Serialize>(
        &mut self,
        ty: &'static str,
        node: &N,
        capability: NodeCapability,
    ) -> Refused {
        let value = serde_json::to_value(node).unwrap_or(serde_json::Value::Null);
        let variant = variant_name(&value);
        let mut beneath = Vec::new();
        if let serde_json::Value::Object(fields) = &value {
            for (key, child) in fields {
                if key != "kind" || variant.is_none() {
                    collect_variants(child, &mut beneath);
                }
            }
        }
        beneath.sort_unstable();
        beneath.dedup();
        self.refusals.push(NodeRefusal {
            form: variant.map_or_else(|| ty.to_owned(), |variant| format!("{ty}::{variant}")),
            path: NodePath(self.path.clone()),
            capability,
            beneath,
        });
        Refused
    }

    /// The refusals recorded so far.
    #[must_use]
    pub fn into_refusals(self) -> Vec<NodeRefusal> {
        self.refusals
    }
}

/// The variant name of a serialized AST enum value.
fn variant_name(value: &serde_json::Value) -> Option<&str> {
    match value {
        serde_json::Value::String(name) => Some(name),
        serde_json::Value::Object(fields) => match fields.get("kind") {
            // Adjacent tags carry only `kind` and an optional `args`. A
            // struct such as TargetSpec has its own field named `kind`.
            Some(serde_json::Value::String(name))
                if fields.keys().all(|key| key == "kind" || key == "args") =>
            {
                Some(name)
            }
            // An externally tagged variant has one key, its name. A struct
            // with one field also has one key, a field name.
            _ if fields.len() == 1 => fields
                .keys()
                .next()
                .map(String::as_str)
                .filter(|name| is_variant(name)),
            _ => None,
        },
        serde_json::Value::Null
        | serde_json::Value::Bool(_)
        | serde_json::Value::Number(_)
        | serde_json::Value::Array(_) => None,
    }
}

fn is_variant(name: &str) -> bool {
    name.chars().next().is_some_and(char::is_uppercase) && name.chars().all(char::is_alphanumeric)
}

fn collect_variants(value: &serde_json::Value, out: &mut Vec<String>) {
    match value {
        serde_json::Value::String(name) if is_variant(name) => out.push(name.clone()),
        serde_json::Value::Array(items) => {
            for item in items {
                collect_variants(item, out);
            }
        }
        serde_json::Value::Object(fields) => {
            if let Some(serde_json::Value::String(name)) = fields.get("kind") {
                out.push(name.clone());
            } else if fields.len() == 1
                && let Some(name) = fields.keys().next()
                && is_variant(name)
            {
                out.push(name.clone());
            }
            for (key, child) in fields {
                if key != "kind" {
                    collect_variants(child, out);
                }
            }
        }
        serde_json::Value::String(_)
        | serde_json::Value::Null
        | serde_json::Value::Bool(_)
        | serde_json::Value::Number(_) => {}
    }
}

/// Whether two nodes of the syntax tree are written the same. The tree has no
/// equality of its own, so the serialized forms are compared.
pub(in crate::oracle_node) fn same_ir<T: serde::Serialize>(left: &T, right: &T) -> bool {
    serde_json::to_vec(left)
        .ok()
        .zip(serde_json::to_vec(right).ok())
        .is_some_and(|(left, right)| left == right)
}
