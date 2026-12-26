"""Twins of a card for the controls: the same card with some of its printed text taken away.

A twin is a local card definition (adapter capability `local_card_overlay_v1`, grammar version 3) with
the same cost, types and stats, a changed name and a changed Oracle text. The changed name is necessary:
a local card with the name of a pack card is ignored and the pack card is used.
"""
import itertools
import re

COLOR = {"W": "white", "U": "blue", "B": "black", "R": "red", "G": "green", "C": "colorless", "S": "snow"}
SUPER = {"Legendary", "Basic", "Snow", "World", "Ongoing", "Elite", "Host"}
NEUTRAL = "{20}: You gain 1 life."          # keeps one printed ability number and cannot be paid
NOTHING = "You gain 0 life."
PRE = "Zq"
KEYWORDS = re.compile(r"^(?:%s)\b" % "|".join("""flying|first strike|double strike|deathtouch|haste|hexproof|
indestructible|lifelink|menace|reach|trample|vigilance|ward|defender|flash|shroud|fear|intimidate|shadow|horsemanship|
skulk|protection from|landwalk|\\w+walk|cycling|\\w+cycling|basic landcycling|equip|enchant|kicker|multikicker|flashback|morph|
megamorph|disguise|madness|bestow|prowess|exalted|flanking|bushido|rampage|cumulative upkeep|echo|fading|vanishing|
suspend|convoke|delve|affinity|improvise|storm|cascade|persist|undying|wither|infect|toxic|unleash|riot|evolve|
extort|dredge|scavenge|unearth|embalm|eternalize|encore|escape|foretell|ninjutsu|crew|mentor|training|myriad|melee|
annihilator|battle cry|exploit|renown|outlast|dash|evoke|buyback|entwine|splice|overload|replicate|retrace|rebound|
fuse|miracle|modular|sunburst|living weapon|soulbond|level up|changeling|devoid|ingest|phasing|provoke|banding|absorb|
amplify|devour|graft|bloodthirst|haunt|hideaway|champion|conspire|gravestorm|ripple|soulshift|split second|transmute|
transfigure|reinforce|fortify|poisonous|prowl|fabricate|crew|afflict|aftermath|ascend|assist|jump-start|afterlife|
spectacle|companion|mutate|boast|demonstrate|daybound|nightbound|decayed|cleave|blitz|casualty|compleated|enlist|
read ahead|prototype|unearth|backup|bargain|craft|plot|offspring|impending|saddle|gift|start your engines|
exhaust|station|warp|web-slinging|mayhem|harmonize|mobilize|firebending|job select|tiered""".replace("\n", "").split("|")), re.I)


def lines(row):
    return [x for x in (row.get("oracle_text") or "").split("\n") if x.strip()]


def is_keyword_line(line):
    """A line of keyword abilities only. It does not take a `printed N` number."""
    plain = re.sub(r"\([^()]*\)", "", line).strip()
    return bool(KEYWORDS.match(plain)) and not plain.endswith(".") and not re.match(r"[^:]*: ", plain)


def kind(line, row):
    plain = re.sub(r"\([^()]*\)", "", line).strip().strip('"')
    label = re.sub(r"^(?:[A-Z][\w' -]*|\W?\w+(?: \w+){0,4}) — ", "", plain)
    if not plain:
        return "reminder"
    if re.match(r"[+−-]?(?:\d+|X): ", plain):
        return "activated"
    if is_keyword_line(line):
        return "keyword"
    if re.match(r"(?:When|Whenever|At)\b", label) or re.match(r"(?:When|Whenever|At)\b", plain):
        return "triggered"
    if re.match(r"[^\".]*?(?:\{[^}]+\}|\b(?:Tap|Sacrifice|Discard|Pay|Remove|Exile|Return|Put|Reveal|Mill|Collect evidence|Unattach|Untap)\b)[^\"]*?: ", label):
        return "activated"
    if re.search(r"Instant|Sorcery", row.get("type_line") or ""):
        return "spell"
    return "static"


def short_names(row):
    name = row["name"]
    out = [name]
    if "Legendary" in (row.get("type_line") or ""):
        for sep in (",", " the ", " of "):
            if sep in name:
                out.append(name.split(sep)[0])
        first = name.split(" ")[0]
        if len(first) > 3 and first not in ("The",):
            out.append(first)
    return sorted(set(out), key=len, reverse=True)


def rename(text, row):
    kinds = (row.get("type_line") or "").partition(" — ")[2].split()           # "each Garruk you control" is a subtype
    names = [n for n in short_names(row) if n not in kinds or n == row["name"]]
    numbered = re.fullmatch(r"(.+) [IVXLC]+", row["name"]) if "Legendary" in (row.get("type_line") or "") else None
    if numbered:                                                               # "King Darien" is King Darien XLVIII, the copy says it in full
        text = re.sub(r"\b%s\b(?! [IVXLC]+\b)" % re.escape(numbered[1]), lambda m: row["name"], text)
    parts = row["name"].split(",")[0].split(" ")
    if "Legendary" in (row.get("type_line") or "") and len(parts) > 2:          # "Captain Kirk" is Captain James T. Kirk, the copy says it in full
        short = {" ".join((parts[0],) + c) for n in range(1, len(parts) - 1) for c in itertools.combinations(parts[1:], n)} - set(names)
        whole = sorted({row["name"], ",".join(row["name"].split(",")[:1])} | short, key=len, reverse=True)
        text = re.sub(r"(?<!\w)(%s)(?!\w|'s (?:[A-Z][\w']*(?: |$))+— )" % "|".join(map(re.escape, whole)), lambda m: row["name"] if m[1] in short and m[1][-1:].isalnum() and m[1].split(" ")[-1] not in ("of", "the", "and") else m[1], text)
    longer = r"\bnamed (?!.* (?:and|or) )[A-Z][^.,]* $"                         # "named Keeper of Kookus" is another card
    kindword = r"(?: artifact| enchantment| planeswalker)? (?:creature|token|card|spell|permanent)s?\b"        # "a red Dragon creature token" on Dragon Cultist
    text = re.sub(r"(?<![\w%s])(%s)(?![\w])" % (PRE, "|".join(re.escape(n) for n in names)),
                  lambda m: m[1] if re.search(longer, m.string[:m.start()]) or m[1] != row["name"] and " " not in m[1] and re.match(kindword, m.string[m.end():]) else PRE + m[1], text)
    for n in [n for n in kinds if "Planeswalker" in (row.get("type_line") or "") and re.match(r"%s\b" % n, row["name"])]:    # "Ajani deals 3 damage" is the card itself
        text = re.sub(r"(?<![\w%s])%s(?= (?:deals|gains|enters|entered|loses|gets|becomes|phases)\b|'s loyalty\b)" % (PRE, re.escape(n)), PRE + row["name"], text)
        text = re.sub(r"(?<=\bcounter on )%s(?=[.,])|(?<=\bcounters on )%s(?=[.,])|(?<=\bexiled with )%s\b" % ((re.escape(n),) * 3), PRE + row["name"], text)
    text = re.sub(r"(?m)^Compleated \([^()]*\)$", "Vigilance", text)            # the copy has no Phyrexian mana; another keyword keeps the numbers of the abilities
    return re.sub(r"^\(\{[^()]*can be paid with[^()]*\)\n", "", text)              # the copy has no hybrid cost


