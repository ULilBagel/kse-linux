#!/usr/bin/env python3
"""Set the reserved AppImage ELF update field without changing runtime offsets."""
from pathlib import Path
import re
import subprocess
import sys

runtime, output = map(Path, sys.argv[1:])
data = bytearray(runtime.read_bytes())
sections = subprocess.check_output(["readelf", "-SW", runtime], text=True)
match = re.search(r"\.upd_info\s+PROGBITS\s+[0-9a-f]+\s+([0-9a-f]+)\s+([0-9a-f]+)", sections)
if not match:
    raise SystemExit("Missing .upd_info in AppImage runtime")
offset, size = (int(field, 16) for field in match.groups())
info = Path(__file__).with_name("update-info").read_bytes().strip()
if not (0 < len(info) < size and offset + size <= len(data)):
    raise SystemExit("Invalid update section")
data[offset:offset + size] = info.ljust(size, b"\0")
output.write_bytes(data)
