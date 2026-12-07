"""Default printing for each card, so the dashboard can show the art the hosted app shows.

The hosted app never stores card images. It derives a public Scryfall file URL
from the printing UUID in its deck catalog, catalog.json and presentation.json;
given that directory, the dashboard does the same from the same two files.
"""

import copy
import json
from pathlib import Path
import re


UUID = re.compile(r'[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}')


class Printings:
    """Oracle identity -> default printing, reread only when the catalog changes."""

    def __init__(self, deck: Path | None = None):
        self.deck = Path(deck) if deck else None
        self.stamp, self.value = None, {}

    def get(self) -> dict:
        if self.deck is None:
            return {}
        try:
            paths = (self.deck / 'catalog.json', self.deck / 'presentation.json')
            stamp = tuple((path.stat().st_mtime_ns, path.stat().st_size) for path in paths)
            if stamp != self.stamp:
                catalog, presentation = (json.loads(path.read_text(encoding='utf-8')) for path in paths)
                # The files are aligned by row; a mismatch would show the wrong card's art.
                if (catalog['oracle_release'] != presentation['oracle_release']
                        or len(catalog['cards']) != len(presentation['cards'])):
                    raise ValueError('deck catalog and presentation differ')
                self.value = {card[0]: art[0] for card, art in zip(catalog['cards'], presentation['cards'])
                              if isinstance(card[0], str) and isinstance(art[0], str) and UUID.fullmatch(art[0])}
                self.stamp = stamp
        except (OSError, ValueError, KeyError, IndexError, TypeError):
            self.stamp, self.value = None, {}
        return self.value


def with_printings(data: dict | None, printings: dict) -> dict | None:
    if not data or not printings:
        return data
    result = copy.copy(data)
    result['cards'] = [{**card, 'printing_id': printings[card['id']]} if card.get('id') in printings else card
                       for card in data.get('cards', [])]
    return result
