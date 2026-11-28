"""Start an extracted game in a real pseudo-terminal and quit with the keyboard."""
import os
import pty
import select
import subprocess
import sys
import tempfile
import time
from pathlib import Path


def play(command, args, directory):
    master, slave = pty.openpty()
    try:
        env = dict(os.environ, TERMIGATE_TD_SAVE=str(Path(directory) / "progress"))
        with subprocess.Popen(command + args, stdin=slave, stdout=slave, stderr=slave,
                              cwd=directory, env=env) as game:
            try:
                output = bytearray()
                deadline = time.monotonic() + 20
                sent_quit = False
                while time.monotonic() < deadline:
                    if select.select([master], [], [], 0.2)[0]:
                        output.extend(os.read(master, 65536))
                        if not sent_quit and b"\x1b[?1049h" in output and len(output) > 1000:
                            os.write(master, b"q")
                            sent_quit = True
                        if b"\x1b[?1049l" in output:
                            assert sent_quit and game.wait(timeout=5) == 0
                            return
                    elif game.poll() is not None:
                        break
                raise RuntimeError(f"Game failed terminal smoke test for {args}")
            finally:
                if game.poll() is None:
                    game.kill()
    finally:
        os.close(master)
        os.close(slave)


with tempfile.TemporaryDirectory() as work:
    for arguments in ([], ["--level", "3"]):
        play(sys.argv[1:], arguments, work)