def quote(text):
    return '"' + text.replace("\\", "\\\\").replace('"', '\\"').replace("\n", "\\n") + '"'


def word(x):
    return x if re.fullmatch(r"[A-Za-z][A-Za-z0-9_]*", x) else quote(x)


def cost(text):
    out = []
    for sym in re.findall(r"\{([^}]+)\}", text or ""):
        if sym.isdigit():
            out.append(f"generic {sym}")
        elif sym == "X":
            out.append("variable 1")
        else:                      # a hybrid symbol takes its first colour: see plain_costs
            s = next((c for c in sym.split("/") if c in COLOR), "C")
            out.append(f"{COLOR[s]} 1")
    return "[" + ", ".join(out) + "]"


def plain_costs(row):
    """The mana cost without hybrid symbols, in each way to pay it: the copy has a plain cost, and the first way that lets the full copy pass is right."""
    parts = re.findall(r"\{([^}]+)\}", row.get("mana_cost") or "")
    ways = [[c for c in sym.split("/") if c in COLOR or c.isdigit()] or [sym] for sym in parts]
    same = [tuple(w[min(i, len(w) - 1)] for w in ways) for i in range(max(map(len, ways), default=0))]   # each half everywhere: with five
    every = itertools.chain(same, itertools.islice(itertools.product(*ways), 4096))                      # {2/W} symbols it is not among the first 12
    out = ("".join(sorted("{%s}" % c for c in way)) for way in every)
    return list(dict.fromkeys(out))[:12] if any(len(w) > 1 for w in ways) else [row.get("mana_cost")]


def definition(row, text):
    left, _, right = (row.get("type_line") or "").partition(" — ")
    words = left.split()
    f = [f"name = {quote(PRE + row['name'])};",
         "types = [%s];" % ", ".join(w for w in words if w not in SUPER)]
    sup = [w for w in words if w in SUPER]
    if sup:
        f.append("supertypes = [%s];" % ", ".join(sup))
    if right:
        f.append("subtypes = [%s];" % ", ".join(word(w) for w in right.split()))
    if row.get("mana_cost"):
        f.append(f"mana_cost = {cost(row['mana_cost'])};")
    else:
        f.append("nonexistent_mana_cost = true;")
    colors = row.get("colors") or []
    if "is all colors" in (row.get("oracle_text") or "") and "is all colors" not in text:      # the card data already count this ability (604.3)
        colors = [c for c in COLOR if c in re.sub(r"[{}]", "", row.get("mana_cost") or "")]
    f.append("colors = [%s];" % ", ".join(COLOR[c] for c in colors))
    for k in ("power", "toughness", "loyalty", "defense"):
        v = row.get(k)
        if v is not None and re.fullmatch(r"-?\d+", str(v)):
            f.append(f"{k} = {v};")
        elif v is not None:
            f.append(f"{k} = 0;")
    f.append(f"oracle_text = {quote(rename(text, row))};")
    return "definitions {\n  card @zq { " + " ".join(f) + " }\n}\n"


def to_v3(case, names):
    """Oracle IDs become names, because local cards need grammar version 3."""
    case = re.sub(r"^(\s*compliance\s*=\s*)5(\s*;)", r"\g<1>3\2", case, count=1, flags=re.M)
    unknown = [o for o in re.findall(r'oracle\s+"([0-9a-f]{8}-[0-9a-f-]{27})"', case) if o not in names]
    if unknown:
        raise SystemExit(f"{unknown[0]} is no card of this kit. Take a card from ./scn helper")
    return re.sub(r'oracle\s+"([0-9a-f]{8}-[0-9a-f-]{27})"', lambda m: quote(names[m[1]]), case)


def aliases(case, name):
    return re.findall(r'card\s+%s\s+as\s+\$(\w+)' % re.escape(quote(name)), case)


def twin(case, check, row, text, names, suffix, strip=None):
    """Return (case, check) for the twin of `row` with Oracle text `text`."""
    case = re.sub(r"^\s*definitions\s*\{\s*\}\s*$", "", to_v3(case, names), flags=re.M)
    name = quote(row["name"])
    subject = aliases(case, row["name"])
    head, state, rest = re.split(r"^(\s*state\s*\{)", case, maxsplit=1, flags=re.M)
    head = re.sub(r'(\bid\s*=\s*")([^"]+)(")', lambda m: f"{m[1]}foundation.twin.{suffix}{m[3]}", head, count=1)
    body = (state + rest).replace(f"card {name} as", "card @zq as").replace(name, quote(PRE + row["name"]))
    check = check.replace(name, quote(PRE + row["name"]))
    for a in subject:              # a fact that only reads the printed text proves no behaviour
        check = re.sub(r"^\s*\$%s\.(?:keywords|abilities)\s*=[^;]*;[^\n]*$" % re.escape(a), "", check, flags=re.M)
    if strip is not None:
        body = strip_choices(body, subject, row["name"], strip)
    return head + definition(row, text) + body, check


def paragraphs(row):
    """Printed paragraphs. `printed N` in a case is the Nth paragraph. The modes of a list belong to its head."""
    out = []
    for line in lines(row):
        if line.startswith("•") and out:
            out[-1] += "\n" + line
        else:
            out.append(line)
    return out


def is_spell(row):
    return bool(re.search(r"Instant|Sorcery", row.get("type_line") or ""))


def nothing(row, para):
    """A paragraph that keeps the place of `para` and does nothing."""
    chapter = re.match(r"(?:[IVX]+(?:, )?)+ — ", para)
    if chapter:
        return chapter[0] + NOTHING
    return NOTHING if is_spell(row) else NEUTRAL


NUMBER = {"a": "two", "one": "two", "two": "three", "three": "four", "four": "five", "five": "six", "six": "seven", "seven": "eight"}
ADJ = (r"(?:non[a-z]+|attacking|blocking|tapped|untapped|white|blue|black|red|green|colorless|multicolored|"
       r"monocolored|legendary|nonlegendary|basic|snow|attacking or blocking)")


def aside(change):
    """Hide reminder text from `change` and put it back: the grammar needs some of it, and its words are no rules."""
    def wrapped(para):
        kept = re.findall(r"\([^()]*\)", para)
        for n, text in enumerate(kept):
            para = para.replace(text, chr(0xE000 + n), 1)
        for name, new in change(para):
            for n, text in enumerate(kept):
                new = new.replace(chr(0xE000 + n), text)
            yield name, re.sub(r"  +", " ", new).strip()
    return wrapped


def manas(para):
    """Twins with one printed color of an "Add {B}{R}" changed. Colorless mana pays the same costs as colored mana, so only a fact can show it."""
    for m in re.finditer(r"\b[Aa]dd ((?:\{[WUBRGC]\}|, or | or |, | and )+)", para):
        used = re.findall(r"\{([WUBRGC])\}", m[1])
        for color in dict.fromkeys(used):
            other = next((c for c in "GUWBR" if c not in used), None)
            if other:
                at = m.start(1) + m[1].rindex("{" + color + "}")
                yield color, para[:at] + "{" + other + "}" + para[at + 3:]
        return


