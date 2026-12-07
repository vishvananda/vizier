//! Retained syntax inventory and uses. Games prove bindings and own subject keys/codecs.
use crate::{
    evidence::{RecordError, insert_record, verify_records},
    syntax::{SyntaxFormRegistry, SyntaxIdentity},
};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use vizier_core::{CanonicalHasher, Hash256};
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Descriptor {
    pub id: String,
    pub mechanic: String,
    pub fixtures: Vec<String>,
}
impl From<SyntaxIdentity> for Descriptor {
    fn from(identity: SyntaxIdentity) -> Self {
        Self {
            id: identity.id.into(),
            mechanic: identity.mechanic.into(),
            fixtures: identity.fixtures.iter().map(|s| (*s).into()).collect(),
        }
    }
}
#[must_use]
pub fn descriptors<R>(registry: &SyntaxFormRegistry<R>) -> Vec<Descriptor> {
    registry
        .forms()
        .iter()
        .map(|form| Descriptor {
            id: form.id.into(),
            mechanic: form.mechanic.into(),
            fixtures: form.fixtures.iter().map(|s| (*s).into()).collect(),
        })
        .collect()
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    pub start: u32,
    pub end: u32,
    pub text: String,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Receipt {
    pub syntax: String,
    /// The complete admitted carrier, not an independently verified fragment.
    pub carrier_hash: Hash256,
    /// Game-owned, versioned description of the exact authored destination.
    pub location: String,
    pub span: Option<Span>,
}
/// Source-use data checked before a publication carrier is chosen.
/// It makes no claim about a catalog hash and is not a retained receipt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnboundReceipt {
    pub syntax: String,
    pub location: String,
    pub span: Option<Span>,
}

