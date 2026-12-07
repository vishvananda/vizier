use vizier_content_magic::{StaticManaPermission, decode_static_mana_permission};
use vizier_core::{ObjectId, PlayerId};

use super::command::BoundaryPlan;
use super::in_flight::{InFlightAction, InFlightSubject};
use super::mana::ManaSpendPermissions;
use super::payment::ManaSourcePaymentPlan;
use super::query::RulesQuery;
use super::{EngineFault, MagicCommandMeta, MagicEngine};
use crate::state::{ManaKind, ObjectReference, RulesSource, TextWordSubstitution, ZoneKind};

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
        if !self.pack.has_static_mana_permissions() {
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
        self.add_subject_mana_constraints(subject, self.mana_spend_permissions(player))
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
        Ok(self.add_subject_mana_constraints(subject, permissions))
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
        subject: InFlightSubject,
        mut permissions: ManaSpendPermissions,
    ) -> ManaSpendPermissions {
        permissions.waterbend_maximum =
            super::payment::waterbend::maximum(self, subject).unwrap_or(0);
        if let Some((requirement, kind)) = self.variable_mana_constraint(subject) {
            permissions.require_spendable_kind(requirement, kind);
        }
        permissions
    }

    pub(super) fn variable_mana_constraint(
        &self,
        subject: super::in_flight::InFlightSubject,
    ) -> Option<(usize, super::mana::ManaKindSet)> {
        let ability = self.ability_for_subject(subject)?;
        let kinds = ability.variable_mana_requirement?;
        let definition = self.card_definition(subject.object())?;
        let kinds = kinds.kinds().into_iter().map(mana_kind).collect::<Vec<_>>();
        Some((
            self.pack.variable_mana_requirement_index(definition)?,
            super::mana::ManaKindSet::from_kinds(&kinds),
        ))
    }
}

fn spend_as_permissions(
    query: RulesQuery<'_>,
    player: PlayerId,
    sources: impl IntoIterator<Item = ObjectId>,
) -> ManaSpendPermissions {
    let mut permissions = ManaSpendPermissions::default();
    for source in sources {
        if query.controller(source) != Some(player) {
            continue;
        }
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
            for StaticManaPermission::SpendAs { actual, allowed_as } in definitions {
                let (mut actual, mut allowed_as) = (mana_kind(actual), mana_kind(allowed_as));
                if !characteristics.text_substitutions.is_empty() {
                    let substitutions = super::text_words::ability_substitutions(
                        query,
                        &ObjectReference::Live(source),
                        ability.id,
                    );
                    for change in substitutions {
                        let TextWordSubstitution::Color { from, to } = change else {
                            continue;
                        };
                        for kind in [&mut actual, &mut allowed_as] {
                            if *kind == super::mana::color_kind(from) {
                                *kind = super::mana::color_kind(to);
                            }
                        }
                    }
                }
                permissions.allow(actual, allowed_as);
            }
        }
    }
    permissions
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