@aside
def limits(para):
    """Twins of one paragraph with one printed limit taken away: (name, text)."""
    new = re.sub(r"\btarget ((?:%s,? )+)(?=(?:creature|permanent|artifact|enchantment|land|spell|planeswalker|card))" % ADJ,
                 "target ", para, count=1)
    if new != para:
        yield "target-kind", new
    new = re.sub(r"\b((?:up to one |another )?target (?:creature|permanent|artifact|enchantment|land|planeswalker|spell)) "
                 r"(?:with [^.,;]*?(?:less|greater|flying|counter on it|counters on it)|(?:you|an opponent|"
                 r"your opponents|that player|defending player) controls?|you don't control)", r"\1", para, count=1)
    if new != para:
        yield "target-property", new
    new = re.sub(r" ?Activate (?:only|no more)[^.]*\.", "", para, count=1)
    if new != para:                # "only as a sorcery" is timing, the other limits need a refused activation
        yield "activate-only" if re.search(r"Activate only as a sorcery\.", para) else "activate-limit", new
    new = re.sub(r", if (?:[^,]|, (?=non\w))*, ", ", ", para, count=1)       # the comma in "nonblack, nonland permanent" does not end the condition
    if new != para and re.match(r"(?:.* — )?(?:When|At)", para):
        yield "trigger-if", new
    new = re.sub(r"(\. |^[^\".:(]*: )(?:If [^,.]*|When you do), (\w)", lambda m: m[1] + m[2].upper(), para, count=1)       # after a sentence, or right after the cost
    if new != para:
        yield "effect-if", new
    named = re.search(r"paired with another|\bWhenever (?:this |[A-Z])[^.]*? or another |\b[Ww]henever [^.,]*? or another ", para)    # "this creature or another Ally": without "another" it is the same
    new = para if named else re.sub(r"\banother (?=(?:target )?\w)", lambda m: "" if para[m.end():].startswith("target") else ("an " if para[m.end():m.end() + 1].lower() in "aeiou" else "a "), para, count=1)
    if new != para:
        yield "another", new
    new = re.sub(r"\b[Oo]ther (?=(?:\w+ )?(?:creatures|permanents|artifacts|\w+s you control))", "", para, count=1)
    if new == para:
        new = re.sub(r"\b(up to \w+|two|three) other (?=target\b)", r"\1 ", para, count=1)
    if new != para:
        yield "other", new[:1].upper() + new[1:]
    new = re.sub(r"This ability triggers only (?:once|twice)[^.]*\.", "", para).strip()
    if new != para:
        yield "once", new
    new = re.sub(r"\byou control (?=(?:with [^.,]*? )?(?:gets?|have|has|gains?)\b)", "", para, count=1)
    if new == para and not re.search(r"\btarget [^.,]*you control(?: with [^.,]*?)? can", para):      # the property of a target stays only a report
        new = re.sub(r"\byou control (?=(?:with [^.,]*? )?(?:can|can['’]t)\b)", "", para, count=1)
    m = re.search(r"\byou control (?=becomes?\b)", para)
    if new == para and m and not re.search(r"(?i)\b(?:target|when|whenever)\b", re.split(r"[.,:]", para[:m.start()])[-1]):      # "Vehicles you control become artifact creatures"
        new = para[:m.start()] + para[m.end():]
    if new != para:
        yield "you-control", new
    m = re.search(r"\b(?:for each|number of|(?<!from )among|total (?:power|toughness|mana value) of)\b(?: other| another)? [^.,:]*?\b(you control)\b", para)
    if m:       # a count: "the number of Dragons you control", "+1/+1 for each other Elf you control"
        yield "count-owner", para[:m.start(1)] + "on the battlefield" + para[m.end(1):]
    for new in cond_kind(para):
        yield "cond-kind", new
        break
    new = re.sub(r"\b(attacks|blocks|attacking|blocking) alone\b", r"\1", para, count=1)
    if new != para and "(Whenever" not in para:
        yield "alone", new
    new = re.sub(r"\b(leaves?) the battlefield(?=,| without| this turn)", lambda m: "dies" if m[1] == "leaves" else "die", para, count=1)
    if new != para and re.match(r"(?:.* — )?When", para):
        yield "leaves", new
    m = re.search(r"\b[Nn]ontoken (?=\w)", para)
    if m and (not re.search(r"\b(?:target|[Ss]acrifice) (?:[\w'’-]+,? )*$", para[:m.start()])      # the kind of a target and of a cost stays only a report
              or re.search(r"\b[Ww]hen(?:ever)? you sacrifice [\w ]*$", para[:m.start()])):
        first = para[m.end()].upper() if m[0][0] == "N" else para[m.end()]
        yield "nontoken", para[:m.start()] + first + para[m.end() + 1:]
    m = re.match(r"((?:.*(?:[.:—]|\bturn,) )?)(Each (?:other )?|Other )?([Cc]reature|[Aa]rtifact) tokens? (?=you control (?:have|has|gets?|gains?)\b)", re.sub(r'"[^"]*"', lambda q: "~" * len(q[0]), para))
    if m:      # the nontoken creatures of the same player must not have it
        noun = m[3] + ("" if (m[2] or "").startswith("Each") else "s")
        yield "token-scope", m[1] + (m[2] or "") + noun + " " + para[m.end():]
    for color, new in manas(para):
        yield "mana-" + color, new
    new = re.sub(r"(^|[.:] |— )All ((?:[\w-]+ )?)(creatures|artifacts|lands|permanents|enchantments) (?=(?:have|get|gain|are|can|lose|enter)\b)",
                 lambda m: m[1] + (m[2] + m[3])[:1].upper() + (m[2] + m[3])[1:] + " you control ", para, count=1)
    if new == para:
        new = re.sub(r"\ball ((?:[\w-]+ )?(?:creatures|artifacts|lands|permanents|enchantments)) (?=(?:have|get|gain|are|can|lose|enter)\b)", r"\1 you control ", para, count=1)
    if new != para:
        yield "scope-all", new         # the effect must reach the other player too
    new = re.sub(r"(^|[.] |— )As long as [^,]*, (\w)", lambda m: m[1] + m[2].upper(), para, count=1)
    if new == para:
        new = re.sub(r"(?<! for) as long as [^.,;\"]*(?=[.,;\"]|$)", "", para, count=1)
    if new != para:
        yield "while", new
    new = re.sub(r"(^|[.,] |— )At the beginning of (?:the|your|that player['’]s) next [^,.]*, (\w)", lambda m: m[1] + m[2].upper(), para, count=1)
    if new == para:
        new = re.sub(r",? at the beginning of (?:the|your|that player['’]s) next (?:end step|turn['’]s upkeep|upkeep|main phase|combat)\b", "", para, count=1)
    if new != para:
        yield "later", new         # "at the beginning of the next end step": nothing may happen before
    yield from searches(para)
    yield from scopes(para)
    yield from events(para)
    if m := re.search(r"\b[Aa]t the beginning of (your) next (?:upkeep|end step|draw step)\b", para):
        yield "your-next", para[:m.start(1)] + "the" + para[m.end(1):]
    m = re.match(r"((?:[A-Z][^.:\"]*? — )?)([^:.\"]*\{T\}[^:.\"]*): (?=[A-Z])", para)
    if m and m[2].count("{T}") == 1 and " or {" not in m[2] and "{T} or " not in m[2] and not re.search(r"\b(?:(?:Sacrifice|Exile|Return|Discard) (?:[^,]*\bthis\b|[A-Z])|Put this\b)", m[2]) \
            and not re.search(r"\b(?:[Ss]acrifice|[Ee]xile|[Rr]eturn|[Uu]ntap|[Pp]ut|[Ss]huffle) (?:this\b|[A-Z][a-z])", para[m.end():]):       # a source that is gone cannot show that it was tapped
        rest = ", ".join(x for x in m[2].split(", ") if x != "{T}")
        if rest != m[2] and (rest or not re.match(r"Adds? ", para[m.end():])):            # a free source of mana has no end
            yield "cost-tap", m[1] + (rest or "{0}") + ": " + para[m.end():]


