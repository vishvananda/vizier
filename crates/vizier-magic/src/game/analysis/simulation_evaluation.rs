//! Public lifecycle facts needed by a replaceable value evaluator.

use super::HypotheticalPosition;
use crate::cardpack::EvaluationVocabulary;
use crate::state::{CardLikeRepresentation, ObjectRole, OpeningHandState, ZoneKind};
use crate::{MagicEngine, MagicView};
use std::collections::BTreeMap;
use vizier_core::{ObjectId, PlayerId};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimulationEvaluationObservation {
    pub view: MagicView,
    /// Public round counts/statuses, including after Keep. This contains no
    /// chosen bottom identities or another actor's private hand/knowledge.
    pub opening_hands: Vec<(PlayerId, OpeningHandState)>,
    /// Every permanent on the battlefield as the rules currently see it, so
    /// a keyword an Aura grants or an anthem's power count like printed ones.
    pub permanents: Vec<EvaluationPermanent>,
    /// Mana floating in each player's pool: it empties at the step's end, so
    /// at a leaf it is a source spent for nothing.
    pub floating_mana: Vec<(PlayerId, i64)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvaluationPermanent {
    pub controller: PlayerId,
    pub tapped: bool,
    pub kind: EvaluationPermanentKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EvaluationPermanentKind {
    Creature(EvaluationCreature),
    Land,
    /// An Aura or another attachment: what it does shows in the
    /// characteristics of what it is attached to, whoever controls that, so
    /// the card itself is worth nothing to its controller.
    Attachment,
    /// Anything else, priced by its mana value: its effect, if any, already
    /// shows in the characteristics of what it touches.
    Other {
        mana_value: i64,
    },
}

/// What the rules say about one creature: its current size, which of the
/// opposing creatures may block it under every restriction the engine
/// knows, and the keywords whose value is not about being blocked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvaluationCreature {
    pub power: i64,
    pub toughness: i64,
    /// Whether the current untap rules permit this creature to untap, using
    /// the characteristics it keeps after end-of-turn effects expire.
    pub untaps_normally: bool,
    /// Opposing creatures the rules let block this one, tapped or not.
    pub blockers: u32,
    pub opposing_creatures: u32,
    pub keywords: EvaluationKeywords,
}

/// A combat keyword an evaluator prices, reported when the creature's
/// characteristics carry it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EvaluationKeyword {
    FirstStrike,
    Trample,
    Indestructible,
    Defender,
    Banding,
}

impl EvaluationKeyword {
    /// Every keyword, in the order a report looks them up.
    pub const ALL: [Self; 5] = [
        Self::FirstStrike,
        Self::Trample,
        Self::Indestructible,
        Self::Defender,
        Self::Banding,
    ];

    const fn bit(self) -> u8 {
        1 << (self as u8)
    }
}

/// The combat keywords one creature carries.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EvaluationKeywords(u8);

impl EvaluationKeywords {
    #[must_use]
    pub const fn contains(self, keyword: EvaluationKeyword) -> bool {
        self.0 & keyword.bit() != 0
    }
}

impl FromIterator<EvaluationKeyword> for EvaluationKeywords {
    fn from_iter<I: IntoIterator<Item = EvaluationKeyword>>(keywords: I) -> Self {
        Self(
            keywords
                .into_iter()
                .fold(0, |bits, keyword| bits | keyword.bit()),
        )
    }
}

struct Seen<I = ()> {
    identity: I,
    controller: PlayerId,
    tapped: bool,
    kind: SeenKind,
}

enum SeenKind {
    Creature(Creature),
    Land {
        characteristics: std::sync::Arc<crate::state::CurrentCharacteristics>,
    },
    Attachment,
    Other {
        mana_value: i64,
    },
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "Independent combat features may all be present on one creature"
)]
struct Creature {
    power: i64,
    toughness: i64,
    untaps_normally: bool,
    characteristics: std::sync::Arc<crate::state::CurrentCharacteristics>,
    black: bool,
    colors: vizier_content_magic::ColorSet,
    artifact: bool,
    has_evasion: bool,
    has_landwalk: bool,
}

