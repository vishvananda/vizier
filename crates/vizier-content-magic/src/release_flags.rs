//! Facts of every program and ability of a release. They decide which history
//! the state keeps and which collectors a game runs. A match reads them from
//! the release and not from its own closure, so that two hosts of one release
//! keep the same facts.

use vizier_rules::{
    ActionKind, CapturedRuleKind, DamageParty, HistoryEvent, HistoryZone, ObjectPredicate,
    ObjectStateFact, Operation, PairAct, PlayWindow, PlayerFact, ProhibitedAct, QueryKind,
    RestrictionKind, SpellFrequency, StandingSpan,
};

use crate::{
    AbilityDefinition, AbilityKind, AbilityTrait, ActivationConditionValue, DefinitionCatalog,
    PermanentSetQuantifier, PlayerAction, StaticOperation, StaticRestriction, TargetPredicate,
    TriggerEventKind, decode_static_cost_modifier, decode_static_mana_permission,
    decode_static_restriction,
};

/// Whether a test holds for any operation of a program, at any depth.
pub fn any_operation(operations: &[Operation], predicate: &impl Fn(&Operation) -> bool) -> bool {
    operations.iter().any(|operation| {
        predicate(operation)
            || match operation {
                Operation::If {
                    then_operations,
                    else_operations,
                    ..
                } => {
                    any_operation(then_operations, predicate)
                        || any_operation(else_operations, predicate)
                }
                Operation::ForEach { operations, .. }
                | Operation::Simultaneous { operations, .. }
                | Operation::ProposeZoneMoveThen { operations, .. } => {
                    any_operation(operations, predicate)
                }
                _ => false,
            }
    })
}

fn reads_own_resolutions(operation: &Operation) -> bool {
    matches!(
        operation,
        Operation::Query {
            kind: QueryKind::AbilityResolutionsThisTurn,
            ..
        }
    )
}

/// Whether a program of the ability reads how often the ability has resolved
/// this turn. A program that the catalog does not hold counts as a reader.
/// The work is linear in the programs of the ability.
#[must_use]
pub fn counts_own_resolutions(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    let mut reads = false;
    crate::catalog_closure::ability_programs(ability, |id| {
        reads |= catalog
            .program(id)
            .is_none_or(|program| any_operation(&program.operations, &reads_own_resolutions));
    });
    reads
}

/// Whether the operation selects objects by the sources of the mana that
/// paid for them.
fn asks_mana_sources(operation: &Operation) -> bool {
    // A count of the mana of a spell or a permanent names its object.
    if let Operation::Select {
        selector: vizier_rules::SelectorKind::SpentManaSources,
        inputs,
        ..
    } = operation
    {
        return !inputs.is_empty();
    }
    let Operation::SelectMatching { predicate, .. } = operation else {
        return false;
    };
    let mut asks = false;
    predicate.visit(&mut |node| {
        asks |= matches!(
            node,
            vizier_rules::ObjectPredicate::ManaSpentFrom {
                activation: false,
                ..
            }
        );
    });
    asks
}

/// Whether an operation asks what a creature did in the present combat.
fn asks_combat_acts(operation: &Operation) -> bool {
    if let Operation::CountMoves { moves, .. } = operation {
        return matches!(
            moves.event,
            HistoryEvent::AttackOnPlayer | HistoryEvent::CombatAttack
        );
    }
    matches!(operation, Operation::SelectMatching { predicate, .. }
            | Operation::SelectEntering { predicate, .. }
        if asks_combat(predicate))
}

fn asks_combat(predicate: &ObjectPredicate) -> bool {
    matches!(
        predicate,
        ObjectPredicate::ActedWith {
            act: PairAct::BlocksThisCombat | PairAct::AttacksThisCombat,
            ..
        }
    ) || predicate.children().iter().any(asks_combat)
}

/// Whether the program reads the excess damage of one object.
fn asks_excess_amount(operation: &Operation) -> bool {
    matches!(
        operation,
        Operation::Query {
            kind: QueryKind::ObjectExcessDamageThisTurn,
            ..
        }
    )
}

/// Whether the operation tests how an object was cast.
fn asks_cast_origin(operation: &Operation) -> bool {
    if let Operation::EmitDamageRule { rule } = operation {
        return rule.events.iter().any(|event| {
            std::iter::once(&event.source)
                .chain(&event.objects)
                .any(|party| {
                    matches!(party, DamageParty::Described { predicate, .. }
                        if reads_cast_origin(predicate))
                })
        });
    }
    if let Operation::SelectMatching { predicate, .. }
    | Operation::SelectEntering { predicate, .. }
    | Operation::EmitProhibition {
        predicate: Some(predicate),
        ..
    } = operation
    {
        return reads_cast_origin(predicate);
    }
    // Rebound acts on a spell that was cast from a hand (rule 702.88a). A
    // printed, granted or gained rebound runs this action at the next upkeep,
    // and a root needs the hand of the cast as long as one can.
    matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::ReboundChoice,
            ..
        }
    )
}

fn reads_cast_origin(predicate: &ObjectPredicate) -> bool {
    let mut reads = false;
    predicate.visit(&mut |node| reads |= matches!(node, ObjectPredicate::CastFrom { .. }));
    reads
}

/// Whether the program reads the creatures that convoked a spell: a test of
/// each candidate, or the count of them.
fn asks_convokers(operations: &[Operation]) -> bool {
    let tests = |operation: &Operation| {
        let Operation::SelectMatching { predicate, .. } = operation else {
            return false;
        };
        let mut asks = false;
        predicate.visit(&mut |node| {
            asks |= matches!(node, vizier_rules::ObjectPredicate::ConvokedSource(_));
        });
        asks
    };
    let selector = |operation: &Operation| {
        matches!(
            operation,
            Operation::ConstInt {
                value: vizier_rules::CONVOKERS_SELECTOR,
                ..
            }
        )
    };
    let payment = |operation: &Operation| {
        matches!(
            operation,
            Operation::Query {
                kind: QueryKind::PermanentCastingMana,
                ..
            }
        )
    };
    any_operation(operations, &tests)
        || (any_operation(operations, &selector) && any_operation(operations, &payment))
}

/// A limited observer of departures spends its use from the state before the
/// event.
#[must_use]
pub fn observes_departure(ability: &AbilityDefinition) -> bool {
    ability.traits.contains(&AbilityTrait::TriggerOnceEachTurn)
        && ability.trigger.as_ref().is_some_and(|trigger| {
            trigger
                .event
                .observes_battlefield_departure(trigger.from_zone)
        })
}

/// Whether the ability works only while its card is in a graveyard (rule
/// 113.6b).
#[must_use]
pub fn works_only_in_graveyard(ability: &AbilityDefinition) -> bool {
    let zones = &ability.active_zones.zones;
    zones.contains(&crate::AbilityZone::Graveyard)
        && !zones.contains(&crate::AbilityZone::Battlefield)
        && !zones.contains(&crate::AbilityZone::Any)
}

