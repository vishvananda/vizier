"""Discovery shim for shared optimistic fixtures."""

import unittest
from card_agent_fixtures import OPTIMISTIC

globals().update({name: value for name, value in vars(OPTIMISTIC).items() if not name.startswith("__")})

if __name__ == "__main__":
    unittest.main()