fn creature_evasion_flags(
    vocabulary: &EvaluationVocabulary,
    keywords: &vizier_content_magic::TypeList<vizier_content_magic::KeywordAbilityId>,
) -> (bool, bool) {
    if keywords.is_empty() {
        return (false, false);
    }
    let has = |keyword: Option<vizier_content_magic::KeywordAbilityId>| {
        keyword.is_some_and(|keyword| keywords.contains(&keyword))
    };
    let has_landwalk = vocabulary
        .walks
        .iter()
        .flatten()
        .any(|(walk, _)| keywords.contains(walk));
    let has_evasion = has_landwalk
        || has(vocabulary.flying)
        || has(vocabulary.fear)
        || has(vocabulary.intimidate)
        || has(vocabulary.skulk);
    (has_evasion, has_landwalk)
}

/// Whether `blocker` may block `attacker` under the evasion the
/// characteristics themselves express: flying against flying or reach,
/// fear against black or artifact creatures, and a landwalk against a
/// defender who controls no land of its type. These mirror the engine's
/// own predicates over one derivation per creature instead of one per
/// pair, which costs twelve microseconds; walls, protection and static
/// restrictions are not read here.
fn allows_block(
    vocabulary: &EvaluationVocabulary,
    attacker: &Creature,
    blocker: &Creature,
    defender_lands: &[vizier_content_magic::SubtypeId],
) -> bool {
    let has = |creature: &Creature, keyword: Option<vizier_content_magic::KeywordAbilityId>| {
        keyword.is_some_and(|keyword| creature.characteristics.keywords.contains(&keyword))
    };
    if has(attacker, vocabulary.flying)
        && !has(blocker, vocabulary.flying)
        && !has(blocker, vocabulary.reach)
    {
        return false;
    }
    if has(attacker, vocabulary.fear) && !blocker.black && !blocker.artifact {
        return false;
    }
    if has(attacker, vocabulary.intimidate)
        && !super::super::intimidate::allows_block(
            attacker.colors,
            blocker.colors,
            blocker.artifact,
        )
    {
        return false;
    }
    if has(attacker, vocabulary.skulk)
        && !super::super::skulk::allows_block(attacker.power, blocker.power)
    {
        return false;
    }
    !attacker.has_landwalk
        || vocabulary.walks.iter().flatten().all(|(walk, subtype)| {
            !attacker.characteristics.keywords.contains(walk) || !defender_lands.contains(subtype)
        })
}

impl crate::MagicEngine {
    /// The observation an evaluator would be given for `viewer` at this live
    /// position: the same viewer-limited facts a search leaf sees, so a
    /// position captured from a real game trains a model that will be asked
    /// about positions of exactly this shape.
    ///
    /// This clones the engine to borrow the hypothetical position's own
    /// projection path, so it belongs on a capture or diagnostic path and not
    /// inside a search.
    #[must_use]
    pub fn evaluation_observation(&self, viewer: PlayerId) -> SimulationEvaluationObservation {
        HypotheticalPosition::new(self.clone(), 0, BTreeMap::new()).observe_for_evaluation(viewer)
    }

    /// This live position as a search root over complete decisions, with no
    /// hidden information sampled: the root knows every card.
    ///
    /// This is a diagnostic and a measurement root, not how a bot plays. A
    /// deployed bot searches sampled worlds built from its own permitted
    /// observation, which is what
    /// [`semantic_belief_search`](super::semantic_belief_search) does. Use
    /// this when the question is about the search or the evaluator and
    /// hidden information is deliberately held fixed, and say so when
    /// reporting the answer.
    #[must_use]
    pub fn omniscient_search_root(&self) -> crate::bot_search::DecisionPosition {
        let mut position = HypotheticalPosition::new(self.clone(), 0, BTreeMap::new());
        // Staged through production like a materialized root, so payment
        // source classes are certified and the enumeration is the same one a
        // sampled world would offer.
        position.planning_certified = true;
        crate::bot_search::DecisionPosition::new(position).with_step_horizon()
    }
}

