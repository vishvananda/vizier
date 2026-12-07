#!/usr/bin/env python3
"""Launch a pipeline service from an exact executor with a passing workflow receipt."""

import sys

from card_agent_workflow_runtime import main


if __name__ == '__main__':
    try:
        main()
    except (ValueError, OSError) as error:
        print(f'tested workflow startup refused: {error}', file=sys.stderr)
        sys.exit(2)