def searches(para):
    """What a search may find, with the kind of the card or a part of it taken away. Only a report: `depth.md` does not require it."""
    m = re.search(r"\b[Ss]earch(?:es)? [^.:]*?\b(?:library|graveyard) for ((?:up to )?(?:any number of|an?|one|two|three|four|five|six|X|that many)) "
                  r"((?:(?!cards?\b)[^.,\s]+ ){1,5})(?=cards?\b)", para) or \
        re.search(r"\b[Ss]earch(?:es)? [^.:]*?\blibrary for (an?) ((?:basic )?(?:Plains|Island|Swamp|Mountain|Forest)\b)(?! card)", para)
    if not m:
        return
    rest = para[m.end():] if m[2].endswith(" ") else " card" + para[m.end():]
    yield "search-kind", para[:m.start(1)] + ("a" if m[1] == "an" else m[1]) + " " + rest.lstrip()
    if m[2].startswith("basic "):
        kind = m[2][6:]
        yield "search-basic", para[:m.start(1)] + ("an" if m[1] == "a" and kind[0] in "AEIOUaeiou" else m[1]) + " " + kind + para[m.end():]


VERB = r"(?:enters|attacks|blocks|dies|becomes blocked|leaves the battlefield|becomes tapped|becomes untapped|is turned face up|cycle|discard|draw|sacrifice|surveil|scry|gain|lose)"
CARDTYPE = r"(?:artifact|creature|enchantment|instant|land|planeswalker|sorcery|battle|noncreature|[A-Z][a-z]+)"
ITEM = r"(?:non-?\w+ (?=artifact|creature|enchantment|land|permanent))?" + CARDTYPE
KINDWORD = (r"(?:(?!(?:Other|All|When|Whenever|At|If|As|Until|During|Each|Have|Equipped|Enchanted|Target|Those|The|You|Up|Two|Attacking)\b)[A-Z][a-z]+|[Nn]on-?\w+|[Tt]oken|[Aa]rtifact|[Aa]ttacking|[Bb]locking|"
            r"[Ll]egendary|[Ww]hite|[Bb]lue|[Bb]lack|[Rr]ed|[Gg]reen|[Cc]olorless|[Mm]ulticolored|[Mm]odified|[Uu]ntapped|[Tt]apped|[Ee]nchantment|[Ss]now|[Cc]ommander)")
GROUP = r"(?=(?: you control| your opponents control| an opponent controls)?(?: with [^.,]*)? (?:get|have|gain|can|enter|attack)\b)"


EARLIER, LATER = {"second": "first", "third": "second", "fourth": "third"}, {"second": "third", "third": "fourth", "fourth": "fifth"}
TOKEN_WORD = "flying|haste|vigilance|trample|lifelink|deathtouch|menace|first strike|double strike|reach|defender|indestructible|hexproof|infect"
COND_KIND = (r"(?<!for )\b((?:if|as long as|unless|while) (?:you|an opponent|that player|defending player|its controller) (?:don't )?controls? (?:at least |exactly )?"
             r"(?:(?:a|an|another|a second|no|two|three|four|five|six|seven|eight|nine|ten|twenty)(?: or more)? )(?:other )?)([\w'’-]+(?: or [\w'’-]+)?)"
             r"(?=(?: (creatures?|lands?|artifacts?|permanents?))?(?:[,.;)](?! non)| with\b| other than| and\b))")
PLAIN = {"creature", "creatures", "permanent", "permanents", "untapped", "tapped"}


def cond_kind(para):
    """The condition "if you control another Knight" with a permanent of any kind instead."""
    for m in re.finditer(COND_KIND, para):
        if m[2] in PLAIN or "(" in para[:m.start()]:
            continue
        many = re.search(r"\b(?:no|two|three|four|five|six|seven|eight|nine|ten|twenty)(?: or more)? (?:other )?$", m[1])
        new = "" if m[3] else "permanents" if many else "permanent"
        rest = para[m.end():].lstrip() if m[3] else para[m.end():]
        yield re.sub(r"\ban (?=permanent|creature|land)", "a ", para[:m.start(2)] + new + rest)


OWN_CHOICE = (r"\b((?:[Rr]eturn|[Pp]ut|[Ee]xile|[Uu]ntap|[Tt]ap|counters? on|attach it to) (?:a|an|another|two|three|one or more|up to (?:one|two|three)(?: other)?) (?:[\w,-]+ ){0,5}?"
              r"(?:creatures?|permanents?|artifacts?|lands?|enchantments?|planeswalkers?|Vehicles?|[A-Z][a-z]+s?)) you control\b")
ORDINAL = r"(?:(?<=your )|(?<=their ))(?:second|third|fourth)(?= (?:spell|card|noncreature spell|creature spell)\b)"


# a group to which something happens: "dealt to attacking creatures you control", "a counter on each Plant you control"
OBJECT = (r"\b((?:(?:to|by|on|[Uu]ntap|[Tt]ap|[Dd]estroy|[Ee]xile|[Rr]eturn|[Gg]oad|[Rr]egenerate)(?: up to \w+)? (?:each |all )(?:of )?(?:the )?(?:other )?(?:[\w,-]+ ){0,4}?|(?:to|by) (?:other )?(?:[\w-]+ ){0,3}?)"
          r"(?:creatures?|permanents?|artifacts?|lands?|enchantments?|planeswalkers?|tokens?|[A-Z][a-z]+s?)) (?:you control|your opponents control|an opponent controls|you don['’]t control)"
          r"(?= with\b|[.,;\"]| until| this turn| by | that| and | unless|$)")


