# Copyright (c) 2026 Freefall contributors
# SPDX-License-Identifier: MIT

"""The real brain with the scripted fake model, for client tests.

Listens on a free loopback port, prints `PORT <n>`, and serves until stdin
closes. No model, no key, no network beyond 127.0.0.1; the task store is in
memory. The temporary session token uses the normal owner-only location.

    python clients/scripts/fake_brain.py --data-dir .scratch/fake-brain
"""

import argparse
import asyncio
import os
import sys
from pathlib import Path

from freefall.config import Config
from freefall.server import Hub, session_listener, socket_path


def configure_confirm_notepad(args) -> None:
    # Manual test only. Keep this fixture narrower than a general fake model:
    # a single fixed line, a private Notepad session, and no other action.
    from freefall.server import dispatch
    from freefall.safety.gate import Verdict

    async def assess(self, cmd, *a, **kw):
        if (
            self.s.mode == "background"
            and self.s.target_app
            and self.s.target_app.lower().removesuffix(".exe") == "notepad"
            and cmd.raw == 'type "FREEFALL CONFIRM TEST"'
        ):
            return Verdict("confirm", "manual disposable Notepad test", 1.0)
        return Verdict("deny", "outside the disposable Notepad scenario", 1.0)

    dispatch.WireGate.assess = assess
    dispatch.SCRIPTED_VENDORS = set()
    os.environ["FREEFALL_FAKE_SCRIPT_FILE"] = str(Path(__file__).with_name("confirm_notepad.txt"))
    args.provider = "fake:scripted"


async def main(args) -> None:
    if args.confirm_notepad:
        configure_confirm_notepad(args)
    cfg = Config(provider=args.provider, decider="fake", stt="fake:search", data_dir=args.data_dir)
    hub = Hub(cfg)
    async with session_listener(hub, "127.0.0.1", 0, socket_path(0).parent) as server:
        port = server.sockets[0].getsockname()[1]
        print(f"PORT {port}", flush=True)
        await asyncio.get_running_loop().run_in_executor(None, sys.stdin.read)


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--provider", default="fake:demo")
    ap.add_argument("--data-dir", required=True)
    ap.add_argument("--confirm-notepad", action="store_true", help="manual disposable Notepad confirmation fixture")
    asyncio.run(main(ap.parse_args()))
