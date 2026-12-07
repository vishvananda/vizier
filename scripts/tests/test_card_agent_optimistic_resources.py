"""Discovery shim for shared optimistic-resource fixtures."""

import unittest
from card_agent_fixtures import OPTIMISTIC_RESOURCES

globals().update({name: value for name, value in vars(OPTIMISTIC_RESOURCES).items() if not name.startswith("__")})

if __name__ == "__main__":
    unittest.main()