EVENT = r"^([Ww]hen(?:ever)? (?:[^.,\"]|, (?=[A-Z]))*?)"
SUBJECT = r"\b(an? |another |one or more (?:other )?)((?:nontoken )?)"         # "nontoken" is a point of its own
OWNER = r"(?:you control|an opponent controls|your opponents control)"
HAPPENS = r"(?= (?:%s )?(?:with(?:out)? [^.,\"]*? )?(?:enter|die|attack|block|leave|deal|become|is |are ))" % OWNER
EVENTVERB = (r"\b(?:enter|die|attack|block|leave|deal|become|is|are|cast|draw|discard|sacrifice|gain|lose|cycle|tap|play|put|create|ensue|expend|roll|win|mill|scry|surveil|explore|exploit|"
        r"mutate|transform|crew|search|shuffle|pay|copy|copie|activate|get|turn|commit|give|choose|do|venture|complete|proliferate|connive|phase|planeswalk|discover|foretell|untap|exile|reveal)s?\b")
FIGHTS = r"\b(?:dies?|attacks?|blocks?|combat damage)\b"
EVENTNOUN = r"(?:%s|artifacts|lands?|enchantments|planeswalkers?|tokens)" % KINDWORD
EVENTADJ = r"(?:%s|[Bb]asic|[Ee]nchanted|[Ee]quipped|[Hh]istoric|[Ff]ace-down|creature(?= tokens?\b))(?: or (?:white|blue|black|red|green))?" % EVENTNOUN      # after an article: "enchanted creature" alone is the subject of an Aura
EVENTTAKES = (r"^([Ww]hen(?:ever)? (?:you|a player|an opponent|each player) (discard|sacrifice|draw|cycle|mill|reveal)s? )(an? |another |one or more (?:other )?)(?!cards?\b|permanents?\b|nontoken\b)"
              r"[\w-]+(?:,? (?:or|and/or) [\w-]+)?(?: cards?| tokens?| permanents?)?(?=$| for the first| during| while| from)")
NO_CREATURE = (r"(?:Aura|Equipment|Vehicle|Saga|Shrine|Class|Case|Room|Curse|Rune|Food|Treasure|Clue|Blood|Map|Powerstone|Lesson|Cartouche|Background|Gate|Town|Desert|Cave|Plains|Island|Swamp|"
               r"Mountain|Forest|[Aa]rtifact|[Ll]and|[Ee]nchantment|[Pp]laneswalker|[Tt]oken|[Ss]now|[Ll]egendary|[Nn]on-?\w+)s?\b")


def any_kind(words):
    """The word that takes the place of the printed kinds in a trigger: "creature" if every one of them is a kind of creature."""
    return "permanent" if any(re.match(NO_CREATURE, w) for w in re.findall(r"[A-Za-z][\w-]+", words) if w not in ("or", "and")) else "creature"


def events(para):
    """The limits of the event of each trigger, also of one inside a quoted text: which object, whose object, who casts.
    Something outside the limit must happen, and nothing may trigger."""
    seen = set()
    for m in re.finditer(r"\b[Ww]hen(?:ever)?\b", para):
        if para[:m.start()].endswith("("):             # the reminder text of exalted and training is not the ability itself
            continue
        head = para[m.start():].split(",")[0]
        if not re.search(EVENTVERB, head):             # the comma belongs to a name: "Whenever Arahbo, Roar of the World or another Cat ..."
            head = re.match(r"(?:[^,]|, (?=[A-Z]|or |and/or |(?:artifact|creature|enchantment|land|planeswalker)s?\b))*", para[m.start():])[0]      # or to a list of kinds
        for name, new in event(head):
            if name not in seen:
                seen.add(name)
                yield name, para[:m.start()] + new + para[m.start() + len(head):]


def event(head):
    """The same for one trigger: `head` is its text from "When" to the comma."""
    new = re.sub(r"(\bcasts? )(?:an? |another |one or more )(?!spell)[^.,\"]*? spells?\b(?! or)", r"\1a spell", head, count=1)
    if new == head:                # "you discard an artifact card", "you sacrifice another Treasure"
        new = re.sub(EVENTTAKES, lambda m: m[1] + ("a " if m[3] == "an " else m[3]) + ("permanent" if m[2] == "sacrifice" else "card") + "s" * ("more" in m[3]), head, count=1)
    if new == head:
        new = re.sub(EVENT + SUBJECT + r"(?:(?!nontoken)%s )+(creatures?|permanents?|tokens?|lands?|artifacts?|enchantments?)\b(?! token)" % EVENTADJ,
                     lambda m: m[1] + ("a " if m[2] == "an " and not m[4].startswith(("artifact", "enchantment")) else m[2]) + m[3] + m[4], head, count=1)
    if new == head:                # "another Zombie dies", "an artifact enters", "one or more Heroes deal damage": the noun itself is the limit
        def noun(m):
            word = "creature" if re.search(FIGHTS, head) else any_kind(m[4])
            return m[1] + ("a " if m[2] == "an " else m[2]) + m[3] + word + ("s" if "more" in m[2] else "")

        new = re.sub(EVENT + SUBJECT + r"(?!creature|permanent|nontoken)(%s(?:(?:, %s)*,? (?:or|and/or) %s)?)" % ((EVENTNOUN,) * 3) + HAPPENS, noun, head, count=1)
    if new != head:
        yield "event-kind", new
    new = re.sub(EVENT + r" with(?:out)? [^.,\"]*?" + HAPPENS, r"\1", head, count=1)
    if new == head:                # "a spell with {X} in its mana cost", "a spell that targets this creature"
        new = re.sub(r"(\bcasts? an? (?:[\w-]+,? ){0,4}?spell) (?:with|from|during|that targets?|that isn['’]t|that['’]s) [^,.\"]*$", r"\1", head, count=1)
    if new != head:
        yield "event-with", new
    if m := re.search(r"\b(?<!other than )your(?= (?:graveyard|library|hand)\b)", "" if re.search(r"\bcasts?\b", head) else head):
        yield "event-zone", head[:m.start()] + "a" + head[m.end():]
    new = re.sub(EVENT + r"(?<! while)(?<!you or a planeswalker) %s\b" % OWNER, r"\1", head, count=1)
    if new != head:                # the attack of the other player needs a case in that player's turn
        yield "event-attacker" if re.search(r"\b(?:attacks?|blocks?|combat damage)\b", head) else "event-player", new
    new = re.sub(r"\b(?:you cast|an opponent casts)\b", "a player casts", head, count=1)
    if new != head and "this spell" not in head:
        yield "event-caster", new


