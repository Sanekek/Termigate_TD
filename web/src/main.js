import { Terminal } from '@xterm/xterm';
import { FitAddon } from '@xterm/addon-fit';
import '@xterm/xterm/css/xterm.css';
import './fonts.css';
import init, { BrowserGame, import_save } from '../pkg/termigate_td.js';
import { installFramebuffer } from './framebuffer.js';

const host = document.querySelector('#terminal');
const status = document.querySelector('#status');
const fontFamily = '"Termigate Mono"';
const fontSize = 14;
const deadlineToleranceMs = 0.5;
const syncStart = new TextEncoder().encode('\x1b[?2026h');
const syncEnd = new TextEncoder().encode('\x1b[?2026l');

function terminalDiff(bytes) {
  // xterm parses the entire Uint8Array before its next paint. Its DEC 2026
  // end marker would otherwise force a full repaint even for a one-cell diff.
  if (bytes.length >= syncStart.length + syncEnd.length &&
      syncStart.every((byte, i) => bytes[i] === byte) &&
      syncEnd.every((byte, i) => bytes[bytes.length - syncEnd.length + i] === byte)) {
    return bytes.subarray(syncStart.length, bytes.length - syncEnd.length);
  }
  return bytes;
}

function showError(message) {
  status.textContent = message;
  status.hidden = false;
}

function showQuitMenu(saveText) {
  const menu = document.querySelector('#quit-menu');
  const restart = document.querySelector('#restart');
  const download = document.querySelector('#download-save');
  const upload = document.querySelector('#import-save');
  const fileInput = document.querySelector('#save-file');
  const message = document.querySelector('#save-message');

  restart.onclick = () => location.reload();
  download.onclick = () => {
    const url = URL.createObjectURL(new Blob([saveText], { type: 'text/plain' }));
    const link = document.createElement('a');
    link.href = url;
    link.download = 'termigate-td-progress.txt';
    link.click();
    setTimeout(() => URL.revokeObjectURL(url), 1000);
  };
  upload.onclick = () => fileInput.click();
  fileInput.onchange = async () => {
    const [file] = fileInput.files;
    fileInput.value = '';
    if (!file) return;

    upload.disabled = true;
    restart.disabled = true;
    try {
      let text;
      try {
        text = await file.text();
      } catch {
        message.textContent = 'Could not read the save file.';
        return;
      }
      if (!window.confirm('Replace your current browser save with the selected file?')) return;
      saveText = import_save(text);
      message.textContent = 'Save imported. Select Play again to use it.';
    } catch (error) {
      message.textContent = error.message;
    } finally {
      upload.disabled = false;
      restart.disabled = false;
      upload.focus();
    }
  };
  menu.hidden = false;
  restart.focus();
}