impl HypotheticalPosition {
    #[must_use]
    pub fn observe_for_evaluation(&self, viewer: PlayerId) -> SimulationEvaluationObservation {
        let _span = crate::state::profile::span("observe_for_evaluation");
        // The actor's search view is already built for this position; any
        // other viewer, and a leaf whose moves were never enumerated, gets a
        // projection without offers, which no evaluator reads.
        let view = match self.action_context.get() {
            Some(context) if context.view.viewer == viewer => context.view.clone(),
            _ => self.engine.project_for_evaluation(viewer),
        };
        let opening_hands = view
            .players
            .iter()
            .filter_map(|player| {
                self.engine
                    .project_opening_hand_state(player.id)
                    .map(|state| (player.id, state))
            })
            .collect();
        let query = self.engine.rules_query();
        let floating_mana = query
            .active_game()
            .player_ring
            .iter()
            .filter_map(|player| {
                let state = query.player(*player)?;
                Some((
                    *player,
                    state
                        .mana
                        .iter()
                        .map(|unit| unit.amount.get().clamp(0, 1_000))
                        .sum::<i64>(),
                ))
            })
            .collect();
        SimulationEvaluationObservation {
            view,
            opening_hands,
            permanents: evaluation_permanents_with(&self.engine, |_| (), |(), permanent| permanent),
            floating_mana,
        }
    }
}

/// The battlefield through the rules. A rollout retains the evaluator fact;
/// a live view binds the same fact to its recipient handle. Both collect once.
pub(in crate::game) fn evaluation_permanents_with<I: Copy, T>(
    engine: &MagicEngine,
    mut identity: impl FnMut(ObjectId) -> I,
    mut output: impl FnMut(I, EvaluationPermanent) -> T,
) -> Vec<T> {
    let mut results = Vec::new();
    let _ = for_each_evaluation_permanent_slow(engine, |object, permanent| {
        results.push(output(identity(object), permanent));
    });
    results
}

/// Zero-derivation fast path for evaluating a static-free battlefield whose
/// only continuous effects are unconditional Layer-7 P/T anthems. Returns
/// `Some((emitted, false))` when all permanents fit the fast representation.
fn try_for_each_static_free_permanent(
    engine: &MagicEngine,
    mut visit: impl FnMut(ObjectId, EvaluationPermanent),
) -> Option<(usize, bool)> {
    use vizier_content_magic::NumberExpr;
    let query = engine.rules_query();
    let pack = &engine.pack;
    let catalog = pack.catalog();
    let battlefield = query.objects_in(query.location(ZoneKind::Battlefield, None));
    let pt_effects = crate::state::summarize_pure_layer7_pt_effects(
        &engine.state,
        query.address().game,
        &engine.characteristic_rules,
    )?;
    engine.state.with_layer7_anthems(
        query.address().game,
        catalog,
        &engine.characteristic_rules,
        |anthems| {
            let mut total_creatures = 0_u32;
            let mut creatures_by_player: smallvec::SmallVec<[(PlayerId, u32); 4]> =
                smallvec::SmallVec::new();
            let mut creatures =
                smallvec::SmallVec::<[(ObjectId, PlayerId, i32, i32, bool); 32]>::new();
            let mut emitted = 0_usize;
            for &object in battlefield {
                let state = query.object(object)?;
                let ObjectRole::Permanent(permanent) = &state.role else {
                    return None;
                };
                if permanent.phased_out {
                    return None;
                }
                let card = state.representation.card_like()?;
                let face = catalog.face(card.face.face)?;
                let controller = permanent.base_controller;
                match (&face.power, &face.toughness) {
                    (Some(NumberExpr::Constant(p)), Some(NumberExpr::Constant(t))) => {
                        let mut power = *p;
                        let mut toughness = *t;
                        for anthem in anthems {
                            if anthem.matches(object, controller, &face.type_line, face.colors) {
                                power = power.checked_add(anthem.dp)?;
                                toughness = toughness.checked_add(anthem.dt)?;
                            }
                        }
                        for eff in &pt_effects {
                            if eff.target == object && !eff.until_end_of_turn {
                                power = power.checked_add(eff.dp)?;
                                toughness = toughness.checked_add(eff.dt)?;
                            }
                        }
                        let power_i32 = i32::try_from(power).ok()?;
                        let toughness_i32 = i32::try_from(toughness).ok()?;
                        total_creatures += 1;
                        if let Some((_, count)) = creatures_by_player
                            .iter_mut()
                            .find(|(player, _)| *player == controller)
                        {
                            *count += 1;
                        } else {
                            creatures_by_player.push((controller, 1));
                        }
                        creatures.push((
                            object,
                            controller,
                            power_i32,
                            toughness_i32,
                            permanent.tapped,
                        ));
                    }
                    (Some(_), _) | (_, Some(_)) => return None,
                    (None, None) => {
                        let kind = if pack
                            .land_type()
                            .is_some_and(|land| face.type_line.card_types.contains(&land))
                        {
                            EvaluationPermanentKind::Land
                        } else {
                            let mana_value = pack
                                .mana_value(face.id, &BTreeMap::new())
                                .map_or(0, vizier_core::CheckedI64::get);
                            EvaluationPermanentKind::Other { mana_value }
                        };
                        visit(
                            object,
                            EvaluationPermanent {
                                controller,
                                tapped: permanent.tapped,
                                kind,
                            },
                        );
                        emitted += 1;
                    }
                }
            }
            emitted += creatures.len();
            for &(object, controller, power, toughness, tapped) in &creatures {
                let own = creatures_by_player
                    .iter()
                    .find_map(|(player, count)| (*player == controller).then_some(*count))
                    .unwrap_or(0);
                let opposing = total_creatures.saturating_sub(own);
                visit(
                    object,
                    EvaluationPermanent {
                        controller,
                        tapped,
                        kind: EvaluationPermanentKind::Creature(EvaluationCreature {
                            power: i64::from(power),
                            toughness: i64::from(toughness),
                            untaps_normally: true,
                            blockers: opposing,
                            opposing_creatures: opposing,
                            keywords: EvaluationKeywords::default(),
                        }),
                    },
                );
            }
            Some((emitted, false))
        },
    )?
}