def scopes(para):
    """Limits that the briefs always asked for and that only the reader could check before: the scope of an effect, both halves of an "or", conditions."""
    new = re.sub(r"(^|[.] |— )During your turn, (?!if )(\w)", lambda m: m[1] + m[2].upper(), para, count=1)
    if new != para:
        yield "turn", new
    new = re.sub(r"^(?!Spells)[^.:]*? spells you cast(?= (?:cost|have))", "Spells you cast", para, count=1)
    if new != para:
        yield "spell-kind", new
    new = re.sub(r"(?:(?<=^)|(?<=[ ]))(?:%s(?:, | and | or |, and |, or | ))+creatures" % KINDWORD + GROUP, lambda m: "Creatures" if m.start() == 0 else "creatures", para, count=1)
    if new == para:
        new = re.sub(r"(^|(?<=Other )|(?<=other )|(?<=All )|(?<=[Uu]ntapped )|(?<=[Aa]ttacking )|(?<=[Bb]locking )|(?<=[Ll]egendary )|(?<=[Mm]odified ))(?!Creatures|Permanents|Lands|Other|All|Spells|Players|Opponents|Artifacts|Enchantments|Tokens)[A-Z][a-z]+(?:s|ves|folk)" + GROUP,
                     lambda m: "Creatures" if m.start() == 0 else "creatures", para, count=1)
    if new != para:
        yield "scope-kind", new
    new = re.sub(r"(\b[Cc]reatures(?: you control| your opponents control)?) with [^.,]*?(?= (?:you control |your opponents control )?(?:get|have|gain|can|can['’]t)\b)", r"\1", para, count=1)
    if new == para:
        new = re.sub(r"(\b[Ee]ach (?:other )?(?:[a-z]+ )?creature(?: you control| an opponent controls)?) with [^.,]*?(?= (?:gets|has|gains|can|can['’]t)\b)", r"\1", para, count=1)
    if new == para:                # "2 damage to each creature without flying": a group, not a target
        new = re.sub(r"(\b(?:[Ee]ach|[Aa]ll) (?:other )?(?:[\w-]+ )?creatures?(?: you control| your opponents control| an opponent controls)?) with(?:out)? [^.,]*?(?=[.,]| and each | and you | gets? | gains? | until )", r"\1", para, count=1)
    if new != para:
        yield "scope-with", new
    new = re.sub(r"(^|[.] |— |, )([Yy])our opponents (?=can['’]t|can |have )", lambda m: m[1] + ("Players " if m[2] == "Y" else "players "), para, count=1)
    if new == para:
        new = re.sub(r"(At the beginning of )each opponent['’]s ", r"\1each player's ", para, count=1)
    if new == para:
        new = re.sub(r"\b([Ee])ach opponent (?=\w+s\b)", lambda m: m[1] + "ach player ", para, count=1)
    if new == para:
        new = para if re.search(r"\btarget [^.]*(?:opponents control|opponent controls) ", para) else re.sub(
            r" (?:your opponents control|an opponent controls)(?= (?:get|have|enter|can['’]t|attack|lose)\b)", "", para, count=1)
    if new != para:
        yield "scope-player", new  # the effect must leave the player of the card alone
    for m in re.finditer(OBJECT, para):
        if not re.search(r"\b(?:target|for each|number of|among|equal|sacrifice)\b", m[1]):
            yield "scope-object", para[:m.start()] + m[1] + para[m.end():]     # the same group of the other player must stay as it is
            break
    for m in re.finditer(OWN_CHOICE, para):       # a choice on resolution without a target: only what you control may be chosen
        rest = para[m.end():].split(".")[0]
        cost = ":" in rest or "rather than pay" in rest or "dditional cost" in para[:m.start()]      # the kind of a cost stays only a report
        if cost or re.search(r"\b(?:target|token|number of|equal)\b", m[1]):
            continue
        yield "own-choice", para[:m.start()] + m[1] + para[m.end():]
        break
    new = re.sub(r"(\bcreature tokens?) with (?!\")[^.,\"]*?(?=[.,]| and \w+ \w| that|$)", r"\1", para, count=1)
    if new != para:
        yield "token-ability", new
    two = re.search(r"\bcreature tokens? with (%s) and (%s)(?=[.,\"]| that|$)" % (TOKEN_WORD, TOKEN_WORD), para)
    if two:                        # "with flying and haste": one of the two must not be enough
        yield "token-first", para[:two.start(1)] + two[2] + para[two.end(2):]
        yield "token-second", para[:two.start(1)] + two[1] + para[two.end(2):]
    new = re.sub(r" unless [^.\"]*(?=[.\"])", "", para, count=1)
    if new != para:
        yield "unless", new
    new = re.sub(ORDINAL, lambda m: EARLIER[m[0]], para, count=1)
    if new != para:
        yield "one-earlier", new   # "their second spell": the first one must do nothing
    new = re.sub(r",? for each (?!of )[^.,\"]*(?=[.,\"]|$)", "", para, count=1)
    if new != para and not re.search(r"\bchoose|vote|pay", para):
        yield "for-each", new      # with exactly one such object the count is not proved
    if m := re.search(r"([+-]X)/([+-]X)(?! counter)", para):
        yield "x-power", para[:m.start()] + m[1][0] + "0/" + m[2] + para[m.end():]
        yield "x-toughness", para[:m.start()] + m[1] + "/" + m[2][0] + "0" + para[m.end():]
    if m := re.search(r", where X is (?:the number of|\w+ the number of|the amount of|the (?:greatest|total)|\w+(?: \w+)?['’]s (?:power|toughness|mana value)|its (?:power|toughness|mana value))[^.\"]*", para):
        yield "x-one", re.sub(r"\ban 1/", "a 1/", re.sub(r"\bX\b", "1", para[:m.start()] + para[m.end():]))
    for m in list(re.finditer(r"\b(an? |another |target )(%s) or (%s)\b(?! or| spell or)" % (ITEM, ITEM), para))[1:2]:     # a second "or": "a Wolf or Werewolf ... an instant or sorcery"
        for name, one in (("or2-first", m[3]), ("or2-second", m[2])):
            article = m[1] if m[1] not in ("a ", "an ") else "an " if one[0].lower() in "aeiou" else "a "
            yield name, para[:m.start()] + article + one + para[m.end():]
    if m := re.search(r"(?<!target )\b(you|a player|a permanent|an opponent) or (a planeswalker you control|a player|a planeswalker|planeswalker|player)\b(?! or)", para):
        yield "or-first", para[:m.start()] + (m[2] if m[2].startswith("a ") else "a " + m[2]) + para[m.end():]
        yield "or-second", para[:m.start()] + m[1] + para[m.end():]
        return
    if m := re.search(r"\bcan['’]t (attack|block) or (attack|block)\b(?! alone)", para):      # both must be refused one time, or shown as "need not" with Lure
        yield "or-first", para[:m.start(1)] + m[2] + para[m.end():]
        yield "or-second", para[:m.start(1)] + m[1] + para[m.end():]
        return
    if m := re.search(r"\b(attacking|blocking|tapped|artifact|legendary) or (attacking|blocking|legendary|snow)(?= creature| artifact| permanent)", para) or re.search(
            r"\b(white|blue|black|red|green) or (white|blue|black|red|green)(?= (?:creature|artifact|enchantment|permanent|spell|card|source|planeswalker)s?\b)", para) or re.search(
            r"\b(creature|artifact|enchantment|planeswalker) or (basic land)(?= card)", para) or re.search(
            r"\b(artifact|enchanted|enchantment|black|white) creature or (artifact|enchanted|enchantment|black|white)(?= creature)", para):
        yield "or-first", para[:m.start()] + m[2] + para[m.end():]
        yield "or-second", para[:m.start()] + m[1] + para[m.end():]
        return
    if m := re.match(r"((?:[^.\"]*? — )?(?:When|Whenever) [^.\"]*?)\b(%s) or (%s)\b" % (VERB, VERB), para):
        if (m[2], m[3]) != ("cycle", "discard"):                  # a cycled card is discarded (702.29a), so "cycle or" adds nothing
            yield "or-first", m[1] + m[3] + para[m.end():]         # the name says which part is taken away
        rest = para[m.end():]
        yield "or-second", m[1] + m[2] + (rest.replace(" by ", " ", 1) if m[3] == "becomes blocked" and rest.startswith(" by ") else rest)
    elif m := re.search(r"\b(an? |another |target )(%s), (%s), or (%s)\b" % (ITEM, ITEM, ITEM), para):
        parts = m.groups()[1:]                                             # "target artifact, creature, or enchantment": one of the three is taken away
        for n, name in enumerate(("or-first", "or-second", "or-third")):
            two = [x for i, x in enumerate(parts) if i != n]
            article = m[1] if m[1] not in ("a ", "an ") else "an " if two[0][0].lower() in "aeiou" else "a "
            yield name, para[:m.start()] + article + " or ".join(two) + para[m.end():]
    elif m := re.search(r"\bbecomes the target of a (spell) or (ability)\b", para):          # both must happen: an ability of a permanent, too
        yield "or-first", para[:m.start(1) - 2] + "an ability" + para[m.end():]
        yield "or-second", para[:m.start(1)] + "spell" + para[m.end():]
    elif m := re.search(r"\b(target )(player|opponent) or (planeswalker)\b", para) or re.search(
            r"\b(an? |another |target )(%s) or (%s)\b(?! or| spell or)" % (ITEM, ITEM), para):
        for name, one in (("or-first", m[3]), ("or-second", m[2])):
            article = m[1] if m[1] not in ("a ", "an ") else "an " if one[0].lower() in "aeiou" else "a "
            yield name, para[:m.start()] + article + one + para[m.end():]
    elif m := re.search(r"\b((?:an? |another |[Tt]arget )+(?:%s )+)(%s) or (%s)\b(?! or| spell or)" % (ADJ, ITEM, ITEM), para):
        yield "or-first", para[:m.start()] + m[1] + m[3] + para[m.end():]          # "target attacking Wolf or Werewolf"
        yield "or-second", para[:m.start()] + m[1] + m[2] + para[m.end():]


