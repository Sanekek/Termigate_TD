"""Start an extracted game in a real pseudo-terminal and quit with the keyboard."""
import os
import pty
import select
import subprocess
import sys
import tempfile
import termios
import time
from pathlib import Path


def play(command, args, directory, quit_key):
    master, slave = pty.openpty()
    try:
        initial_mode = termios.tcgetattr(slave)
        env = dict(os.environ, TERMIGATE_TD_SAVE=str(Path(directory) / "progress"))
        with subprocess.Popen(command + args, stdin=slave, stdout=slave, stderr=slave,
                              cwd=directory, env=env) as game:
            try:
                output = bytearray()
                deadline = time.monotonic() + 20
                sent_shortcut = False
                confirmed = False
                while time.monotonic() < deadline:
                    if select.select([master], [], [], 0.2)[0]:
                        output.extend(os.read(master, 65536))
                        if not sent_shortcut and b"\x1b[?1049h" in output and len(output) > 1000:
                            os.write(master, quit_key)
                            sent_shortcut = True
                        if quit_key == b"q" and not confirmed and b"Quit the game?" in output:
                            os.write(master, b"y")
                            confirmed = True
                        if b"\x1b[?1049l" in output:
                            assert sent_shortcut and (confirmed or quit_key == b"\x03")
                            assert game.wait(timeout=5) == 0
                            restored_mode = termios.tcgetattr(slave)
                            if sys.platform == "darwin":
                                # macOS sets PENDIN when canonical mode is restored.
                                initial_mode[3] &= ~termios.PENDIN
                                restored_mode[3] &= ~termios.PENDIN
                            assert restored_mode == initial_mode, (
                                f"Terminal settings after exit: {restored_mode!r}; "
                                f"expected: {initial_mode!r}"
                            )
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
        for quit_key in (b"q", b"\x03"):
            play(sys.argv[1:], arguments, work, quit_key)