/// Visits every battlefield permanent as [`evaluation_permanents_with`] reads
/// it, without allocating an intermediate `Vec<EvaluationPermanent>`.
/// Returns `(emitted_count, skipped_any)` so direct callers know if any
/// battlefield object was skipped by a failed derivation.
pub(in crate::game) fn for_each_evaluation_permanent(
    engine: &MagicEngine,
    mut visit: impl FnMut(ObjectId, EvaluationPermanent),
) -> (usize, bool) {
    if !crate::state::verifying_memos()
        && let Some(result) = try_for_each_static_free_permanent(engine, &mut visit)
    {
        return result;
    }
    let fast_check = if crate::state::verifying_memos() {
        let mut collected = Vec::new();
        try_for_each_static_free_permanent(engine, |id, perm| collected.push((id, perm)))
            .map(|_| collected)
    } else {
        None
    };
    let mut verified_slow = fast_check.as_ref().map(|_| Vec::new());
    let mut visit_slow = |id: ObjectId, perm: EvaluationPermanent| {
        if let Some(ref mut out) = verified_slow {
            out.push((id, perm.clone()));
        }
        visit(id, perm);
    };
    let result = for_each_evaluation_permanent_slow(engine, &mut visit_slow);
    if let (Some(mut fast), Some(mut slow)) = (fast_check, verified_slow) {
        fast.sort_by_key(|(id, _)| *id);
        slow.sort_by_key(|(id, _)| *id);
        assert_eq!(
            fast, slow,
            "fast static-free evaluation permanents disagreed with full derivation"
        );
    }
    result
}