GRANT = (r"(?:flying|trample|haste|first strike|double strike|deathtouch|lifelink|vigilance|reach|menace|hexproof|indestructible|shroud|flash|defender|fear|intimidate|"
         r"protection from [^,.]*?)")
STEP = (r"(?:draws? (?:a|two|three|four|\d+) cards?|(?:gains?|loses?) \d+ life|scry \d+|surveil \d+|mills? (?:a|two|three|\d+) cards?|"
        r"creates? [^.,\"]*? tokens?(?: with [^.,\"]*)?|discards? (?:a|two|three) cards?|untaps? (?:it|that creature|this creature)|taps? (?:it|that creature|this creature)|"
        r"puts? (?:a|two|three) [+-]\d/[+-]\d counters? on [^.,\"]*?|(?:it |this creature |[A-Z]\w+ )?deals \d+ damage to [^.,\"]*?|exiles? [^.,\"]*?graveyard|"
        r"investigate|proliferate|destroys? [^.,\"]*|gains? %s(?:(?: and |, | or )%s)*(?: until end of turn)?)" % (GRANT, GRANT))
WHO = r"(?:(?:you|that player|its controller|each opponent|that creature|this creature|they|it) )?"


# Sentences that the one before needs, or that only say when the ability can be used.
BOUND = re.compile(r"Activate |This ability (?:triggers|costs)|Spend this mana|Put (?:the rest|up to)|Then put the rest|You may (?:reveal|choose new targets)|If (?:you|they|that player|a player) (?:do|does),|When you do,")


def steps(para):
    """Twins of one paragraph with one step of its effect taken away: a second keyword, "and draw a card", a later sentence, one entry of a list."""
    found, bare = [], re.sub(r" ?\([^()]*\)", "", para)      # the reminder text of a keyword that goes must go too
    m = re.search(r"(gets? [+-]\w+/[+-]\w+|(?:gains?|has|have) \w+(?: \w+)?|becomes? an? [^.,\"]*?) and (?:gains?|has|have) %s(?= until| as long|\.|,|$)" % GRANT, bare)
    if m:
        found.append(("step-keyword", bare[:m.start()] + m[1] + bare[m.end():]))
    m = re.search(r"\b(gains?|has|have) (%s) and (%s)(?= until|\.|,|$)" % (GRANT, GRANT), bare)
    if m:
        found += [("step-first", bare[:m.start()] + m[1] + " " + m[3] + bare[m.end():]), ("step-second", bare[:m.start()] + m[1] + " " + m[2] + bare[m.end():])]
    hidden = re.sub(r"\([^()]*\)|\"[^\"]*\"", lambda x: chr(0xE000) * len(x[0]), para)      # same length, so the positions fit
    m = re.search(r",? and %s%s(?=\.|$)" % (WHO, STEP), hidden)
    if m:
        end = " until end of turn" if re.search(r" gains? .* until end of turn$", para[m.start():m.end()]) else ""      # "gets +1/+1 and gains reach until end of turn"
        found.append(("step-and", para[:m.start()] + end + para[m.end():]))
    for n, m in enumerate(re.finditer(r"(?<=[.]) (?:Then )?%s%s\.(?= |$|%s)" % (WHO, STEP, chr(0xE000)), hidden, re.I), 1):
        found.append((f"step-sentence{n}", para[:m.start()] + re.sub(r"^ \([^()]*\)", "", para[m.end():])))
    starts = [] if "\n" in para else [m.end() for m in re.finditer(r"(?<=[.]) (?=[A-Z])", hidden)]
    for n, (s, e) in enumerate(zip(starts, [x - 1 for x in starts[1:]] + [len(para)]), 1):
        if not BOUND.match(para[s:e]):                      # any other later sentence: "You have no maximum hand size."
            found.append((f"step-later{n}", (para[:s - 1] + para[e:]).strip()))
    for n, m in enumerate(re.finditer(r"(?<=, )%s%s, (?=(?:then |and )?(?:you |they |that player )?%s)" % (WHO, STEP, STEP), hidden), 1):
        found.append((f"step-list{n}", para[:m.start()] + re.sub(r"^(?:then|and) ", "", para[m.end():])))
    if "copy" in para and (m := re.search(r"\bexcept [^.\"]*?\bhas (this ability|\"[^\"]*\"|%s)(?=[.]|$)" % GRANT, para)):
        end = "." if m[1].endswith('."') and m.end(1) == len(para) else ""
        cut = re.search(r",? and (?:it |she |he )?has $", para[:m.start(1)]) if "name is" in m[0] else None
        found.append(("step-except", para[:cut.start() if cut else m.start(1)] + ("" if cut else "reach") + para[m.end(1):] + end))   # a harmless ability: "except it's 1/4." cannot be read
    elif "copy" in para and "except it has this ability and \"" in para:
        found.append(("step-except", para.replace("has this ability and \"", "has \"", 1)))
    for n, (name, new) in enumerate(found):
        if new in [x[1] for x in found[:n]]:
            continue
        if new.count("target") == para.count("target") or name in ("step-keyword", "step-first", "step-second") and new.count("target") == bare.count("target"):
            yield name, new                          # a step with its own target cannot go: the choice of the target would be refused


