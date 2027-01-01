use vizier_content_magic::{AbilityDefId, StaticManaPermission, decode_static_mana_permission};
use vizier_core::{ObjectId, PlayerId};

use super::command::BoundaryPlan;
use super::in_flight::{InFlightAction, InFlightSubject};
use super::mana::ManaSpendPermissions;
use super::payment::ManaSourcePaymentPlan;
use super::query::RulesQuery;
use super::{AbilityActivation, EngineFault, MagicCommandMeta, MagicEngine};
use crate::state::{
    CurrentCharacteristics, ManaKind, ObjectReference, RulesSource, TextWordSubstitution, ZoneKind,
};

impl MagicEngine {
    pub(super) fn mana_spend_permissions(
        &self,
        player: PlayerId,
    ) -> super::mana::ManaSpendPermissions {
        if let Some(permissions) = super::payment_memo::spend_permissions(&self.state, player) {
            if crate::state::verifying_memos() {
                crate::state::check_memo(
                    "mana spend permissions",
                    &permissions,
                    &self.mana_spend_permissions_uncached(player),
                );
            }
            return permissions;
        }
        let permissions = self.mana_spend_permissions_uncached(player);
        super::payment_memo::remember_spend_permissions(&self.state, player, &permissions);
        permissions
    }

    fn mana_spend_permissions_uncached(
        &self,
        player: PlayerId,
    ) -> super::mana::ManaSpendPermissions {
        if !self.pack.has_static_mana_permissions()
            || (!crate::state::verifying_memos()
                && self.rules_query().has_static_free_battlefield())
        {
            return ManaSpendPermissions::default();
        }
        let candidates = self.static_ability_source_candidates(|ability| {
            ability
                .programs
                .continuous
                .iter()
                .filter_map(|program| self.pack.catalog().program(*program))
                .any(|program| decode_static_mana_permission(program).is_ok())
        });
        #[cfg(any(test, feature = "runtime-profiling"))]
        crate::state::profile::record_static_mana_permission_source_query(
            candidates.objects_scanned,
            candidates.sources.len(),
            candidates.grant_fallback,
        );
        spend_as_permissions(self.rules_query(), player, candidates.sources)
    }

    pub(super) fn mana_spend_permissions_for_subject(
        &self,
        player: PlayerId,
        subject: InFlightSubject,
    ) -> ManaSpendPermissions {
        self.add_subject_mana_constraints(player, subject, self.mana_spend_permissions(player))
    }

    /// Mana abilities may end a continuous spending permission before the
    /// announced cost is paid. Price the cost on the original state and inspect
    /// the post-activation battlefield only for the current permission.
    pub(super) fn cast_mana_spend_permissions(
        &self,
        meta: MagicCommandMeta,
        player: PlayerId,
        subject: InFlightSubject,
        sources: &ManaSourcePaymentPlan,
    ) -> Result<ManaSpendPermissions, EngineFault> {
        if sources.zone_change_batches.is_empty() || !self.pack.has_static_mana_permissions() {
            return Ok(self.mana_spend_permissions_for_subject(player, subject));
        }
        let mut sources = sources.clone();
        let staged = self.preview_boundary_prefix(
            meta,
            RulesSource::Object(ObjectReference::Live(subject.object())),
            BoundaryPlan {
                payment_prefix: sources.take_payment_prefix(),
                before: sources.mutations,
                before_zone_change_batches: sources.zone_change_batches,
                ..BoundaryPlan::default()
            },
        )?;
        let query = self.query_environment().query(&staged);
        let battlefield = query.location(ZoneKind::Battlefield, None);
        let permissions = spend_as_permissions(query, player, query.rules_objects_in(battlefield));
        Ok(self.add_subject_mana_constraints(player, subject, permissions))
    }

    pub(super) fn pending_cast_mana_spend_permissions(
        &self,
        payment: &InFlightAction,
    ) -> Option<ManaSpendPermissions> {
        let player = payment.decision_player;
        let subject = payment.subject;
        if payment.activated_mana_abilities.is_empty() || !self.pack.has_static_mana_permissions() {
            return Some(self.mana_spend_permissions_for_subject(player, subject));
        }
        let mut pool = self.player(player)?.mana.clone();
        let Ok(sources) = self.source_activation_plan_for_subject(
            player,
            subject,
            &payment.activated_mana_abilities,
            &payment.activated_special_mana,
            Some(&payment.source_mana_rewards),
            &mut pool,
        ) else {
            // A provisional prefix can still owe the cost of an activation.
            return Some(self.mana_spend_permissions_for_subject(player, subject));
        };
        self.cast_mana_spend_permissions(payment.meta, player, subject, &sources)
            .ok()
    }

