import { Terminal } from '@xterm/xterm';
import { FitAddon } from '@xterm/addon-fit';
import '@xterm/xterm/css/xterm.css';
import './fonts.css';
import init, { BrowserGame } from '../pkg/termigate_td.js';
import { installFramebuffer } from './framebuffer.js';

const host = document.querySelector('#terminal');
const status = document.querySelector('#status');
const fontFamily = '"Termigate Mono"';
const fontSize = 14;
const stepMs = 1000 / 60;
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

async function play() {
  await Promise.all([
    init(),
    document.fonts.load(`400 ${fontSize}px ${fontFamily}`),
    document.fonts.load(`700 ${fontSize}px ${fontFamily}`),
  ]);
  const term = new Terminal({
    fontFamily, fontSize, scrollback: 0,
    customGlyphs: true, lineHeight: 1, letterSpacing: 0,
    screenReaderMode: new URLSearchParams(location.search).get('a11y') === '1',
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
  let frameState = 'idle';
  let needsFit = false;
  let dpr = window.devicePixelRatio;
  let frameTime;
  let nextFrame;
  let request;

  const requestFit = () => { needsFit = true; };
  const observer = new ResizeObserver(requestFit);
  observer.observe(host);
  window.visualViewport?.addEventListener('resize', requestFit, { signal });
  document.addEventListener('visibilitychange', () => {
    nextFrame = undefined;
    frameTime = undefined;
    if (!document.hidden && frameState === 'painting') term.refresh(0, term.rows - 1);
  }, { signal });

  function stop() {
    running = false;
    cancelAnimationFrame(request);
    observer.disconnect();
    listeners.abort();
    game.finish();
    game.free();
    term.dispose();
    host.replaceChildren();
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
    stop();
    const restart = document.createElement('button');
    restart.textContent = 'Play again';
    restart.onclick = () => location.reload();
    status.replaceChildren(restart);
    status.hidden = false;
    restart.focus();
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

  // Rust returns one ordered diff of the whole screen. Keep at most one in
  // flight so xterm never falls behind or loses the base of the next diff.
  function writeFrame(bytes) {
    if (!bytes.length) return;
    frameState = 'parsing';
    term.write(bytes, () => { frameState = 'painting'; });
  }

  function advance(now) {
    if (!running || document.hidden || frameState !== 'idle' || now === undefined) return;
    const due = now + deadlineToleranceMs;
    nextFrame ??= now;
    if (due < nextFrame) return;
    // Stay on the original 60 Hz timeline and skip missed deadlines without
    // sending a burst of frames after a stall.
    nextFrame += (1 + Math.floor((due - nextFrame) / stepMs)) * stepMs;
    if (needsFit) {
      if (renderer.handleDevicePixelRatioChange()) term.refresh(0, term.rows - 1);
      fit.fit();
      game.resize(term.cols, term.rows);
      needsFit = false;
    }
    writeFrame(terminalDiff(game.frame(stepMs)));
  }

  term.onRender(() => {
    if (frameState !== 'painting') return;
    frameState = 'idle';
    // On a 60 Hz display the paint can arrive after our rAF callback in
    // the same refresh. Use that deadline as soon as xterm finishes.
    queueMicrotask(() => advance(frameTime));
  });

  function tick(now) {
    if (!running) return;
    if (window.devicePixelRatio !== dpr) {
      dpr = window.devicePixelRatio;
      requestFit();
    }
    frameTime = now;
    advance(now);
    request = requestAnimationFrame(tick);
  }

  const enter = game.enter_screen();
  const first = terminalDiff(game.frame(0));
  const initialFrame = new Uint8Array(enter.length + first.length);
  initialFrame.set(enter);
  initialFrame.set(first, enter.length);
  writeFrame(initialFrame);
  status.hidden = true;
  term.focus();
  request = requestAnimationFrame(tick);
}

play().catch(error => {
  showError('Could not start Termigate TD. Reload the page to try again.');
  console.error(error);
});
