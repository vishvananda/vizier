"""Discovery shim for shared workset fixtures."""

import unittest
from card_agent_fixtures import WORKSETS

globals().update({name: value for name, value in vars(WORKSETS).items() if not name.startswith("__")})

if __name__ == "__main__":
    unittest.main()