fn counts_from_graveyard(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    works_only_in_graveyard(ability)
        && ability.programs.continuous.iter().any(|id| {
            catalog.program(*id).is_some_and(|program| {
                any_operation(&program.operations, &|operation| {
                    matches!(
                        operation,
                        Operation::EmitProhibition {
                            act: vizier_rules::ProhibitedAct::ReplaceCount,
                            ..
                        }
                    )
                })
            })
        })
}

/// Whether a static ability of `ability` grants a replacement ability, which
/// its recipient can apply as it enters (rule 614.12).
fn grants_replacement(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    ability.static_contributions.iter().any(|contribution| {
        let Ok(operations) = catalog.static_operations(contribution.program) else {
            return false;
        };
        operations.iter().any(|operation| {
            let StaticOperation::GrantAbility { ordinal, .. } = operation else {
                return false;
            };
            catalog
                .ability_on_owner(ability.owner, *ordinal)
                .and_then(|id| catalog.ability(id))
                .is_some_and(|granted| granted.programs.replacement.is_some())
        })
    })
}

/// Whether a static operation can change who controls a permanent. A grant can
/// add another source of such an operation.
#[must_use]
pub fn changes_control(operation: &StaticOperation) -> bool {
    matches!(
        operation,
        StaticOperation::SetControllerToSourceController
            | StaticOperation::SetControllerToMonarch
            | StaticOperation::GrantAbility { .. }
    )
}

/// In `player_actions`: an ability watches an act of one object on another.
/// No `PlayerAction` has tag 0.
const OBJECT_ACTS: u32 = 1 << 0;

/// In `player_actions`: a program reads a total of the whole game. No
/// `PlayerAction` with a bit here has a tag above 29.
const GAME_TOTALS: u32 = 1 << 30;

/// In `player_actions`: an ability asks what happened to one object this turn
/// or in this combat.
const OBJECT_HAPPENINGS: u32 = 1 << 31;

const REPLACEABLE_DRAWS: u32 = 1 << 0;
const PROHIBITS_EXPANSIONS: u32 = 1 << 1;
const STATIC_MANA_PERMISSIONS: u32 = 1 << 2;
const STATIC_COST_MODIFIERS: u32 = 1 << 3;
const GUARDED_STATICS: u32 = 1 << 4;
const COUNTED_MANA_CONDITIONS: u32 = 1 << 5;
const PROWL: u32 = 1 << 6;
/// A permanent can have more entry abilities than it prints: riot, or a
/// static ability that grants a replacement ability.
const ENTRY_ABILITY_GRANTS: u32 = 1 << 7;
const STATIC_CONTROL_SOURCES: u32 = 1 << 8;
const CONTROL_ACQUISITION: u32 = 1 << 9;
const ATTACK_ELIGIBILITY: u32 = 1 << 10;
const MOVES: u32 = 1 << 11;
const PLAYER_ACTS: u32 = 1 << 12;
const LAND_PLAYS: u32 = 1 << 13;
const STATE_TRIGGERS: u32 = 1 << 14;
const DEPARTURE_OBSERVERS: u32 = 1 << 15;
const TRIGGER_RULES: u32 = 1 << 16;
const COUNTER_PLACEMENTS: u32 = 1 << 17;
const ABILITY_RESOLUTIONS: u32 = 1 << 18;
const CASTING_MANA_RECORDS: u32 = 1 << 19;
const DRAW_BODIES: u32 = 1 << 20;
const SPELL_DAMAGE_SOURCES: u32 = 1 << 21;
const OTHERS_LIFE_GAIN_RULES: u32 = 1 << 22;
const DUPLICATES: u32 = 1 << 23;
const FIRST_DRAW_EXCEPTIONS: u32 = 1 << 24;
const LOOKS_AT_EXILE_RECORD: u32 = 1 << 25;
const LOOKS_AT_FACE_DOWN_CREATURES: u32 = 1 << 26;
const LINKED_SPELL_TRIGGERS: u32 = 1 << 27;
const COUNT_RULES: u32 = 1 << 28;
const CASTING_SOURCE_RECORDS: u32 = 1 << 29;
const GRAVEYARD_CARD_RULES: u32 = 1 << 30;
const EXCESS_DAMAGE_WATCHERS: u32 = 1 << 31;

// Flags for which `bits` has no more place.
/// A static rule says that damage can't be prevented.
const PREVENTION_PROHIBITIONS: u32 = 1;
/// A face holds the trigger of epic (rule 702.50a).
const EPIC_SPELLS: u32 = 1 << 1;
/// A program reads which creatures convoked a spell.
const CONVOKE_RECORDS: u32 = 1 << 2;
/// A permanent has a printed ability that triggers as its controller loses it.
const CONTROL_LOSS_WATCHERS: u32 = 1 << 3;
/// An ability that works only in a graveyard states a count rule.
const GRAVEYARD_COUNT_RULES: u32 = 1 << 4;
/// A program asks an object how it was cast, so a permanent keeps that of its
/// spell (rule 400.7d).
const CAST_ORIGINS: u32 = 1 << 5;
/// A spell asks what produced the mana that pays it, so each unit notes its
/// producer.
const MANA_PRODUCERS: u32 = 1 << 6;
/// A static rule reveals the first card that a player draws in a turn.
const FIRST_DRAW_REVEALS: u32 = 1 << 7;
/// A program asks who put counters on a permanent this turn.
const COUNTER_ACTORS: u32 = 1 << 8;
/// A program asks how much excess damage an object was dealt this turn.
const EXCESS_DAMAGE_AMOUNTS: u32 = 1 << 9;
/// A trigger counts the events of a turn of a player, which are kept for no
/// other program.
const EVENT_TALLIES: u32 = 1 << 10;
/// A trigger asks whether a permanent became tapped earlier in this turn.
const TAP_ORDINALS: u32 = 1 << 11;
/// A program asks how a card came into a graveyard this turn: by a discard, a
/// cycling.
const ARRIVAL_CAUSES: u32 = 1 << 12;
/// A program asks the name of a permanent that left the battlefield.
const DEPARTED_NAMES: u32 = 1 << 13;
/// A predicate reads whether a permanent turned face up during this turn.
const FACE_UP_CHANGES: u32 = 1 << 14;
/// At least one predicate asks which objects took noncombat damage this turn.
const NONCOMBAT_DAMAGE: u32 = 1 << 15;
/// A count of moves asks for a keyword of a permanent that arrived or left, or
/// whether it was modified.
const MOVED_TRAITS: u32 = 1 << 16;
const MORE: u32 = PREVENTION_PROHIBITIONS
    | EPIC_SPELLS
    | CONVOKE_RECORDS
    | CONTROL_LOSS_WATCHERS
    | GRAVEYARD_COUNT_RULES
    | CAST_ORIGINS
    | MANA_PRODUCERS
    | FIRST_DRAW_REVEALS
    | COUNTER_ACTORS
    | EXCESS_DAMAGE_AMOUNTS
    | TAP_ORDINALS
    | ARRIVAL_CAUSES
    | DEPARTED_NAMES
    | FACE_UP_CHANGES
    | NONCOMBAT_DAMAGE
    | EVENT_TALLIES
    | MOVED_TRAITS;
