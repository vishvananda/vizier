# Preserve follow-up mana options

Status: active

The original autotap preference only preserved categories of resources. Basic
lands of different colors otherwise tied and fell back to object order. It
never counted affordable cards in hand or activated abilities on permanents.

After minimizing the [estimated life cost](autotap-damage.md), the planner ranks
equally legal, minimum-source payments by the number of
follow-up hand spells and currently usable permanent abilities whose mana cost
can still be paid. It keeps the existing preference against irreversible costs
and consuming explicitly protected sources ahead of that score. Existing
creature, colorless, flexible-source, and identity preferences break score ties.
Manual source selections remain binding. Different mana riders still require
an explicit choice.

The score uses typed effective costs, mana restrictions and spend permissions,
unspent floating mana, and the remaining sources. It excludes the spell being
cast, tapped activation sources, sources consumed by the payment, and abilities
disabled by tapping their source. Each remaining spell or ability counts as one
alternative; alternatives need not all be affordable in sequence. X costs use
the greater of one and the rules-defined minimum. A spell does not need a legal
target at the instant of payment to preserve mana for it, including counterspells
and spells playable later in the turn.

This is a mana-affordability preference, not a simulation of resolution, future
draws, targets, additional-cost combinations, or future turns. Only the paying
player's hand and controlled permanents contribute private information.

Mana sources with other activated abilities remain distinct, including copies
with different effective costs or per-source use limits. Mana-source equivalence
also includes effective activation costs. Scoring shares the production mana search and never invokes
the ranking recursively. Equivalent payment subsets share a score and search
budget, keeping grouped and exhaustive search in agreement.

The opportunity query admits at most 64 actions and 128 distinct payment
resource signatures, with 16,384 search nodes shared by the complete comparison.
If that comparison cannot finish, every candidate uses the existing resource
preference; a partially inspected hand cannot bias the result. The original
payment search admission and work limits remain in force.

Regressions cover the Scimitar/Swords/Reconstruction report, Rod of Ruin with
blue counterspells, abilities with an otherwise empty hand, competing spells
and abilities, preserving an untapped utility land, unavailable tapped
abilities, manual mana choices, bounded fallback, and grouped/exhaustive search.

This changes automatic-payment behavior in a new pinned backend build. It adds
no wire fields and requires no frontend release. Existing games retain their
pinned engine; rollout belongs to the next coordinated backend deployment.
