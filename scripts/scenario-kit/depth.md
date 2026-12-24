# How deep today's card scenarios go, and the rule that matches

22 December 2026. **(S)** is a script over all 8,640 verified cards. **(R)** is my reading of 60 random cards.

**How it was measured.** For each printed part of a card, a script made a copy of the card without that part and ran the card's own cases again: 46,640 runs, about 100 CPU minutes. If no case fails, the part is not proved. I corrected the script for amounts and limits after this run. A repeat with every eighth card gave the same shares: amounts 88 % before and after, limits 40 % before and after. An answer exists for 8,061 cards. The others have no printed ability (361), two faces (146) or a copy that does not work (72).

## Today

| Printed abilities | Cards | Cases for each card, mean (median) | Printed abilities that a case really uses | Cards with all abilities used |
|---|---|---|---|---|
| 1 | 3,730 | 1.44 (1) | 98 % | 98 % |
| 2 | 3,340 | 1.22 (1) | 91 % | 83 % |
| 3 | 948 | 1.06 (1) | 89 % | 77 % |
| 4 or more | 128 | 1.05 (1) | 81 % | 54 % |

The first two columns count paragraphs. The last two count each keyword of a list by itself (S).

| Part | Proved today | | Part | Proved today |
|---|---|---|---|---|
| Activated | 97 % | | "Other" creatures | 76 % |
| Triggered | 97 % | | "If", inside an effect | 70 % (only 23 cards) |
| Spell | 98 % | | "You control" | 65 % |
| Static | 87 % | | "Another" | 54 % |
| Keyword | 87 % | | "If", as a condition of a trigger | **34 %** |
| Mode | 93 %, all modes on 92 of 103 cards | | "Activate only ..." | **19 %** |
| Amount (damage, counters, cards, size) | 85 % | | What a target may be | **4 %** |
| Both faces named in a case | 130 of 133 cards | | "May", refused by the player | **23 %** (73 of 312) |

- **Limits in general:** 39 % of the limits that the script can remove (S). Of 28 sample cards that print a limit, 15 have a case that shows at least one, and 13 show none. No case showed a target limit (0 of 7) (R).
- **Refusals:** 788 cards (9 %) have a case that expects `illegal` (S).
- **Both boundaries, final checkpoint and replay:** always. The suite adds them to each case. A set case must not contain a `checkpoint`: the loader refuses it.
- **The script agrees with my reading** of the 60 cards: 6 have an unused part, and it found those 6 (R).

## The rule for new cards

A part is required if more than half of today's cards prove it. So the typical card of today passes, in every class.

1. One legal case for each card. Write a second case only if one cannot prove everything.
2. Each printed paragraph, each keyword and each mode is used: without it, a case fails. This is the median for cards with 1, 2, 3, and 4 or more abilities. For two faces, each face is used.
3. Each printed amount is proved: with one more, a case fails.
4. "Other", "another", "you control", and "if" inside an effect: show one object or case that is not affected.
5. The effect is seen in a fact, and not only that the cost was paid.
6. Both boundaries, by the normal suite policy.
7. **The tool always runs the removed-text control**, also where old cards miss it.

A part that the script cannot remove, or that the writer skips with a reason, goes to the second reader.

8. Since the third wave of host B the tool also requires what the briefs asked for before: each condition false one time (`turn`, `trigger-if`, `activate-limit`, `unless`), both halves of an "or", the group of an effect (`scope-kind`, `scope-with`, `spell-kind`), a token's ability, a count of two or more (`for-each`, `x-one`) and the number of targets. The accepted cards of W00 to W02 of host B prove 154 of 161 of them; for 14 more the copy gives no answer.

## Where today's level is low

You can raise these later. The tool reports them now for each new card, but does not require them.

1. **Target limits (4 %).** "Destroy target *nonblack* creature" is almost never tried on a black one.
2. **Timing limits (19 %)** and **conditions of triggers (34 %)**.
3. **Refusing a "may" (23 %).**
4. **Evasion and defender.** Of 830 unused parts, 223 are flying and 72 are defender. Foundation cases with other cards prove these rules.