    fn add_subject_mana_constraints(
        &self,
        player: PlayerId,
        subject: InFlightSubject,
        mut permissions: ManaSpendPermissions,
    ) -> ManaSpendPermissions {
        if matches!(
            subject,
            InFlightSubject::Cast(_) | InFlightSubject::CastBack(_)
        ) {
            allow_granted(
                &mut permissions,
                super::play_grant::mana(self, player, subject.object()),
            );
            // A permission for the cards of an exile record.
            allow_granted(
                &mut permissions,
                super::play_permission::record_mana(self, player, subject.object()),
            );
            // The card's own perpetual record (digital cards).
            if self
                .state
                .objects()
                .get(subject.object())
                .is_some_and(|object| {
                    crate::state::perpetual::any_mana_to_cast(&object.designations)
                })
            {
                allow_granted(&mut permissions, vizier_rules::GrantMana::AnyType);
            }
        }
        if let InFlightSubject::ActivatedAbility(activation) = subject {
            if self.pack.runtime_index.has_activation_spending_grants
                && let Some(color) =
                    super::activation::grant_origin::activation_color(self, player, activation)
            {
                allow_any(
                    &mut permissions,
                    Some(super::mana::color_kind(color)),
                    false,
                );
            }
            self.allow_own_ability(&mut permissions, player, activation);
        }
        for types in self.described_spend_as_any(player, subject) {
            allow_any(&mut permissions, None, types);
        }
        permissions.waterbend_maximum = if self.pack.has_waterbend() || self.in_flight.is_some() {
            super::payment::waterbend::maximum(self, subject).unwrap_or(0)
        } else {
            0
        };
        if let Some((requirement, kind)) = self.variable_mana_constraint(subject) {
            permissions.require_spendable_kind(requirement, kind);
        }
        permissions
    }

    /// A permission that the source of `activation` states for its own
    /// abilities (rule 609.4b).
    fn allow_own_ability(
        &self,
        permissions: &mut ManaSpendPermissions,
        player: PlayerId,
        activation: AbilityActivation,
    ) {
        let source = activation.source;
        if !self.pack.has_static_mana_permissions()
            || !self
                .objects_in(self.location(ZoneKind::Battlefield, None))
                .contains(&source)
        {
            return;
        }
        let query = self.rules_query();
        let Ok(characteristics) = query.current_characteristics_shared(source) else {
            return;
        };
        for ability in characteristics
            .abilities
            .iter()
            .filter_map(|ability| query.pack.catalog().ability(*ability))
        {
            let definitions = ability
                .programs
                .continuous
                .iter()
                .filter_map(|program| query.pack.catalog().program(*program))
                .filter_map(|program| decode_static_mana_permission(program).ok());
            for definition in definitions {
                let StaticManaPermission::OwnAbilities {
                    actual,
                    any_type,
                    except_mana,
                    borrowed,
                    any_player,
                } = definition
                else {
                    continue;
                };
                if !any_player && query.controller(source) != Some(player) {
                    continue;
                }
                let Some(paid) =
                    self.effective_activated_ability_definition(source, activation.ability_ordinal)
                else {
                    return;
                };
                let mana_ability = paid
                    .activation
                    .as_ref()
                    .is_some_and(|activation| activation.is_mana_ability);
                if except_mana && mana_ability
                    || borrowed && !self.opponent_has_ability(source, paid.id)
                {
                    continue;
                }
                let actual = actual.map(|kind| {
                    let mut kind = mana_kind(kind);
                    substitute_color_words(
                        query,
                        source,
                        &characteristics,
                        ability.id,
                        [&mut kind],
                    );
                    kind
                });
                allow_any(permissions, actual, any_type);
            }
        }
    }

    /// Whether a permanent of an opponent of the source's controller has the
    /// ability, as the permanent that the source takes it from has.
    fn opponent_has_ability(&self, source: ObjectId, ability: AbilityDefId) -> bool {
        let query = self.rules_query();
        let controller = query.controller(source);
        self.objects_in(self.location(ZoneKind::Battlefield, None))
            .iter()
            .filter(|other| **other != source && query.controller(**other) != controller)
            .any(|other| {
                query
                    .current_characteristics_shared(*other)
                    .is_ok_and(|theirs| theirs.abilities.contains(&ability))
            })
    }

    pub(super) fn variable_mana_constraint(
        &self,
        subject: super::in_flight::InFlightSubject,
    ) -> Option<(usize, super::mana::ManaKindSet)> {
        let ability = self.ability_for_subject(subject)?;
        let kinds = ability.variable_mana_requirement?;
        let kinds = kinds.kinds().into_iter().map(mana_kind).collect::<Vec<_>>();
        // The X of an activation cost is in that cost, not in the card's. A
        // token copy has the ability and no card (rule 707.2).
        let requirement = match &ability.activation {
            Some(activation) => self
                .pack
                .variable_requirement_index_of(activation.mana_cost?)?,
            None => self
                .pack
                .variable_mana_requirement_index(self.card_definition(subject.object())?)?,
        };
        Some((requirement, super::mana::ManaKindSet::from_kinds(&kinds)))
    }
}

