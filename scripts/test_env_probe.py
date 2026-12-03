"""Stand-in for the planting test: prints the names visible in the process environment."""

import os

print("ENV-BEGIN")
print(" ".join(sorted(os.environ)))
print("ENV-END")