/// A pack stores these flags in 22 bits.
const _: () = assert!(MORE >> 22 == 0);

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ReleaseFlags {
    bits: u32,
    /// One bit for each `PlayerAction` tag that an ability watches.
    player_actions: u32,
    /// The smallest spell limit of any program.
    minimum_spell_limit: Option<u16>,
    /// The flags of `MORE`.
    more: u32,
}

impl ReleaseFlags {
    /// Read every program, ability and face of a catalog.
    #[must_use]
    pub fn of(catalog: &DefinitionCatalog) -> Self {
        Self::default().extended(catalog, 0, 0, 0)
    }

    /// Add the rows after an unchanged prefix of `catalog`, whose flags these
    /// are. The counts are those of the prefix.
    #[must_use]
    pub fn extended(
        mut self,
        catalog: &DefinitionCatalog,
        programs: usize,
        abilities: usize,
        faces: usize,
    ) -> Self {
        for program in catalog.programs.iter().skip(programs) {
            self.add_program(program);
        }
        for ability in catalog.abilities.iter().skip(abilities) {
            self.add_ability(catalog, ability);
        }
        for face in catalog.faces.iter().skip(faces) {
            self.set(PROWL, face.prowl_cost.is_some());
        }
        self
    }

    fn add_static_rules(&mut self, program: &vizier_rules::Program) {
        match decode_static_restriction(program).ok() {
            Some(StaticRestriction::RevealFirstDraw { .. }) => self.more |= FIRST_DRAW_REVEALS,
            // A draw that a rule can replace asks its player, as dredge does.
            Some(StaticRestriction::Dredge { .. }) => self.bits |= REPLACEABLE_DRAWS,
            Some(StaticRestriction::DrawRule(rule)) => {
                self.bits |= REPLACEABLE_DRAWS | DRAW_BODIES;
                self.set(FIRST_DRAW_EXCEPTIONS, rule.except_first_in_draw_step);
            }
            Some(StaticRestriction::CantCastSpellsOrPlayLandsFromOriginalExpansion { .. }) => {
                self.bits |= PROHIBITS_EXPANSIONS;
            }
            Some(
                StaticRestriction::CastingAbility(_)
                | StaticRestriction::GraveyardCardsCantBeTargeted,
            ) => self.bits |= GRAVEYARD_CARD_RULES,
            Some(StaticRestriction::SpellLimitPerTurn { maximum, .. }) => {
                self.minimum_spell_limit = Some(
                    self.minimum_spell_limit
                        .map_or(maximum, |prior| prior.min(maximum)),
                );
            }
            _ => {}
        }
        self.set(GUARDED_STATICS, counts_inline(program));
        self.set(
            STATIC_MANA_PERMISSIONS,
            decode_static_mana_permission(program).is_ok(),
        );
        self.set(
            STATIC_COST_MODIFIERS,
            decode_static_cost_modifier(program).is_ok(),
        );
        self.set(
            ENTRY_ABILITY_GRANTS,
            crate::riot::decode(program) == Some(StaticOperation::Riot),
        );
        match crate::decode_static_look_rule(program) {
            Some(crate::StaticLookRule::ExiledWithSource) => self.bits |= LOOKS_AT_EXILE_RECORD,
            Some(crate::StaticLookRule::FaceDownCreatures(_)) => {
                self.bits |= LOOKS_AT_FACE_DOWN_CREATURES;
            }
            None => {}
        }
    }

