"""Exercise startup, quit, and save transfers in a real pseudo-terminal."""
import os
import pty
import re
import select
import subprocess
import sys
import tempfile
import termios
import time
from pathlib import Path

SGR = re.compile(rb"\x1b\[[0-9;]*m")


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
                            os.write(master, b"\x1b[B\r")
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


def play_saves(command, directory):
    master, slave = pty.openpty()
    active = directory / "progress.txt"
    original = "version=2\ncurrency=241\ncleared=1\n"
    active.write_text(original)
    incoming = directory / "backup café.txt"
    incoming.write_text("version=1\ncurrency=365\ncleared=3\nshow_enemy_hp=0\n")
    (directory / "invalid.txt").write_text("version=2\n")
    backup = directory / "termigate-td-progress.txt"
    env = dict(os.environ, TERMIGATE_TD_SAVE=str(active))

    def send(keys):
        os.write(master, keys.encode())

    def wait_for(text):
        output = bytearray()
        deadline = time.monotonic() + 10
        while time.monotonic() < deadline:
            if select.select([master], [], [], 0.2)[0]:
                output.extend(os.read(master, 65536))
                # A translucent HUD can emit a different background for each letter.
                if text.encode() in SGR.sub(b"", output):
                    return
        raise RuntimeError(f"Did not see {text!r} in terminal")

    def open_import(name):
        send("\r")
        wait_for("Enter a file path")
        send(name + "\r")

    try:
        with subprocess.Popen(command + ["--level", "3"], stdin=slave, stdout=slave,
                              stderr=slave, cwd=directory, env=env) as game:
            try:
                wait_for("Start wave")
                send("\x1b")
                wait_for("GAME MENU")
                send("wa\r")
                wait_for("Download save")
                send("\r")
                wait_for("Enter a file path")
                send("\r")
                wait_for("Save exported")
                exported = backup.read_text()
                assert "currency=241\n" in exported
                assert active.read_text() == original

                send("\r")
                wait_for("Enter a file path")
                send("\r")
                wait_for("File exists. Choose another path")
                assert backup.read_text() == exported

                send("s")
                open_import("invalid.txt")
                wait_for("Invalid Termigate TD save file")
                assert active.read_text() == original

                open_import(str(incoming))
                wait_for("Import this save?")
                send("\r")
                wait_for("SAVES")
                assert active.read_text() == original

                # An unreplaceable storage path must leave the running game in Saves.
                active.unlink()
                active.mkdir()
                open_import(incoming.name)
                wait_for("Import this save?")
                send("s\r")
                wait_for("Could not replace the current save")
                assert active.is_dir()
                active.rmdir()

                open_import(incoming.name)
                wait_for("Import this save?")
                send("s\r")
                wait_for("Save imported")
                assert "currency=73\n" in active.read_text()
                assert "cleared=3\n" in active.read_text()
                assert "show_enemy_hp=0\n" in active.read_text()
                send("\x03")
                wait_for("\x1b[?1049l")
                assert game.wait(timeout=5) == 0
            finally:
                if game.poll() is None:
                    game.kill()
    finally:
        os.close(master)
        os.close(slave)


with tempfile.TemporaryDirectory() as work:
    command = sys.argv[1:]
    for arguments in ([], ["--level", "3"]):
        for quit_key in (b"q", b"\x03"):
            play(command, arguments, work, quit_key)
    play_saves(command, Path(work))
