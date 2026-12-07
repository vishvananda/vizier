//! One declaration per serialized kind: the variant and its stable tag on one line.
//!
//! A tagged kind used to be declared four times: the enum variant, an entry in
//! a hand-counted `ALL: [Self; N]`, a `tag()` arm and a `from_tag()` arm. Two
//! branches that each added a variant always conflicted on the `N`, and two
//! that each took "the next free tag" merged cleanly into a wrong table. Here
//! a variant is one line, the registry and both directions of the tag table
//! are generated from it, and a repeated tag does not compile.
//!
//! The body is written as an ordinary `enum Name { ... }` so that source
//! readers such as `scripts/check-card-scale-architecture.py` still find it.
//!
//! With `route(kind) name -> Type;` each line also carries `=> expression`, and
//! `name()` is generated as one arm per variant. `ActionKind::contract` was a
//! hand-written match of or-pattern groups that every new action had to join;
//! ten of the 170 real clashes measured on 2026-09-19 were in it.
//!
//! Declaration order is the derived `Ord`, which orders capability sets and so
//! reaches the ruleset hash. Existing variants keep their order for that
//! reason; nothing here reorders them.

macro_rules! tagged_kinds {
    (
        tag = $repr:ty;
        route($binder:ident) $route:ident -> $answer:ty;
        $(#[$meta:meta])*
        $visibility:vis enum $name:ident {
            $( $(#[$variant_meta:meta])* $variant:ident = $tag:literal => $routed:expr, )+
        }
    ) => {
        tagged_kinds! {
            tag = $repr;
            $(#[$meta])*
            $visibility enum $name {
                $( $(#[$variant_meta])* $variant = $tag, )+
            }
        }

        impl $name {
            /// Generated from the routes on the variants' own lines.
            #[must_use]
            pub const fn $route(self) -> $answer {
                let $binder = self;
                let _ = $binder; // a route that takes no kind leaves the binder otherwise unused
                match self {
                    $( Self::$variant => $routed, )+
                }
            }
        }
    };
    (
        tag = $repr:ty;
        $(#[$meta:meta])*
        $visibility:vis enum $name:ident {
            $( $(#[$variant_meta:meta])* $variant:ident = $tag:literal, )+
        }
    ) => {
        $(#[$meta])*
        $visibility enum $name {
            $( $(#[$variant_meta])* $variant, )+
        }

        impl $name {
            pub const ALL: [Self; [$(Self::$variant),+].len()] = [$(Self::$variant),+];

            #[must_use]
            pub const fn tag(self) -> $repr {
                match self {
                    $( Self::$variant => $tag, )+
                }
            }

            #[must_use]
            pub const fn from_tag(tag: $repr) -> Option<Self> {
                match tag {
                    $( $tag => Some(Self::$variant), )+
                    _ => None,
                }
            }
        }

        // A repeated tag would make `from_tag` return the first holder for both.
        const _: () = {
            let tags = [$($tag as u64),+];
            let mut left = 0;
            while left < tags.len() {
                let mut right = left + 1;
                while right < tags.len() {
                    assert!(tags[left] != tags[right], concat!("duplicate ", stringify!($name), " tag"));
                    right += 1;
                }
                left += 1;
            }
        };
    };
}