    fn add_program(&mut self, program: &vizier_rules::Program) {
        self.watch_event_tallies(program);
        self.add_static_rules(program);
        let operations = &program.operations;
        self.set(
            LINKED_SPELL_TRIGGERS,
            any_operation(operations, &|operation| {
                matches!(
                    operation,
                    Operation::ChangeSpell { next: Some(next), changes, .. }
                        if next
                            .standing
                            .is_some_and(|rule| rule.span == StandingSpan::Static)
                            && changes.iter().any(vizier_rules::SpellChange::grants_trigger)
                )
            }),
        );
        self.set(
            COUNT_RULES,
            any_operation(operations, &|operation| {
                matches!(
                    operation,
                    Operation::EmitProhibition {
                        act: vizier_rules::ProhibitedAct::ReplaceCount,
                        ..
                    }
                )
            }),
        );
        self.set_more(
            PREVENTION_PROHIBITIONS,
            any_operation(operations, &|operation| {
                matches!(
                    operation,
                    Operation::EmitProhibition {
                        act: vizier_rules::ProhibitedAct::DamageUnpreventable { .. },
                        ..
                    }
                )
            }),
        );
        self.set(
            OTHERS_LIFE_GAIN_RULES,
            any_operation(operations, &|operation| {
                matches!(
                    operation,
                    Operation::EmitRestriction {
                        kind: RestrictionKind::ReplaceLifeGain,
                        ..
                    }
                )
            }),
        );
        self.set(
            SPELL_DAMAGE_SOURCES,
            any_operation(operations, &|operation| {
                matches!(
                    operation,
                    Operation::ConstCapturedRule {
                        value: CapturedRuleKind::ExileDamagedBySourceInsteadOfDying
                            | CapturedRuleKind::ExilePermanentsDamagedBySourceInsteadOfDying,
                        ..
                    }
                )
            }),
        );
        self.set(
            DUPLICATES,
            any_operation(operations, &|operation| {
                matches!(
                    operation,
                    Operation::ApplyAction {
                        kind: ActionKind::DoubleTeam | ActionKind::ConjureDuplicate,
                        ..
                    }
                )
            }),
        );
        self.set(
            ATTACK_ELIGIBILITY,
            any_operation(operations, &|operation| {
                matches!(
                    operation,
                    Operation::Query {
                        kind: QueryKind::ObjectCouldAttackThisTurn
                            | QueryKind::DefendingPlayer
                            | QueryKind::AttackedRecipient
                            | QueryKind::PlayerAttackedPlayerThisTurn
                            | QueryKind::PlayerAttackedPlayerLastTurn,
                        ..
                    }
                )
            }),
        );
        self.set(
            CONTROL_ACQUISITION,
            any_operation(operations, &|operation| {
                matches!(
                    operation,
                    Operation::Query {
                        kind: QueryKind::ObjectAcquiredByThisTurn,
                        ..
                    }
                )
            }),
        );
        self.set(
            PLAYER_ACTS,
            any_operation(operations, &|operation| {
                matches!(
                    operation,
                    Operation::Query {
                        kind: QueryKind::PlayerFact
                            | QueryKind::PlayerExtreme
                            | QueryKind::PlayerAttackedPlayerLastTurn,
                        ..
                    }
                )
            }),
        );
        if reads_player_fact(operations, PlayerFact::SpellsCastThisGame)
            || reads_player_fact(operations, PlayerFact::LifeGainedThisGame)
            || reads_player_fact(operations, PlayerFact::TurnsBegun)
            || any_operation(operations, &|operation| {
                matches!(
                    operation,
                    Operation::Query {
                        kind: QueryKind::PlayerAttackedPlayerLastTurn,
                        ..
                    }
                )
            })
        {
            self.player_actions |= GAME_TOTALS;
        }
        self.set(
            EXCESS_DAMAGE_WATCHERS,
            reads_player_fact(operations, PlayerFact::ExcessDamagedPermanents),
        );
        self.set_more(
            EXCESS_DAMAGE_AMOUNTS,
            any_operation(operations, &asks_excess_amount),
        );
        self.set(
            MOVES,
            any_operation(operations, &|op| {
                reads_moves(op) || reads_cast_names(operations, op)
            }),
        );
        self.watch_arrival_causes(operations);
        self.set_more(MOVED_TRAITS, any_operation(operations, &asks_moved_traits));
        self.set_more(
            DEPARTED_NAMES,
            any_operation(operations, &asks_departed_name),
        );
        self.set_more(
            FACE_UP_CHANGES,
            any_operation(operations, &|operation| {
                tests_damage_party_or_operation(operation, reads_face_up)
            }),
        );
        self.set_more(
            NONCOMBAT_DAMAGE,
            any_operation(operations, &|operation| {
                tests_damage_party_or_operation(operation, asks_noncombat_damage)
            }),
        );
        if any_operation(operations, &|operation| {
            matches!(
                operation,
                Operation::EmitRestriction {
                    kind: RestrictionKind::CantAttackPlayerItAttacked,
                    ..
                }
            )
        }) || any_operation(operations, &asks_combat_acts)
            || any_operation(operations, &asks_mills)
        {
            self.player_actions |= OBJECT_HAPPENINGS;
        }
        self.set(
            CASTING_MANA_RECORDS,
            any_operation(operations, &|operation| {
                matches!(
                    operation,
                    Operation::Query {
                        kind: QueryKind::PermanentCastingMana,
                        ..
                    }
                )
            }),
        );
        self.set_more(CONVOKE_RECORDS, asks_convokers(operations));
        self.set_more(CAST_ORIGINS, any_operation(operations, &asks_cast_origin));
        self.set_more(
            MANA_PRODUCERS,
            any_operation(operations, &|operation| {
                matches!(
                    operation,
                    Operation::EmitRestriction {
                        kind: RestrictionKind::SpellPaidOnlyWith,
                        ..
                    }
                )
            }),
        );
        self.watch_counter_puts(any_operation(operations, &|operation| {
            operation_tests(operation, asks_counter_puts)
                // A permission for the turns with a lore counter of the player.
                || matches!(operation, Operation::EmitPlayPermission { permission, .. }
                    if permission.window == PlayWindow::LoreOnSource)
        }));
        self.set(
            CASTING_SOURCE_RECORDS,
            any_operation(operations, &asks_mana_sources),
        );
        self.set(
            ABILITY_RESOLUTIONS,
            any_operation(operations, &reads_own_resolutions),
        );
    }

    fn add_ability(&mut self, catalog: &DefinitionCatalog, ability: &AbilityDefinition) {
        if let Some(trigger) = ability.trigger.as_ref() {
            self.set_more(
                CONTROL_LOSS_WATCHERS,
                trigger.observes(TriggerEventKind::ControllerChanged)
                    && trigger.from_zone == Some(crate::AbilityZone::Battlefield),
            );
            for event in std::iter::once(&trigger.event).chain(&trigger.additional_events) {
                if matches!(
                    trigger.observation_condition,
                    Some(
                        crate::TriggerObservationCondition::FirstForObjectThisTurn
                            | crate::TriggerObservationCondition::FriendlyTargetOrdinal(_)
                    )
                ) {
                    self.player_actions |= OBJECT_HAPPENINGS;
                }
                self.set_more(
                    TAP_ORDINALS,
                    *event == TriggerEventKind::PermanentTapped
                        && trigger.observation_condition
                            == Some(crate::TriggerObservationCondition::FirstForObjectThisTurn),
                );
                if matches!(event, TriggerEventKind::ObjectAct(_)) {
                    self.player_actions |= OBJECT_ACTS;
                }
                // The record of this act names who turned the permanent up.
                self.set(
                    PLAYER_ACTS,
                    *event == TriggerEventKind::PlayerAction(PlayerAction::TurnFaceUp),
                );
                if let TriggerEventKind::PlayerAction(action) = event
                    && action.has_release_flag()
                {
                    self.player_actions |= 1 << action.tag();
                    // What a player expended is read from the turn history.
                    self.set(PLAYER_ACTS, *action == PlayerAction::Expend);
                }
            }
            self.set(
                FIRST_DRAW_EXCEPTIONS,
                trigger.observation_condition
                    == Some(crate::TriggerObservationCondition::ExceptFirstDrawOfDrawStep),
            );
            self.set(LAND_PLAYS, trigger.observes(TriggerEventKind::LandPlayed));
            self.set(COUNTER_PLACEMENTS, trigger.watches_counters());
            self.set(
                EXCESS_DAMAGE_WATCHERS,
                matches!(
                    trigger.subject,
                    crate::TriggerSubject::MatchingDamage(watch) if watch.watches_excess()
                ),
            );
            self.set(
                STATE_TRIGGERS,
                trigger.observes(TriggerEventKind::StateTrigger),
            );
        }
        self.set_more(
            EPIC_SPELLS,
            crate::cipher_program::is_epic_trigger(catalog, ability),
        );
        self.set_more(
            GRAVEYARD_COUNT_RULES,
            counts_from_graveyard(catalog, ability),
        );
        self.set(MOVES, targets_read_arrival(ability));
        self.set_more(
            ARRIVAL_CAUSES,
            a_target_or_trigger_tests(ability, reads_arrival_cause),
        );
        if a_target_or_trigger_tests(ability, asks_combat)
            || a_target_or_trigger_tests(ability, reads_mill)
        {
            self.player_actions |= OBJECT_HAPPENINGS;
        }
        self.set(DEPARTURE_OBSERVERS, observes_departure(ability));
        self.set(TRIGGER_RULES, ability.trigger_rule.is_some());
        self.set(GUARDED_STATICS, guards_static(ability));
        self.set(COUNTED_MANA_CONDITIONS, counts_for_mana(ability));
        self.set(ENTRY_ABILITY_GRANTS, grants_replacement(catalog, ability));
        self.watch_counter_puts(ability_tests(ability, asks_counter_puts));
        self.set_more(
            NONCOMBAT_DAMAGE,
            ability_tests(ability, asks_noncombat_damage),
        );
        self.set_more(FACE_UP_CHANGES, ability_tests(ability, reads_face_up));
        // An unavailable program cannot prove that there is no source, so the
        // ordinary live checks stay enabled for it.
        self.set(
            STATIC_CONTROL_SOURCES,
            ability.static_contributions.iter().any(|contribution| {
                match catalog.static_operations(contribution.program) {
                    Ok(operations) => operations.iter().any(changes_control),
                    Err(_) => true,
                }
            }),
        );
    }