@aside
def amounts(para):
    """Twins of one paragraph with one printed amount made larger by one."""
    body = plain = para
    head = re.match(r"[^\"]*?: ", plain) if re.match(r"[^.\"]*(?:\{[^}]+\}|Sacrifice|Discard|Pay|Tap|Remove)[^.\"]*: ", plain) else None
    start = head.end() if head else 0
    for name, pattern in (
        ("damage", r"deals (\d+) damage"), ("prevent", r"[Pp]revent the next (\d+) "), ("life", r"(?:gains?|loses?) (\d+) life"),
        ("stat", r"[+-](\d+)/[+-]\d+(?! counter)"), ("toughness", r"[+-]\d+/[+-]([1-9]\d*)(?! counter)"), ("draw", r"[Dd]raws? (a card|two cards|three cards)"),
        ("count", r"\b(two|three|four|five|six) (?!or more|or less|or fewer|target)\w"),
        ("counter", r"\b(a|two|three) [+-]\d/[+-]\d counters?\b"),
        ("targets", r"(?<!or )\b(two|three|four|five) (?:other )?target \w"),
        ("compare", r" (\d+|two|three|four|five|six|seven) or (?:less|greater|more|fewer)"),
        ("ordinal", "(%s)" % ORDINAL),
    ):
        m = re.search(pattern, body[start:])
        if not m or name == "targets" and re.match(r"(?:.* — )?(?:When|Whenever|At) .*\bup to ", body):    # the engine never offers one more, so no refusal can be written
            continue
        if name == "count" and body[:start + m.start()].endswith("up to "):    # "up to two cards" at the resolution: one more is a script error, no refusal
            continue
        old = m[1]
        new = (str(int(old) + 1) if old.isdigit() else {"a card": "two cards", "two cards": "three cards",
               "three cards": "four cards"}.get(old) or LATER.get(old) or NUMBER.get(old))
        text = body[:start + m.start(1)] + new + body[start + m.end(1):]
        if name == "counter" and old == "a":
            text = re.sub(r"(two [+-]\d/[+-]\d) counter\b", r"\1 counters", text, count=1)
        yield name, text


def bare(text):
    """`text` without its reminder text. A copy that does not compile gets a second try with it: the reminder text of a part that went may be all that stops it."""
    return re.sub(r" ?\([^()]*\)", "", text)


def variants(row):
    """Twins as dicts: key, paragraph index, kind, text, and `strip` when the choices of the subject must go."""
    ps = paragraphs(row)
    ks = [kind(p.split("\n")[0], row) for p in ps]
    spell = is_spell(row)

    def put(i, new):
        return "\n".join(x for x in ps[:i] + ([new] if new else []) + ps[i + 1:] if x)

    fixed = [i for i, p in enumerate(ps) if re.match(r"Enchant \w", p)]
    yield {"key": "full", "text": "\n".join(ps)}
    if not ps or all(k == "reminder" for k in ks):
        return
    yield {"key": "blank", "text": "\n".join(p if i in fixed or k == "reminder" else nothing(row, p)
                                             for i, (p, k) in enumerate(zip(ps, ks)))}
    if spell and "spell" in ks:    # "Whenever you cast a creature spell this turn, ..." alone is a trigger of its own
        yield {"key": "effect", "kind": "spell", "strip": "cast", "text": "\n".join(
            nothing(row, p) if k == "spell" else p for p, k in zip(ps, ks))}
    for i, (p, k) in enumerate(zip(ps, ks)):
        if k == "reminder" or i in fixed:
            continue
        if k == "keyword":
            parts = re.sub(r"\s*\([^()]*\)", "", p).split(", ")
            if len(parts) > 1 and all(KEYWORDS.match(x) for x in parts):
                for x in parts:
                    rest = ", ".join(y for y in parts if y != x)
                    yield {"key": f"p{i + 1}:{x.lower()}", "i": i, "kind": k, "text": put(i, rest[:1].upper() + rest[1:])}
                continue
        yield {"key": f"p{i + 1}", "i": i, "kind": k, "text": put(i, nothing(row, p))}
        if k == "activated":
            head = re.match(r"(?:[^\"]*?\S): ", p)
            if head:
                yield {"key": f"p{i + 1}:effect", "i": i, "kind": k, "strip": i + 1, "text": put(i, head[0] + NOTHING)}
        if k == "triggered":
            head = re.match(r"(?:[^\".]*? — )?(?:When|Whenever|At)\b[^\".]*?, (?!or |and |if )", p)
            if head:
                yield {"key": f"p{i + 1}:effect", "i": i, "kind": k, "strip": 0, "text": put(i, head[0] + "you gain 0 life.")}
        modes = p.split("\n")
        for n, mode in enumerate(modes[1:], 1):
            yield {"key": f"p{i + 1}:mode{n}", "i": i, "kind": "mode",
                   "text": put(i, "\n".join(modes[:n] + ["• " + NOTHING] + modes[n + 1:]))}
        for name, text in (*limits(p), *steps(p)):
            yield {"key": f"p{i + 1}:limit:{name}", "i": i, "kind": "limit", "text": put(i, text)}
        if k != "keyword":
            for name, text in amounts(p):
                yield {"key": f"p{i + 1}:amount:{name}", "i": i, "kind": "amount", "text": put(i, text)}


KEEP = re.compile(r"\s*(?!target_group|divisions|mode|modes|mode_group|target)\w")


def strip_choices(case, subject, name, where):
    """Take the targets and modes away from the casts, or from the activations of paragraph `where`."""
    who = "|".join([r"\$" + re.escape(a) for a in subject] + [re.escape(quote(PRE + name))])

    def edit(m):
        tail = m[2]
        block = re.search(r"choosing\s*\{([^{}]*(?:\{[^{}]*\}[^{}]*)*)\}", tail)
        keep = [s.strip() for s in block[1].split(";") if s.strip() and KEEP.match(s)] if block else []
        tail = re.sub(r"choosing\s*\{[^{}]*(?:\{[^{}]*\}[^{}]*)*\}", "", tail)
        tail = re.sub(r"targeting\s+(?:\[[^\]]*\]|\([^)]*\)|[\w$]+(?:\s*,\s*[\w$]+)*)", "", tail)
        return m[1] + tail + (" choosing { " + " ".join(k + ";" for k in keep) + " }" if keep else "") + ";"

    if subject:                    # an effect that does nothing asks for no choice
        case = re.sub(r"^\s*[A-Z]\w*\s+choose\s+for\s+(?:%s)\b(?:[^;{]|\{[^{}]*\})*;[^\n]*$" % who, "", case, flags=re.M)
    if not where:
        return case
    verb = (r"cast\s+(?:%s)(?:\s+as\s+\$\w+)?" % who if where == "cast"
            else r"activate\s+(?:%s)\s+ability\s+printed\s+%s\b" % (who, where))
    return re.sub(r"(\b%s)((?:[^;{]|\{[^{}]*(?:\{[^{}]*\}[^{}]*)*\})*);" % verb, edit, case)
