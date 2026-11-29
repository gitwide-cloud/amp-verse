"""Produce suggestions only. The preceding failed strict check remains a release blocker."""
from pathlib import Path
import subprocess
result=subprocess.run(['cargo','clippy','--fix','--allow-dirty','--allow-staged','--workspace','--all-targets','--locked','--','-D','warnings'])
patch=subprocess.run(['git','diff','--binary'],check=True,capture_output=True).stdout
Path('lint-suggestions.patch').write_bytes(patch)
print(f'Review-only suggestions: {len(patch)} bytes; cleanup command exit {result.returncode}. No source was committed or qualified.')