async function play() {
  const [{ memory }] = await Promise.all([
    init(),
    document.fonts.load(`400 ${fontSize}px ${fontFamily}`),
    document.fonts.load(`700 ${fontSize}px ${fontFamily}`),
  ]);
  const screenReaderMode = new URLSearchParams(location.search).get('a11y') === '1';
  const term = new Terminal({
    fontFamily, fontSize, scrollback: 0,
    customGlyphs: true, lineHeight: 1, letterSpacing: 0,
    screenReaderMode,
    theme: { background: '#101010' },
  });
  const fit = new FitAddon();
  term.loadAddon(fit);
  term.open(host);
  let renderer;
  try {
    renderer = installFramebuffer(term);
  } catch (error) {
    term.dispose();
    host.replaceChildren();
    showError('Termigate TD needs WebGL 2. Enable it in your browser and reload.');
    console.error(error);
    return;
  }
  fit.fit();
  const game = new BrowserGame(term.cols, term.rows);
  const encoder = new TextEncoder();
  const listeners = new AbortController();
  const { signal } = listeners;
  let running = true;
  let accessibilityWritePending = false;
  let needsFit = false;
  let dpr = window.devicePixelRatio;
  let lastFrame;
  let framePeriod;
  let nextFrame;
  let request;

  const requestFit = () => { needsFit = true; };
  const observer = new ResizeObserver(requestFit);
  observer.observe(host);
  window.visualViewport?.addEventListener('resize', requestFit, { signal });
  document.addEventListener('visibilitychange', () => {
    nextFrame = undefined;
    lastFrame = undefined;
  }, { signal });

  function stop(exportSave = false) {
    running = false;
    cancelAnimationFrame(request);
    observer.disconnect();
    listeners.abort();
    game.finish();
    const saveText = exportSave ? game.export_save() : undefined;
    game.free();
    term.dispose();
    host.replaceChildren();
    return saveText;
  }

  host.addEventListener('webglcontextlost', () => {
    queueMicrotask(() => {
      if (!running) return;
      stop();
      showError('Termigate TD lost its WebGL context. Reload the page to try again.');
    });
  }, { capture: true, signal });

  const input = bytes => {
    if (!running || game.input(bytes)) return;
    showQuitMenu(stop(true));
  };
  term.onData(data => input(encoder.encode(data)));
  term.onBinary(data => input(Uint8Array.from(data, c => c.charCodeAt(0))));
  // xterm's wheel protocol handles vertical deltas. Trackpads can also send
  // a sideways wheel gesture, which the game's SGR parser already supports.
  term.attachCustomWheelEventHandler(event => {
    if (Math.abs(event.deltaX) <= Math.abs(event.deltaY)) return true;
    const rect = host.querySelector('.xterm-screen').getBoundingClientRect();
    const col = 1 + Math.floor((event.clientX - rect.left) * term.cols / rect.width);
    const row = 1 + Math.floor((event.clientY - rect.top) * term.rows / rect.height);
    if (col >= 1 && col <= term.cols && row >= 1 && row <= term.rows) {
      const button = event.deltaX < 0 ? 66 : 67;
      input(encoder.encode(`\x1b[<${button};${col};${row}M`));
      event.preventDefault();
    }
    return false;
  });
  host.addEventListener('contextmenu', event => event.preventDefault(), { signal });

  function render(elapsed) {
    const pointer = game.frame(elapsed);
    const pixelWords = term.cols * term.rows * 2;
    const pixelBytes = pixelWords * Uint32Array.BYTES_PER_ELEMENT;
    const pixels = new Uint8Array(memory.buffer, pointer, pixelBytes);
    const glyphs = new Uint32Array(memory.buffer, pointer + pixelBytes, game.frame_words() - pixelWords);
    renderer.draw(pixels, glyphs);

    // Only screen readers need a terminal buffer. Keep its diffs in order
    // without letting the asynchronous parser hold up a visual frame.
    if (screenReaderMode && !accessibilityWritePending) {
      const bytes = terminalDiff(game.accessibility_frame());
      if (bytes.length) {
        accessibilityWritePending = true;
        term.write(bytes, () => { accessibilityWritePending = false; });
      }
    }
  }

  function advance(now) {
    const cap = game.fps_limit();
    const period = cap > 0 ? 1000 / cap : 0;
    if (period !== framePeriod || nextFrame === undefined) {
      nextFrame = lastFrame === undefined ? now : lastFrame + period;
      framePeriod = period;
    }
    if (period) {
      const due = now + deadlineToleranceMs;
      if (due < nextFrame) return;
      // Skip missed presentation deadlines while retaining their elapsed time.
      nextFrame += (1 + Math.floor((due - nextFrame) / period)) * period;
    }
    if (needsFit && !accessibilityWritePending) {
      renderer.handleDevicePixelRatioChange();
      fit.fit();
      game.resize(term.cols, term.rows);
      needsFit = false;
    }
    const elapsed = lastFrame === undefined ? 0 : now - lastFrame;
    lastFrame = now;
    render(elapsed);
  }

  function tick(now) {
    if (!running) return;
    if (window.devicePixelRatio !== dpr) {
      dpr = window.devicePixelRatio;
      requestFit();
    }
    if (!document.hidden) advance(now);
    request = requestAnimationFrame(tick);
  }

  term.write(game.enter_screen());
  status.hidden = true;
  term.focus();
  request = requestAnimationFrame(tick);
}

play().catch(error => {
  showError('Could not start Termigate TD. Reload the page to try again.');
  console.error(error);
});