    /// "For the first time each turn" of an event of a player: the condition
    /// of the trigger counts the events, which the history then keeps.
    fn watch_event_tallies(&mut self, program: &vizier_rules::Program) {
        let counts = [
            PlayerFact::DiscardEvents,
            PlayerFact::NonlandDiscardEvents,
            PlayerFact::LandArrivalEvents,
            PlayerFact::DiceRolled,
        ];
        if counts
            .into_iter()
            .any(|fact| reads_player_fact(&program.operations, fact))
        {
            self.bits |= PLAYER_ACTS;
            self.more |= EVENT_TALLIES;
        }
    }

    /// Whether the history keeps the events of a turn of each player.
    #[must_use]
    pub const fn counts_turn_events(self) -> bool {
        self.more & EVENT_TALLIES != 0
    }

    #[must_use]
    pub const fn records_noncombat_damage(self) -> bool {
        self.more & NONCOMBAT_DAMAGE != 0
    }

    #[must_use]
    pub const fn watches_arrival_causes(self) -> bool {
        self.more & ARRIVAL_CAUSES != 0
    }

    #[must_use]
    pub const fn watches_tap_ordinals(self) -> bool {
        self.more & TAP_ORDINALS != 0
    }

    #[must_use]
    pub const fn watches_face_up_changes(self) -> bool {
        self.more & FACE_UP_CHANGES != 0
    }

    fn watch_arrival_causes(&mut self, operations: &[Operation]) {
        self.set_more(
            ARRIVAL_CAUSES,
            any_operation(operations, &asks_arrival_causes),
        );
    }

    fn watch_counter_puts(&mut self, on: bool) {
        if on {
            self.player_actions |= OBJECT_HAPPENINGS;
            self.more |= COUNTER_ACTORS;
        }
    }

    fn set(&mut self, bit: u32, on: bool) {
        if on {
            self.bits |= bit;
        }
    }

    /// The same for a flag of `MORE`.
    fn set_more(&mut self, bit: u32, on: bool) {
        if on {
            self.more |= bit;
        }
    }

    const fn has(self, bit: u32) -> bool {
        self.bits & bit != 0
    }

    /// Whether these flags turn on everything that `other` turns on.
    #[must_use]
    pub fn includes(self, other: Self) -> bool {
        self.bits & other.bits == other.bits
            && self.more & other.more == other.more
            && self.player_actions & other.player_actions == other.player_actions
            && other
                .minimum_spell_limit
                .is_none_or(|limit| self.minimum_spell_limit.is_some_and(|own| own <= limit))
    }

    pub(crate) const fn parts(self) -> (u32, u32, Option<u16>, u32) {
        (
            self.bits,
            self.player_actions,
            self.minimum_spell_limit,
            self.more,
        )
    }

    /// Whether a permanent has a printed ability that triggers as its
    /// controller loses it.
    #[must_use]
    pub const fn watches_control_loss(self) -> bool {
        self.more & CONTROL_LOSS_WATCHERS != 0
    }

    /// Whether a program reads which creatures convoked a spell.
    #[must_use]
    pub const fn records_convokers(self) -> bool {
        self.more & CONVOKE_RECORDS != 0
    }

    /// Whether a permanent keeps how its spell was cast.
    #[must_use]
    pub const fn records_cast_origins(self) -> bool {
        self.more & CAST_ORIGINS != 0
    }

    /// Whether a unit of mana notes what produced it.
    #[must_use]
    pub const fn marks_mana_producers(self) -> bool {
        self.more & MANA_PRODUCERS != 0
    }

    /// Whether a static rule reveals a player's first draw of a turn.
    #[must_use]
    pub const fn reveals_first_draws(self) -> bool {
        self.more & FIRST_DRAW_REVEALS != 0
    }

    /// Refuses a player action or a flag that this version does not know. Each
    /// of the 32 bits names a flag, so no value of `bits` is unknown.
    pub(crate) fn from_parts(
        bits: u32,
        player_actions: u32,
        minimum_spell_limit: Option<u16>,
        more: u32,
    ) -> Option<Self> {
        let known_actions = (0..=u8::MAX)
            .filter_map(PlayerAction::from_tag)
            .filter(|action| action.has_release_flag())
            .fold(
                OBJECT_ACTS | OBJECT_HAPPENINGS | GAME_TOTALS,
                |mask, action| mask | (1 << action.tag()),
            );
        let known = |value: u32, allowed: u32| value & !allowed == 0;
        (known(player_actions, known_actions) && known(more, MORE)).then_some(Self {
            bits,
            player_actions,
            minimum_spell_limit,
            more,
        })
    }

    /// Whether a spell of this pack can stop its caster from casting.
    #[must_use]
    pub const fn has_epic_spells(self) -> bool {
        self.more & EPIC_SPELLS != 0
    }

    #[must_use]
    pub const fn has_replaceable_draws(self) -> bool {
        self.has(REPLACEABLE_DRAWS)
    }

    /// Whether a rule reads which draw of a draw step is the first one.
    #[must_use]
    pub const fn has_first_draw_exceptions(self) -> bool {
        self.has(FIRST_DRAW_EXCEPTIONS)
    }

    /// Whether a permanent can replace the life gain of a player who does
    /// not control it.
    #[must_use]
    pub const fn replaces_others_life_gain(self) -> bool {
        self.has(OTHERS_LIFE_GAIN_RULES)
    }

    /// Whether a rule can change a number of counters or of tokens.
    #[must_use]
    pub const fn has_count_rules(self) -> bool {
        self.has(COUNT_RULES)
    }

    /// Whether a count rule works only while its card is in a graveyard.
    #[must_use]
    pub const fn has_graveyard_count_rules(self) -> bool {
        self.more & GRAVEYARD_COUNT_RULES != 0
    }

    /// Whether a rule asks which permanents a spell dealt damage to, so that
    /// the damage history names a spell as the source.
    #[must_use]
    pub const fn records_spell_damage_sources(self) -> bool {
        self.has(SPELL_DAMAGE_SOURCES)
    }

    /// Whether a rule can put a body in place of a draw.
    #[must_use]
    pub const fn has_draw_bodies(self) -> bool {
        self.has(DRAW_BODIES)
    }

    /// Whether an ability permits looking at its face-down exiled cards.
    #[must_use]
    pub const fn looks_at_exile_record(self) -> bool {
        self.has(LOOKS_AT_EXILE_RECORD)
    }

