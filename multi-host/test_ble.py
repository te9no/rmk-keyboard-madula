"""Each RMK mock-clock test needs its own process, as in nextest."""
import json, os, subprocess, sys
from pathlib import Path
artifacts = [json.loads(line) for line in Path(sys.argv[1]).read_text().splitlines()]
tests, = [item["executable"] for item in artifacts if item.get("executable") and item["profile"]["test"]]
names = [line.split(": test")[0] for line in subprocess.check_output([tests, "--list"], text=True).splitlines()
         if line.startswith(("ble::", "hid::", "state::")) and line.endswith(": test")]
assert any("switching_away_keeps_an_encrypted_link" in name for name in names)
failed = []
for name in names:
    result = subprocess.run([tests, "--exact", name], env={**os.environ, "NEXTEST": "1"},
                            capture_output=True, text=True, timeout=30)
    if result.returncode:
        print(result.stdout, result.stderr)
        failed.append(name)
    else:
        print("PASS", name)
print(len(names), "isolated tests,", len(failed), "failures")
if failed:
    sys.exit(str(failed))
