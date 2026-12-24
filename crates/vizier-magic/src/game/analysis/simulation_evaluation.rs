//! Public lifecycle facts needed by a replaceable value evaluator.

use super::HypotheticalPosition;
use crate::state::{CardLikeRepresentation, ObjectRole, OpeningHandState, ZoneKind};
use crate::{MagicEngine, MagicView};
use std::collections::BTreeMap;
use vizier_content_magic::GrantedKeyword;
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
        subtypes: Vec<vizier_content_magic::SubtypeId>,
    },
    Attachment,
    Other {
        mana_value: i64,
    },
}

struct Creature {
    power: i64,
    toughness: i64,
    untaps_normally: bool,
    keywords: vizier_content_magic::TypeList<vizier_content_magic::KeywordAbilityId>,
    black: bool,
    colors: vizier_content_magic::ColorSet,
    artifact: bool,
}

/// The keyword and type identities the evasion rules read, looked up once
/// per report.
struct Vocabulary {
    flying: Option<vizier_content_magic::KeywordAbilityId>,
    reach: Option<vizier_content_magic::KeywordAbilityId>,
    fear: Option<vizier_content_magic::KeywordAbilityId>,
    intimidate: Option<vizier_content_magic::KeywordAbilityId>,
    skulk: Option<vizier_content_magic::KeywordAbilityId>,
    /// Each landwalk keyword with the land subtype it walks over.
    walks: Vec<(
        vizier_content_magic::KeywordAbilityId,
        vizier_content_magic::SubtypeId,
    )>,
    combat: [Option<vizier_content_magic::KeywordAbilityId>; 5],
    artifact: Option<vizier_content_magic::CardTypeId>,
    aura: Option<vizier_content_magic::SubtypeId>,
}

impl Vocabulary {
    fn new(pack: &crate::CardPack) -> Self {
        let registries = &pack.catalog().registries;
        let keyword = |keyword: GrantedKeyword| registries.keywords.id_for(keyword.oracle_name());
        let walks = [
            (GrantedKeyword::Forestwalk, "Forest"),
            (GrantedKeyword::Islandwalk, "Island"),
            (GrantedKeyword::Mountainwalk, "Mountain"),
            (GrantedKeyword::Plainswalk, "Plains"),
            (GrantedKeyword::Swampwalk, "Swamp"),
        ]
        .into_iter()
        .filter_map(|(walk, subtype)| Some((keyword(walk)?, registries.subtypes.id_for(subtype)?)))
        .collect();
        Self {
            flying: keyword(GrantedKeyword::Flying),
            reach: keyword(GrantedKeyword::Reach),
            fear: keyword(GrantedKeyword::Fear),
            intimidate: keyword(GrantedKeyword::Intimidate),
            skulk: keyword(GrantedKeyword::Skulk),
            walks,
            combat: [
                GrantedKeyword::FirstStrike,
                GrantedKeyword::Trample,
                GrantedKeyword::Indestructible,
                GrantedKeyword::Defender,
                GrantedKeyword::Banding,
            ]
            .map(keyword),
            artifact: registries.card_types.id_for("Artifact"),
            aura: registries.subtypes.id_for("Aura"),
        }
    }

    /// Whether `blocker` may block `attacker` under the evasion the
    /// characteristics themselves express: flying against flying or reach,
    /// fear against black or artifact creatures, and a landwalk against a
    /// defender who controls no land of its type. These mirror the engine's
    /// own predicates over one derivation per creature instead of one per
    /// pair, which costs twelve microseconds; walls, protection and static
    /// restrictions are not read here.
    fn allows_block(
        &self,
        attacker: &Creature,
        blocker: &Creature,
        defender_lands: &[vizier_content_magic::SubtypeId],
    ) -> bool {
        let has = |creature: &Creature, keyword: Option<vizier_content_magic::KeywordAbilityId>| {
            keyword.is_some_and(|keyword| creature.keywords.contains(&keyword))
        };
        if has(attacker, self.flying) && !has(blocker, self.flying) && !has(blocker, self.reach) {
            return false;
        }
        if has(attacker, self.fear) && !blocker.black && !blocker.artifact {
            return false;
        }
        if has(attacker, self.intimidate)
            && !super::super::intimidate::allows_block(
                attacker.colors,
                blocker.colors,
                blocker.artifact,
            )
        {
            return false;
        }
        if has(attacker, self.skulk)
            && !super::super::skulk::allows_block(attacker.power, blocker.power)
        {
            return false;
        }
        self.walks.iter().all(|(walk, subtype)| {
            !attacker.keywords.contains(walk) || !defender_lands.contains(subtype)
        })
    }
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
    let query = engine.rules_query();
    let pack = &engine.pack;
    let vocabulary = Vocabulary::new(pack);
    let mut characteristics = engine.characteristic_query();
    let restrictions = engine.live_static_restrictions().unwrap_or_default();
    let untap = super::super::turn_queries::UntapQuery::new(engine, None);
    let mut seen = Vec::new();
    for object in query.objects_in(query.location(ZoneKind::Battlefield, None)) {
        let Some(state) = query.object(*object) else {
            continue;
        };
        let ObjectRole::Permanent(permanent) = &state.role else {
            continue;
        };
        // What the permanent keeps past this turn: a pump that ends with
        // it has done what it will by the time a horizon is quiet.
        let Ok(characteristics) = characteristics.derive_settled(*object) else {
            continue;
        };
        let definition = state
            .representation
            .card_like()
            .and_then(CardLikeRepresentation::card_definition);
        let kind = match (characteristics.power, characteristics.toughness) {
            (Some(power), Some(toughness)) => SeenKind::Creature(Creature {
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
                keywords: characteristics.keywords,
            }),
            _ if definition.is_some_and(|definition| pack.is_land(definition)) => SeenKind::Land {
                subtypes: characteristics.type_line.subtypes.into_vec(),
            },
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
            identity: identity(*object),
            controller: characteristics
                .controller
                .unwrap_or(permanent.base_controller),
            tapped: permanent.tapped,
            kind,
        });
    }
    let lands_of = |player: PlayerId| {
        seen.iter()
            .filter(|land| land.controller == player)
            .flat_map(|land| match &land.kind {
                SeenKind::Land { subtypes } => subtypes.as_slice(),
                _ => &[],
            })
            .copied()
            .collect::<Vec<_>>()
    };
    seen.iter()
        .map(|permanent| {
            output(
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
                            let (mut blockers, mut opposing_creatures) = (0, 0);
                            let mut lands: Option<(
                                PlayerId,
                                Vec<vizier_content_magic::SubtypeId>,
                            )> = None;
                            for other in seen
                                .iter()
                                .filter(|other| other.controller != permanent.controller)
                            {
                                let SeenKind::Creature(blocker) = &other.kind else {
                                    continue;
                                };
                                opposing_creatures += 1;
                                let defender_lands = match &lands {
                                    Some((player, lands)) if *player == other.controller => lands,
                                    _ => {
                                        &lands
                                            .insert((other.controller, lands_of(other.controller)))
                                            .1
                                    }
                                };
                                if vocabulary.allows_block(creature, blocker, defender_lands) {
                                    blockers += 1;
                                }
                            }
                            let keywords = EvaluationKeyword::ALL
                                .iter()
                                .zip(&vocabulary.combat)
                                .filter(|(_, id)| {
                                    id.is_some_and(|id| creature.keywords.contains(&id))
                                })
                                .map(|(keyword, _)| *keyword)
                                .collect();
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
            )
        })
        .collect()
}