    /// Whether an ability permits looking at face-down creatures.
    #[must_use]
    pub const fn looks_at_face_down_creatures(self) -> bool {
        self.has(LOOKS_AT_FACE_DOWN_CREATURES)
    }

    #[must_use]
    pub const fn prohibits_expansions(self) -> bool {
        self.has(PROHIBITS_EXPANSIONS)
    }

    #[must_use]
    pub const fn has_static_mana_permissions(self) -> bool {
        self.has(STATIC_MANA_PERMISSIONS)
    }

    #[must_use]
    pub const fn has_static_cost_modifiers(self) -> bool {
        self.has(STATIC_COST_MODIFIERS)
    }

    /// Whether a program or a shared predicate guards, counts for or selects
    /// for any static ability.
    #[must_use]
    pub const fn guards_static_abilities(self) -> bool {
        self.has(GUARDED_STATICS)
    }

    #[must_use]
    pub const fn has_counted_mana_conditions(self) -> bool {
        self.has(COUNTED_MANA_CONDITIONS)
    }

    #[must_use]
    pub const fn has_prowl(self) -> bool {
        self.has(PROWL)
    }

    #[must_use]
    pub const fn grants_entry_abilities(self) -> bool {
        self.has(ENTRY_ABILITY_GRANTS)
    }

    #[must_use]
    pub const fn has_static_control_sources(self) -> bool {
        self.has(STATIC_CONTROL_SOURCES)
    }

    #[must_use]
    pub const fn tracks_control_acquisition(self) -> bool {
        self.has(CONTROL_ACQUISITION)
    }

    /// Whether a program conjures a duplicate, which can be of any card.
    #[must_use]
    pub const fn conjures_duplicates(self) -> bool {
        self.has(DUPLICATES)
    }

    #[must_use]
    pub const fn tracks_attack_eligibility(self) -> bool {
        self.has(ATTACK_ELIGIBILITY)
    }

    /// Whether a program counts this turn's moves, so their facts are kept.
    #[must_use]
    pub const fn tracks_moves(self) -> bool {
        self.has(MOVES)
    }

    /// Whether a program asks the name of a permanent that left the
    /// battlefield, so that departure records keep names.
    #[must_use]
    pub const fn tracks_departed_names(self) -> bool {
        self.more & DEPARTED_NAMES != 0
    }

    /// Whether a count of moves asks for the keywords of the permanents, or
    /// whether they were modified.
    #[must_use]
    pub const fn keeps_moved_traits(self) -> bool {
        self.more & MOVED_TRAITS != 0
    }

    /// Whether a program reads the mana spent for a permanent's spell.
    #[must_use]
    pub const fn tracks_casting_mana(self) -> bool {
        self.has(CASTING_MANA_RECORDS)
    }

    /// Whether a program asks for the sources of the mana spent on an
    /// object, so that a permanent keeps those of its spell.
    #[must_use]
    pub const fn tracks_casting_mana_sources(self) -> bool {
        self.has(CASTING_SOURCE_RECORDS)
    }

    /// Whether a program reads how often its ability has resolved this turn.
    #[must_use]
    pub const fn tracks_ability_resolutions(self) -> bool {
        self.has(ABILITY_RESOLUTIONS)
    }

    /// Whether a program reads what a player did this turn.
    #[must_use]
    pub const fn tracks_player_acts(self) -> bool {
        self.has(PLAYER_ACTS)
    }

    /// Whether a program reads a total of the whole game.
    #[must_use]
    pub const fn reads_game_totals(self) -> bool {
        self.player_actions & GAME_TOTALS != 0
    }

    #[must_use]
    pub const fn watches_land_plays(self) -> bool {
        self.has(LAND_PLAYS)
    }

    #[must_use]
    pub const fn watches_any_player_action(self) -> bool {
        self.player_actions & !(OBJECT_ACTS | OBJECT_HAPPENINGS | GAME_TOTALS) != 0
    }

    #[must_use]
    pub const fn watches_player_action(self, action: PlayerAction) -> bool {
        action.has_release_flag() && self.player_actions & (1 << action.tag()) != 0
    }

    #[must_use]
    pub const fn watches_object_acts(self) -> bool {
        self.player_actions & OBJECT_ACTS != 0
    }

    #[must_use]
    pub const fn watches_object_happenings(self) -> bool {
        self.player_actions & OBJECT_HAPPENINGS != 0
    }

    #[must_use]
    pub const fn watches_counter_actors(self) -> bool {
        self.more & COUNTER_ACTORS != 0
    }

    #[must_use]
    pub const fn watches_counter_placement(self) -> bool {
        self.has(COUNTER_PLACEMENTS)
    }

    #[must_use]
    pub const fn has_state_triggers(self) -> bool {
        self.has(STATE_TRIGGERS)
    }

    /// Whether an ability or a program counts excess damage, which is read
    /// before the damage is dealt (rule 120.10).
    #[must_use]
    pub const fn watches_excess_damage(self) -> bool {
        self.has(EXCESS_DAMAGE_WATCHERS) || self.records_excess_amounts()
    }

    /// Whether each damaged object keeps the excess damage of the turn.
    #[must_use]
    pub const fn records_excess_amounts(self) -> bool {
        self.more & EXCESS_DAMAGE_AMOUNTS != 0
    }

    #[must_use]
    pub const fn has_limited_departure_observers(self) -> bool {
        self.has(DEPARTURE_OBSERVERS)
    }

    /// Whether a card of the release states a rule about the cards of
    /// graveyards: a casting ability it gives them or a targeting ban.
    #[must_use]
    pub const fn rules_graveyard_cards(self) -> bool {
        self.has(GRAVEYARD_CARD_RULES)
    }

    /// Whether a static rule of the release says that damage can't be
    /// prevented, which each damage event then asks the live rules for.
    #[must_use]
    pub const fn forbids_damage_prevention(self) -> bool {
        self.more & PREVENTION_PROHIBITIONS != 0
    }

    /// Whether a static rule gives spells a triggered ability, which each
    /// cast then asks the live rules for.
    #[must_use]
    pub const fn links_spell_triggers(self) -> bool {
        self.has(LINKED_SPELL_TRIGGERS)
    }

    /// Whether a static ability changes how often abilities trigger.
    #[must_use]
    pub const fn has_trigger_rules(self) -> bool {
        self.has(TRIGGER_RULES)
    }

    /// Below this count no live source can prohibit another spell.
    #[must_use]
    pub const fn minimum_spell_limit(self) -> Option<u16> {
        self.minimum_spell_limit
    }
}

/// Whether a program asks a player for `fact`: a query whose selector is the
/// number of the fact. Work: one pass over the program for each constant with
/// that number.
fn reads_player_fact(operations: &[Operation], fact: PlayerFact) -> bool {
    any_operation(operations, &|constant| {
        matches!(constant, Operation::ConstInt { out, value }
            if *value == i64::from(fact.tag())
                && any_operation(operations, &|query| matches!(query,
                    Operation::Query { kind: QueryKind::PlayerFact, inputs, .. }
                        if inputs.get(1) == Some(out))))
    })
}