fn for_each_evaluation_permanent_slow(
    engine: &MagicEngine,
    mut visit: impl FnMut(ObjectId, EvaluationPermanent),
) -> (usize, bool) {
    let query = engine.rules_query();
    let pack = &engine.pack;
    let vocabulary = &pack.evaluation_vocabulary;
    let mut characteristics = engine.characteristic_query();
    let restrictions = engine.live_static_restrictions().unwrap_or_default();
    let untap = super::super::turn_queries::UntapQuery::new(engine, None);
    let battlefield = query.objects_in(query.location(ZoneKind::Battlefield, None));
    let mut seen = Vec::with_capacity(battlefield.len());
    let mut total_creatures = 0_u32;
    let mut creatures_by_player: smallvec::SmallVec<[(PlayerId, u32); 4]> =
        smallvec::SmallVec::new();
    let mut any_landwalk = false;
    let mut skipped_any = false;
    for object in battlefield {
        let Some(state) = query.object(*object) else {
            skipped_any = true;
            continue;
        };
        let ObjectRole::Permanent(permanent) = &state.role else {
            skipped_any = true;
            continue;
        };
        // What the permanent keeps past this turn: a pump that ends with
        // it has done what it will by the time a horizon is quiet.
        let Ok(characteristics) = characteristics.derive_settled_shared(*object) else {
            skipped_any = true;
            continue;
        };
        let controller = characteristics
            .controller
            .unwrap_or(permanent.base_controller);
        let definition = state
            .representation
            .card_like()
            .and_then(CardLikeRepresentation::card_definition);
        let kind = match (characteristics.power, characteristics.toughness) {
            (Some(power), Some(toughness)) => {
                total_creatures += 1;
                if let Some((_, count)) = creatures_by_player
                    .iter_mut()
                    .find(|(player, _)| *player == controller)
                {
                    *count += 1;
                } else {
                    creatures_by_player.push((controller, 1));
                }
                let (has_evasion, has_landwalk) =
                    creature_evasion_flags(vocabulary, &characteristics.keywords);
                any_landwalk |= has_landwalk;
                SeenKind::Creature(Creature {
                    power: power.get(),
                    toughness: toughness.get(),
                    untaps_normally: untap
                        .untaps_with_characteristics(*object, &restrictions, &characteristics)
                        .unwrap_or(true),
                    black: characteristics
                        .colors
                        .contains(vizier_content_magic::ManaColor::Black),
                    colors: characteristics.colors,
                    artifact: vocabulary.artifact.is_some_and(|artifact| {
                        characteristics.type_line.card_types.contains(&artifact)
                    }),
                    has_evasion,
                    has_landwalk,
                    characteristics,
                })
            }
            _ if definition.is_some_and(|definition| pack.is_land(definition)) => {
                SeenKind::Land { characteristics }
            }
            _ if vocabulary
                .aura
                .is_some_and(|aura| characteristics.type_line.subtypes.contains(&aura)) =>
            {
                SeenKind::Attachment
            }
            _ => SeenKind::Other {
                mana_value: definition
                    .and_then(|definition| pack.catalog().card(definition))
                    .and_then(|card| pack.mana_value(card.default_face, &BTreeMap::new()))
                    .map_or(0, vizier_core::CheckedI64::get),
            },
        };
        seen.push(Seen {
            identity: *object,
            controller,
            tapped: permanent.tapped,
            kind,
        });
    }
    // Precompute defender land subtypes once per player only when a creature
    // on the board actually has landwalk.
    let mut lands_by_player: smallvec::SmallVec<
        [(PlayerId, Vec<vizier_content_magic::SubtypeId>); 4],
    > = smallvec::SmallVec::new();
    if any_landwalk {
        for permanent in &seen {
            let SeenKind::Land { characteristics } = &permanent.kind else {
                continue;
            };
            let entry = if let Some((_, subtypes)) = lands_by_player
                .iter_mut()
                .find(|(player, _)| *player == permanent.controller)
            {
                subtypes
            } else {
                lands_by_player.push((permanent.controller, Vec::new()));
                &mut lands_by_player.last_mut().expect("pushed").1
            };
            entry.extend_from_slice(characteristics.type_line.subtypes.as_slice());
        }
    }
    let lands_of = |player: PlayerId| -> &[vizier_content_magic::SubtypeId] {
        lands_by_player
            .iter()
            .find_map(|(owner, subtypes)| (*owner == player).then_some(subtypes.as_slice()))
            .unwrap_or(&[])
    };
    let emitted = seen.len();
    for permanent in &seen {
        visit(
            permanent.identity,
            EvaluationPermanent {
                controller: permanent.controller,
                tapped: permanent.tapped,
                kind: match &permanent.kind {
                    SeenKind::Land { .. } => EvaluationPermanentKind::Land,
                    SeenKind::Attachment => EvaluationPermanentKind::Attachment,
                    SeenKind::Other { mana_value } => EvaluationPermanentKind::Other {
                        mana_value: *mana_value,
                    },
                    SeenKind::Creature(creature) => {
                        let own_creatures = creatures_by_player
                            .iter()
                            .find_map(|(player, count)| {
                                (*player == permanent.controller).then_some(*count)
                            })
                            .unwrap_or(0);
                        let opposing_creatures = total_creatures.saturating_sub(own_creatures);
                        let blockers = if !creature.has_evasion || opposing_creatures == 0 {
                            opposing_creatures
                        } else {
                            let mut allowed = 0_u32;
                            for other in seen
                                .iter()
                                .filter(|other| other.controller != permanent.controller)
                            {
                                let SeenKind::Creature(blocker) = &other.kind else {
                                    continue;
                                };
                                let defender_lands = if creature.has_landwalk {
                                    lands_of(other.controller)
                                } else {
                                    &[]
                                };
                                if allows_block(vocabulary, creature, blocker, defender_lands) {
                                    allowed += 1;
                                }
                            }
                            allowed
                        };
                        let keywords = if creature.characteristics.keywords.is_empty() {
                            EvaluationKeywords::default()
                        } else {
                            EvaluationKeyword::ALL
                                .iter()
                                .zip(&vocabulary.combat)
                                .filter(|(_, id)| {
                                    id.is_some_and(|id| {
                                        creature.characteristics.keywords.contains(&id)
                                    })
                                })
                                .map(|(keyword, _)| *keyword)
                                .collect()
                        };
                        EvaluationPermanentKind::Creature(EvaluationCreature {
                            power: creature.power,
                            toughness: creature.toughness,
                            untaps_normally: creature.untaps_normally,
                            blockers,
                            opposing_creatures,
                            keywords,
                        })
                    }
                },
            },
        );
    }
    (emitted, skipped_any)
}

