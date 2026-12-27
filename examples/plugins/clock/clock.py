"""An example rust-via plugin. See spec/plugins.md."""

import json
import sys
import threading
import time

settings = {"day": "#ffb429", "night": "#3355ff"}


def listen():
    """rust-via sends a line at the start and whenever something changes."""
    for line in sys.stdin:
        settings.update(json.loads(line).get("settings") or {})


threading.Thread(target=listen, daemon=True).start()
while True:
    now = time.localtime()
    color = settings["day"] if 7 <= now.tm_hour < 19 else settings["night"]
    print(json.dumps({"meters": [{"fill": now.tm_min * 100 // 60, "color": color}]}), flush=True)
    time.sleep(1)