/// The color words of a permission after the text changes of its source.
fn substitute_color_words<'a>(
    query: RulesQuery<'_>,
    source: ObjectId,
    characteristics: &CurrentCharacteristics,
    ability: AbilityDefId,
    kinds: impl IntoIterator<Item = &'a mut ManaKind>,
) {
    if characteristics.text_substitutions.is_empty() {
        return;
    }
    let substitutions =
        super::text_words::ability_substitutions(query, &ObjectReference::Live(source), ability);
    let mut kinds = kinds.into_iter().collect::<Vec<_>>();
    for change in substitutions {
        let TextWordSubstitution::Color { from, to } = change else {
            continue;
        };
        for kind in &mut kinds {
            if **kind == super::mana::color_kind(from) {
                **kind = super::mana::color_kind(to);
            }
        }
    }
}

/// The spending term of a granted permission to cast (rule 609.4b).
fn allow_granted(permissions: &mut ManaSpendPermissions, term: vizier_rules::GrantMana) {
    let (only, as_colorless) = match term {
        vizier_rules::GrantMana::Normal => return,
        vizier_rules::GrantMana::AnyColor => (None, false),
        vizier_rules::GrantMana::AnyType => (None, true),
        vizier_rules::GrantMana::ColorlessAsAnyColor => (Some(ManaKind::Colorless), false),
    };
    allow_any(permissions, only, as_colorless);
}

fn spend_as_permissions(
    query: RulesQuery<'_>,
    player: PlayerId,
    sources: impl IntoIterator<Item = ObjectId>,
) -> ManaSpendPermissions {
    let mut permissions = ManaSpendPermissions::default();
    for source in sources {
        let controlled = query.controller(source) == Some(player);
        let Ok(characteristics) = query.current_characteristics_shared(source) else {
            continue;
        };
        for ability in characteristics
            .abilities
            .iter()
            .filter_map(|ability| query.pack.catalog().ability(*ability))
        {
            let definitions = ability
                .programs
                .continuous
                .iter()
                .filter_map(|program| query.pack.catalog().program(*program))
                .filter_map(|program| decode_static_mana_permission(program).ok());
            for definition in definitions {
                let (actual, allowed_as) = match definition {
                    StaticManaPermission::SpendAs { actual, allowed_as } if controlled => {
                        (actual, allowed_as)
                    }
                    StaticManaPermission::Any { everyone, types } if controlled || everyone => {
                        allow_any(&mut permissions, None, types);
                        continue;
                    }
                    // A permission for the abilities of one source is not the
                    // player's: a payment for one of them reads it.
                    StaticManaPermission::SpendAs { .. }
                    | StaticManaPermission::Any { .. }
                    | StaticManaPermission::OwnAbilities { .. } => {
                        continue;
                    }
                };
                let (mut actual, mut allowed_as) = (mana_kind(actual), mana_kind(allowed_as));
                substitute_color_words(
                    query,
                    source,
                    &characteristics,
                    ability.id,
                    [&mut actual, &mut allowed_as],
                );
                permissions.allow(actual, allowed_as);
            }
        }
    }
    permissions
}

/// Mana of each kind, or of the one kind `only`, can be spent as each color,
/// or as each type.
fn allow_any(permissions: &mut ManaSpendPermissions, only: Option<ManaKind>, types: bool) {
    const KINDS: [ManaKind; 6] = [
        ManaKind::White,
        ManaKind::Blue,
        ManaKind::Black,
        ManaKind::Red,
        ManaKind::Green,
        ManaKind::Colorless,
    ];
    for actual in KINDS {
        if only.is_some_and(|only| only != actual) {
            continue;
        }
        for allowed_as in KINDS {
            if types || allowed_as != ManaKind::Colorless {
                permissions.allow(actual, allowed_as);
            }
        }
    }
}

pub(super) const fn mana_kind(value: vizier_content_magic::ManaKind) -> ManaKind {
    match value {
        vizier_content_magic::ManaKind::White => ManaKind::White,
        vizier_content_magic::ManaKind::Blue => ManaKind::Blue,
        vizier_content_magic::ManaKind::Black => ManaKind::Black,
        vizier_content_magic::ManaKind::Red => ManaKind::Red,
        vizier_content_magic::ManaKind::Green => ManaKind::Green,
        vizier_content_magic::ManaKind::Colorless => ManaKind::Colorless,
    }
}