/// Visits the exact public/viewer-permitted facts that
/// [`crate::bot_search::MaterialEvaluator`] reads from
/// [`SimulationEvaluationObservation`] directly against `engine`, without
/// constructing a [`MagicView`] or allocating intermediate vectors.
///
/// Returns `false` only if a battlefield permanent failed characteristic
/// derivation and no permanents were emitted (so the caller should fall back
/// to [`HypotheticalPosition::observe_for_evaluation`]).
pub(crate) fn visit_material_board<S>(
    engine: &MagicEngine,
    perspective: PlayerId,
    state: &mut S,
    mut on_player: impl FnMut(&mut S, PlayerId, i64, u32, Option<OpeningHandState>, i64),
    mut on_permanent: impl FnMut(&mut S, EvaluationPermanent),
    mut on_stack_spell: impl FnMut(&mut S, PlayerId, bool),
) -> bool {
    let query = engine.rules_query();
    for &player_id in &query.active_game().player_ring {
        let Some(player_state) = query.player(player_id) else {
            continue;
        };
        let hand_len = query
            .objects_in(query.location(ZoneKind::Hand, Some(player_id)))
            .len();
        let hand_size = u32::try_from(hand_len).unwrap_or(u32::MAX);
        let opening = Some(player_state.opening_hand);
        let floating = player_state
            .mana
            .iter()
            .map(|unit| unit.amount.get().clamp(0, 1_000))
            .sum::<i64>();
        on_player(
            state,
            player_id,
            player_state.life.get(),
            hand_size,
            opening,
            floating,
        );
    }
    let (emitted, skipped_any) = for_each_evaluation_permanent(engine, |_, permanent| {
        on_permanent(state, permanent);
    });
    if skipped_any && emitted == 0 {
        return false;
    }
    for &object in engine.stack_objects() {
        let Some(obj_state) = query.object(object) else {
            continue;
        };
        let ObjectRole::Spell(spell) = &obj_state.role else {
            continue;
        };
        if engine.owner(object).is_none() {
            continue;
        }
        let hidden_face_down = obj_state
            .representation
            .card_like()
            .is_some_and(|card| card.face.face_down.is_some())
            && !engine.viewer_controls_player(perspective, spell.controller)
            && !engine
                .object_knowledge(perspective, object)
                .contains(crate::state::KnowledgeMask::DEFINITION);
        let is_creature = !hidden_face_down
            && engine
                .card_definition(object)
                .is_some_and(|id| engine.pack.is_creature(id));
        on_stack_spell(state, spell.controller, is_creature);
    }
    true
}