/// Whether an operation selects or allows cards that were milled, or discarded.
fn asks_mills(operation: &Operation) -> bool {
    matches!(operation, Operation::SelectMatching { predicate, .. }
                | Operation::SelectEntering { predicate, .. }
            if reads_mill(predicate))
        || matches!(operation, Operation::EmitPlayPermission { predicate: Some(predicate), .. }
            if reads_mill(predicate))
}

/// Whether an operation selects or allows cards by a discard.
fn asks_arrival_causes(operation: &Operation) -> bool {
    matches!(operation, Operation::SelectMatching { predicate, .. }
                | Operation::SelectEntering { predicate, .. }
            if reads_arrival_cause(predicate))
        || matches!(operation, Operation::EmitPlayPermission { predicate: Some(predicate), .. }
            if reads_arrival_cause(predicate))
}

fn reads_arrival_cause(predicate: &ObjectPredicate) -> bool {
    matches!(
        predicate,
        ObjectPredicate::State(ObjectStateFact::DiscardedThisTurn)
    ) || predicate.children().iter().any(reads_arrival_cause)
}

fn reads_mill(predicate: &ObjectPredicate) -> bool {
    matches!(
        predicate,
        ObjectPredicate::State(
            ObjectStateFact::MilledThisTurn | ObjectStateFact::DiscardedThisTurn
        )
    ) || predicate.children().iter().any(reads_mill)
}

fn asks_departed_name(operation: &Operation) -> bool {
    let Operation::CountMoves {
        moves,
        predicate: Some(predicate),
        ..
    } = operation
    else {
        return false;
    };
    let mut named = false;
    predicate.visit(&mut |atom| named |= matches!(atom, ObjectPredicate::CardName(_)));
    named && moves.leaves_battlefield()
}

/// Only a spell offer can read a cast name. Its fifth operand is the
/// constant face code. Conservatively retain history for a computed code.
fn reads_cast_names(operations: &[Operation], operation: &Operation) -> bool {
    let Operation::ApplyAction {
        kind: ActionKind::OfferPlays,
        inputs,
        ..
    } = operation
    else {
        return false;
    };
    !any_operation(operations, &|constant| {
        matches!(constant, Operation::ConstInt { out, value }
            if inputs.get(4) == Some(out)
                && u32::try_from(*value).ok()
                    .and_then(vizier_rules::OfferFace::from_code)
                    .is_some_and(|face| !face.name_cast_this_turn))
    })
}

/// Whether an operation counts moves, asks about the first spell of a turn, or
/// selects cards by how they arrived.
fn reads_moves(operation: &Operation) -> bool {
    // Damage is recorded whether or not a program reads it. A permission for
    // turns with an attack reads the recorded attackers.
    matches!(operation, Operation::CountMoves { moves, .. }
        if moves.event != HistoryEvent::DamageTaken)
        || matches!(operation, Operation::EmitPlayPermission { permission, .. }
            if matches!(permission.window,
                PlayWindow::Attacked(_) | PlayWindow::AttackedWithSource))
        // A limit of one spell a turn reads the spells cast before.
        || matches!(
            operation,
            Operation::EmitProhibition {
                act: ProhibitedAct::CastAnotherSpell(_),
                ..
            }
        )
        || matches!(operation, Operation::ChangeSpell { next: Some(next), .. }
            if next.standing.is_some_and(|rule| rule.frequency == SpellFrequency::FirstEachTurn))
        || operation_tests(operation, reads_arrival)
}

/// Whether the operation asks for a trait of a permanent that arrived or left.
/// The record of a cast always keeps the keywords of its spell.
fn asks_moved_traits(operation: &Operation) -> bool {
    matches!(operation, Operation::CountMoves { moves, predicate: Some(predicate), .. }
        if !matches!(moves.event, HistoryEvent::Move { to: Some(HistoryZone::Stack), .. })
            && vizier_rules::reads_moved_traits(predicate))
}

/// Whether a predicate that the operation selects or rules by passes `test`.
fn operation_tests(operation: &Operation, test: fn(&ObjectPredicate) -> bool) -> bool {
    matches!(operation, Operation::SelectMatching { predicate, .. }
            | Operation::SelectEntering { predicate, .. }
        if test(predicate))
        || matches!(operation, Operation::CountMoves { predicate: Some(predicate), .. }
                | Operation::EmitProhibition { predicate: Some(predicate), .. }
                | Operation::EmitSpellCostAdjustment { predicate: Some(predicate), .. }
                | Operation::EmitPlayPermission { predicate: Some(predicate), .. }
                | Operation::EmitGraveyardExile { predicate: Some(predicate), .. }
            if test(predicate))
        || matches!(operation, Operation::EmitProtection { quality, .. }
            if test(quality))
}

fn reads_face_up(predicate: &ObjectPredicate) -> bool {
    matches!(
        predicate,
        ObjectPredicate::State(ObjectStateFact::TurnedFaceUpThisTurn)
    ) || predicate.children().iter().any(reads_face_up)
}

fn tests_damage_party_or_operation(
    operation: &Operation,
    test: fn(&ObjectPredicate) -> bool,
) -> bool {
    if let Operation::EmitDamageRule { rule } = operation {
        return rule.events.iter().any(|event| {
            std::iter::once(&event.source)
                .chain(&event.objects)
                .any(|party| {
                    matches!(party, DamageParty::Described { predicate, .. }
                        if test(predicate))
                })
        });
    }
    operation_tests(operation, test)
}

/// Whether the predicate asks which counters were put on an object this turn.
fn asks_counter_puts(predicate: &ObjectPredicate) -> bool {
    matches!(predicate, ObjectPredicate::CountersPut { .. })
        || predicate.children().iter().any(asks_counter_puts)
}

fn asks_noncombat_damage(predicate: &ObjectPredicate) -> bool {
    matches!(
        predicate,
        ObjectPredicate::State(ObjectStateFact::WasDealtNoncombatDamageThisTurn)
    ) || predicate.children().iter().any(asks_noncombat_damage)
}

/// Whether a target, trigger or affected set of the ability uses this predicate.
fn ability_tests(ability: &AbilityDefinition, test: fn(&ObjectPredicate) -> bool) -> bool {
    a_target_or_trigger_tests(ability, test)
        || ability.trigger.as_ref().is_some_and(|trigger| {
            matches!(&trigger.observation_condition,
                Some(crate::TriggerObservationCondition::DamagedPermanent(target)
                    | crate::TriggerObservationCondition::DamageEqualsToughness(target))
                    if target_tests(target, test))
        })
        || ability.static_contributions.iter().any(|contribution| {
            let selector = contribution.selector.predicate.as_deref();
            selector.is_some_and(|definition| test(&definition.predicate))
        })
}