/// Checked registration identities, locations, spans and unique subject keys.
/// Games must bind these to the actual admitted graph when publishing receipts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckedSyntaxUses<K> {
    forms: Arc<BTreeMap<String, Descriptor>>,
    uses: BTreeMap<K, UnboundReceipt>,
}
impl<K: Ord> CheckedSyntaxUses<K> {
    #[must_use]
    pub fn bind(self, carrier_hash: Hash256) -> SyntaxEvidence<K> {
        SyntaxEvidence {
            forms: self.forms,
            uses: self
                .uses
                .into_iter()
                .map(|(key, body)| {
                    (
                        key,
                        Receipt {
                            syntax: body.syntax,
                            carrier_hash,
                            location: body.location,
                            span: body.span,
                        },
                    )
                })
                .collect(),
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyntaxEvidence<K> {
    forms: Arc<BTreeMap<String, Descriptor>>,
    uses: BTreeMap<K, Receipt>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error<K> {
    InvalidDescriptor(String),
    Descriptor(RecordError<String>),
    InvalidReceipt(K),
    UnknownForm(String),
    Use(RecordError<K>),
}
impl<K: Ord + Clone> SyntaxEvidence<K> {
    /// Validate structure and identities only. Verification against fresh admitted
    /// compiler output is a separate required step; unused registrations claim no support.
    /// # Errors
    /// Refuses duplicate/invalid descriptors or uses and unknown registration references.
    pub fn new(
        forms: impl IntoIterator<Item = Descriptor>,
        uses: impl IntoIterator<Item = (K, Receipt)>,
    ) -> Result<Self, Error<K>> {
        let mut inventory = BTreeMap::new();
        for form in forms {
            let fixtures: BTreeSet<_> = form.fixtures.iter().collect();
            if form.id.is_empty()
                || form.mechanic.is_empty()
                || form.fixtures.is_empty()
                || form.fixtures.iter().any(String::is_empty)
                || fixtures.len() != form.fixtures.len()
            {
                return Err(Error::InvalidDescriptor(form.id));
            }
            insert_record(&mut inventory, form.id.clone(), form).map_err(Error::Descriptor)?;
        }
        Self {
            forms: Arc::new(inventory),
            uses: BTreeMap::new(),
        }
        .with_uses(uses)
    }
    /// Validate a new use set against this immutable registration inventory.
    /// Shares the inventory without copying it; leaves this evidence unchanged.
    /// # Errors
    /// Refuses duplicate or malformed receipts and unknown registrations.
    pub fn with_uses(
        &self,
        uses: impl IntoIterator<Item = (K, Receipt)>,
    ) -> Result<Self, Error<K>> {
        let mut receipts = BTreeMap::new();
        for (key, receipt) in uses {
            self.check_use(
                &key,
                &receipt.syntax,
                &receipt.location,
                receipt.span.as_ref(),
            )?;
            insert_record(&mut receipts, key, receipt).map_err(Error::Use)?;
        }
        Ok(Self {
            forms: Arc::clone(&self.forms),
            uses: receipts,
        })
    }
    /// Check source uses without constructing a publication receipt or hash.
    /// # Errors
    /// Uses exactly the registration, span and duplicate-key checks of `with_uses`.
    pub fn check_unbound_uses(
        &self,
        uses: impl IntoIterator<Item = (K, UnboundReceipt)>,
    ) -> Result<CheckedSyntaxUses<K>, Error<K>> {
        let mut checked = BTreeMap::new();
        for (key, body) in uses {
            self.check_use(&key, &body.syntax, &body.location, body.span.as_ref())?;
            insert_record(&mut checked, key, body).map_err(Error::Use)?;
        }
        Ok(CheckedSyntaxUses {
            forms: Arc::clone(&self.forms),
            uses: checked,
        })
    }
    fn check_use(
        &self,
        key: &K,
        syntax: &str,
        location: &str,
        span: Option<&Span>,
    ) -> Result<(), Error<K>> {
        if !self.forms.contains_key(syntax) {
            return Err(Error::UnknownForm(syntax.into()));
        }
        if location.is_empty()
            || span.is_some_and(|span| {
                span.end <= span.start
                    || usize::try_from(span.end - span.start).ok() != Some(span.text.len())
            })
        {
            return Err(Error::InvalidReceipt(key.clone()));
        }
        Ok(())
    }
    #[must_use]
    pub fn forms(&self) -> &BTreeMap<String, Descriptor> {
        &self.forms
    }
    #[must_use]
    pub fn uses(&self) -> &BTreeMap<K, Receipt> {
        &self.uses
    }
    /// Require exact inventory and use coverage against freshly admitted source.
    /// # Errors
    /// Refuses missing, stale or unexpected registration metadata or use receipts.
    pub fn verify(&self, expected: &Self) -> Result<(), Error<K>> {
        verify_records(&self.forms, &expected.forms).map_err(Error::Descriptor)?;
        verify_records(&self.uses, &expected.uses).map_err(Error::Use)
    }
    /// Check that an actual recognizer retained the inventory's complete metadata.
    /// # Errors
    /// Refuses unknown identities and conflicting mechanic or fixture ownership.
    pub fn check_identity(&self, identity: SyntaxIdentity) -> Result<(), Error<K>> {
        match self.forms.get(identity.id) {
            None => Err(Error::UnknownForm(identity.id.into())),
            Some(expected) if expected == &Descriptor::from(identity) => Ok(()),
            Some(_) => Err(Error::Descriptor(RecordError::Stale(identity.id.into()))),
        }
    }
    #[must_use]
    pub fn used_forms(&self) -> BTreeSet<&str> {
        self.uses.values().map(|u| u.syntax.as_str()).collect()
    }
    /// Canonical ordering comes from checked maps; game keys have their own stable codec.
    pub fn hash_into(
        &self,
        hash: &mut CanonicalHasher,
        mut key: impl FnMut(&mut CanonicalHasher, &K),
    ) {
        hash.u32(1); // Shared syntax-evidence record profile.
        hash.u64(self.forms.len() as u64);
        for form in self.forms.values() {
            hash.bytes(form.id.as_bytes());
            hash.bytes(form.mechanic.as_bytes());
            hash.u64(form.fixtures.len() as u64);
            for fixture in &form.fixtures {
                hash.bytes(fixture.as_bytes());
            }
        }
        hash.u64(self.uses.len() as u64);
        for (subject, receipt) in &self.uses {
            key(hash, subject);
            hash.bytes(receipt.syntax.as_bytes());
            hash.hash(receipt.carrier_hash);
            hash.bytes(receipt.location.as_bytes());
            match &receipt.span {
                None => hash.tag(0),
                Some(span) => {
                    hash.tag(1);
                    hash.u32(span.start);
                    hash.u32(span.end);
                    hash.bytes(span.text.as_bytes());
                }
            }
        }
    }
}