/// Whether a target of the ability is a card selected by how it arrived. A
/// target has no selection operation, so the program test does not see it.
///
/// Work: one visit of each target group of the ability.
fn targets_read_arrival(ability: &AbilityDefinition) -> bool {
    a_target_or_trigger_tests(ability, reads_arrival)
}

pub(crate) fn a_target_or_trigger_tests(
    ability: &AbilityDefinition,
    test: fn(&ObjectPredicate) -> bool,
) -> bool {
    ability
        .trigger
        .as_ref()
        .and_then(|trigger| trigger.object_filter.as_ref())
        .is_some_and(|target| target_tests(target, test))
        || ability
            .targets
            .iter()
            .chain(
                ability
                    .mode_choice
                    .iter()
                    .flat_map(|choice| &choice.modes)
                    .flat_map(|mode| &mode.targets),
            )
            .any(|group| target_tests(&group.predicate, test))
}

/// Whether any target of the ability (direct or on a mode) draws from `domain`.
pub(crate) fn a_target_domain(
    ability: &AbilityDefinition,
    wanted: crate::TargetObjectDomain,
) -> bool {
    ability
        .targets
        .iter()
        .chain(
            ability
                .mode_choice
                .iter()
                .flat_map(|choice| &choice.modes)
                .flat_map(|mode| &mode.targets),
        )
        .any(|group| target_uses_domain(&group.predicate, wanted))
}

fn target_uses_domain(target: &TargetPredicate, wanted: crate::TargetObjectDomain) -> bool {
    if let TargetPredicate::SameController(each)
    | TargetPredicate::SameOwner(each)
    | TargetPredicate::Related { inner: each, .. }
    | TargetPredicate::UpToCount { inner: each, .. } = target
    {
        return target_uses_domain(each, wanted);
    }
    if let TargetPredicate::KindsMatching { kinds, .. } = target {
        return kinds.iter().any(|(domain, _)| *domain == wanted);
    }
    matches!(
        target,
        TargetPredicate::ObjectMatching { domain, .. } if *domain == wanted
    )
}

fn target_tests(target: &TargetPredicate, test: fn(&ObjectPredicate) -> bool) -> bool {
    if let TargetPredicate::SameController(each)
    | TargetPredicate::SameOwner(each)
    | TargetPredicate::Related { inner: each, .. }
    | TargetPredicate::UpToCount { inner: each, .. } = target
    {
        return target_tests(each, test);
    }
    if let TargetPredicate::KindsMatching { kinds, .. } = target {
        return kinds.iter().any(|(_, predicate)| test(predicate));
    }
    matches!(
        target,
        TargetPredicate::ObjectMatching { predicate, .. }
            if test(predicate)
    )
}

fn reads_arrival(predicate: &ObjectPredicate) -> bool {
    matches!(
        predicate,
        ObjectPredicate::State(
            ObjectStateFact::PutIntoGraveyardThisTurn
                | ObjectStateFact::PutIntoGraveyardFromBattlefieldThisTurn
                | ObjectStateFact::MilledThisTurn
                | ObjectStateFact::DiscardedThisTurn
                | ObjectStateFact::PutIntoGraveyardFromLibraryThisTurn
        )
    ) || matches!(
        predicate,
        ObjectPredicate::ActedWith { .. }
            | ObjectPredicate::Compare {
                number: vizier_rules::ObjectNumber::CastPositionThisTurn,
                ..
            }
    ) || predicate.children().iter().any(reads_arrival)
}

/// Whether a static ability runs a program: a guard of the ability or of a
/// contribution, or the count that a contribution multiplies.
fn guards_static(ability: &AbilityDefinition) -> bool {
    // A rule that the engine reads from the ability keeps its guard there.
    (ability.kind == AbilityKind::Static && ability.programs.condition.is_some())
        || ability.static_contributions.iter().any(|contribution| {
            contribution.value.is_some()
                || contribution.selector.predicate.is_some()
                || contribution.condition.as_ref().is_some_and(|condition| {
                    matches!(condition.quantifier, PermanentSetQuantifier::Program(_))
                })
        })
}

/// Whether the engine runs a part of this program to count a number of a
/// static rule: the bound of an offered cost or an operand of a block rule.
fn counts_inline(program: &vizier_rules::Program) -> bool {
    use crate::{RuleOperand, StaticOperation};
    crate::offer_bound(program).is_some()
        || matches!(
            crate::static_block_rule::decode(program),
            Some(
                StaticOperation::CantBeBlockedByDescribed { operands, .. }
                    | StaticOperation::CantBlockDescribed { operands, .. }
                    | StaticOperation::RequiredBlockers { operands, .. }
                    | StaticOperation::DraggedAttackers { operands, .. }
                    | StaticOperation::RequiredCompanion { operands, .. }
            ) if operands.iter().any(|operand| matches!(operand, RuleOperand::Counted { .. }))
        )
}

/// Whether a mana ability has a condition that counts objects.
fn counts_for_mana(ability: &AbilityDefinition) -> bool {
    ability.activation.as_ref().is_some_and(|activation| {
        activation.is_mana_ability
            && activation.conditions.iter().any(|condition| {
                matches!(
                    condition.value,
                    ActivationConditionValue::ActivatorObjectCount(_)
                        | ActivationConditionValue::AbilityConditionProgram
                )
            })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_noncombat_damage_predicate_requests_the_extra_record() {
        let any_damage = ObjectPredicate::State(ObjectStateFact::WasDealtDamageThisTurn);
        assert!(!asks_noncombat_damage(&any_damage));
        let fact = ObjectPredicate::State(ObjectStateFact::WasDealtNoncombatDamageThisTurn);
        assert!(asks_noncombat_damage(&ObjectPredicate::Not(Box::new(fact))));
        let flags = ReleaseFlags::from_parts(0, 0, None, NONCOMBAT_DAMAGE).unwrap();
        assert!(flags.records_noncombat_damage());
        assert!(!flags.watches_object_happenings());
        assert!(!ReleaseFlags::default().records_noncombat_damage());
    }

    #[test]
    fn a_player_act_has_one_bit_of_its_own_or_no_flag() {
        let shared = OBJECT_ACTS | OBJECT_HAPPENINGS | GAME_TOTALS;
        let mut taken = shared;
        for action in (0..=u8::MAX).filter_map(PlayerAction::from_tag) {
            if action.has_release_flag() {
                let bit = 1 << action.tag();
                assert_eq!(taken & bit, 0, "{action:?}");
                taken |= bit;
                let flags = ReleaseFlags::from_parts(0, bit, None, 0).unwrap();
                assert!(flags.watches_player_action(action));
            } else {
                let every = ReleaseFlags {
                    player_actions: u32::MAX,
                    ..ReleaseFlags::default()
                };
                assert!(!every.watches_player_action(action), "{action:?}");
            }
        }
        assert!(ReleaseFlags::from_parts(0, taken, None, 0).is_some());
    }
}
