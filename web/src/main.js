import { Terminal } from '@xterm/xterm';
import { FitAddon } from '@xterm/addon-fit';
import '@xterm/xterm/css/xterm.css';
import './fonts.css';
import './quit-menu.css';
import './save-warning.css';
import init, { BrowserGame, BrowserSaveAction, BrowserBenchmarkState, version } from '../pkg/termigate_td.js';
import { installFramebuffer } from './framebuffer.js';

const host = document.querySelector('#terminal');
const status = document.querySelector('#status');
const saveWarning = document.querySelector('#save-warning');
const saveDownload = document.querySelector('#save-download');
const quitSaveWarning = document.querySelector('#quit-save-warning');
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

function showQuitMenu() {
  const menu = document.querySelector('#quit-menu');
  const restart = document.querySelector('#restart');
  document.querySelector('#quit-version').textContent = `Version ${version()}`;
  restart.onclick = () => location.reload();
  menu.hidden = false;
  restart.focus();
}

function downloadFile(text, filename = 'termigate-td-progress.txt') {
  const url = URL.createObjectURL(new Blob([text], { type: 'text/plain;charset=utf-8' }));
  const link = document.createElement('a');
  link.href = url;
  link.download = filename;
  // Safari can ignore a programmatic click on a detached anchor.
  document.body.append(link);
  link.click();
  link.remove();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

async function play() {
  const [{ memory }] = await Promise.all([
    init(),
    document.fonts.load(`400 ${fontSize}px ${fontFamily}`),
    document.fonts.load(`700 ${fontSize}px ${fontFamily}`),
  ]);
  // xterm's screen-reader buffer is the browser smoke test's text oracle.
  // This is a test-only hook, not a supported accessibility mode.
  const params = new URLSearchParams(location.search);
  const textMirror = params.get('test-text') === '1';
  const term = new Terminal({
    fontFamily, fontSize, scrollback: 0,
    customGlyphs: true, lineHeight: 1, letterSpacing: 0,
    screenReaderMode: textMirror,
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
  const game = new BrowserGame(term.cols, term.rows, params.get('mode') === 'benchmark');
  const fileInput = document.querySelector('#save-file');
  const encoder = new TextEncoder();
  const listeners = new AbortController();
  const { signal } = listeners;
  let running = true;
  let choosingSave = false;
  let filePickerTimer;
  let saveFailed = false;
  let textWritePending = false;
  let needsFit = false;
  let dpr = window.devicePixelRatio;
  let lastFrame;
  let framePeriod;
  let nextFrame;
  let request;
  let benchmarkRun;
  const canvasSize = () => `${renderer.overlay.width} × ${renderer.overlay.height}`;
  const display = () => `${canvasSize()} at ${renderer.dpr}× DPR`;
  // Conditions the browser observes but Rust cannot. They feed both the
  // in-terminal report and the downloaded file.
  function benchmarkWarnings() {
    const warnings = [];
    if (benchmarkRun.hiddenCount) warnings.push('The tab was hidden during the run. Browser throttling may affect the result.');
    if (benchmarkRun.displayChanges) warnings.push('Canvas dimensions or device pixel ratio changed during the run.');
    if (textMirror) warnings.push('The test text mirror was enabled and may affect frame pacing.');
    return warnings;
  }
  // The report itself is drawn on the terminal. The display details below only
  // describe the run while it is active; a finished run keeps its numbers.
  function trackBenchmarkDisplay() {
    if (!benchmarkRun || benchmarkRun.finished) return;
    const current = display();
    if (current !== benchmarkRun.endDisplay) {
      benchmarkRun.endDisplay = current;
      benchmarkRun.displayChanges++;
    }
  }
  function updateBenchmark(state) {
    if (state === BrowserBenchmarkState.Idle) {
      benchmarkRun = undefined;
      return;
    }
    if (state === BrowserBenchmarkState.Running) {
      // `R` restarts from Completed without passing through Idle.
      if (!benchmarkRun || benchmarkRun.finished) {
        const initial = display();
        benchmarkRun = {
          startDisplay: initial, endDisplay: initial, displayChanges: 0,
          hiddenCount: 0, finished: false,
        };
      }
      return;
    }
    // Completed: freeze the run and hand its browser warnings to the report.
    if (benchmarkRun && !benchmarkRun.finished) {
      benchmarkRun.finished = true;
      game.set_benchmark_warnings(benchmarkWarnings().join('\n'));
    }
  }
  function downloadBenchmarkReport() {
    if (!benchmarkRun) return;
    const gl = renderer.gl;
    const debug = gl.getExtension('WEBGL_debug_renderer_info');
    const startedMs = game.benchmark_started_unix_ms();
    const environment = [
      'Platform: browser (WebAssembly)',
      'Renderer: WebGL 2 framebuffer with Canvas 2D glyphs',
      `Started at (ISO UTC): ${startedMs == null ? 'Unavailable' : new Date(startedMs).toISOString()}`,
      `Browser user agent: ${navigator.userAgent}`,
      `Reported logical processors: ${navigator.hardwareConcurrency || 'Unavailable'}`,
      `Reported device memory (GiB): ${navigator.deviceMemory ?? 'Unavailable'}`,
      `WebGL renderer: ${gl.getParameter(debug?.UNMASKED_RENDERER_WEBGL ?? gl.RENDERER) ?? 'Unavailable'}`,
      `Canvas at start (device px): ${benchmarkRun.startDisplay}`,
      `Canvas at end (device px): ${benchmarkRun.endDisplay}`,
      `Canvas or pixel ratio changes: ${benchmarkRun.displayChanges}`,
      `Tab hidden events: ${benchmarkRun.hiddenCount}`,
      `Test text mirror: ${textMirror ? 'Enabled' : 'Disabled'}`,
    ].join('\n');
    downloadFile(game.benchmark_report(environment, ''), game.benchmark_filename());
    game.mark_benchmark_downloaded();
  }

  const requestFit = () => { needsFit = true; };
  // Rust records failed browser-storage writes (private mode, blocked site
  // data, quota). Keep the warning in sync instead of losing progress silently.
  function syncSaveWarning() {
    const failed = game.save_failed();
    if (failed === saveFailed) return;
    saveFailed = failed;
    saveWarning.hidden = !failed;
    if (failed) {
      console.warn('Termigate TD: browser storage is blocked or full; progress is not being saved.');
    }
  }
  const observer = new ResizeObserver(requestFit);
  observer.observe(host);
  window.visualViewport?.addEventListener('resize', requestFit, { signal });
  document.addEventListener('visibilitychange', () => {
    if (!document.hidden && choosingSave) closeFilePicker();
    if (document.hidden && benchmarkRun && !benchmarkRun.finished) benchmarkRun.hiddenCount++;
    nextFrame = undefined;
    lastFrame = undefined;
  }, { signal });
  // Some browsers and webviews never fire `cancel` for a dismissed file
  // dialog. Regaining focus is the reliable signal that it closed.
  window.addEventListener('focus', () => {
    if (choosingSave) closeFilePicker();
  }, { signal });

  function stop() {
    if (!running) return;
    running = false;
    cancelAnimationFrame(request);
    observer.disconnect();
    listeners.abort();
    game.finish();
    // `finish` performs the final save, so check the result before freeing.
    const exitSaveFailed = game.save_failed();
    game.free();
    term.dispose();
    host.replaceChildren();
    saveWarning.hidden = true;
    quitSaveWarning.hidden = !exitSaveFailed;
  }

  host.addEventListener('webglcontextlost', () => {
    queueMicrotask(() => {
      if (!running) return;
      stop();
      showError('Termigate TD lost its WebGL context. Reload the page to try again.');
    });
  }, { capture: true, signal });

  function closeFilePicker() {
    choosingSave = false;
    clearTimeout(filePickerTimer);
    if (running) term.focus();
  }

  function openFilePicker() {
    choosingSave = true;
    // Keep a fallback in case neither `change`, `cancel`, nor `focus` arrives.
    clearTimeout(filePickerTimer);
    filePickerTimer = setTimeout(closeFilePicker, 60000);
    fileInput.click();
  }

  saveDownload.addEventListener('click', () => {
    if (!running) return;
    downloadFile(game.export_save());
    term.focus();
  }, { signal });

  fileInput.addEventListener('cancel', closeFilePicker, { signal });
  fileInput.addEventListener('change', async () => {
    const [file] = fileInput.files;
    fileInput.value = '';
    try {
      if (!file) return;
      const text = new TextDecoder('utf-8', { fatal: true }).decode(await file.arrayBuffer());
      if (running) game.prepare_import(text);
    } catch {
      if (running) game.import_read_failed();
    } finally {
      closeFilePicker();
    }
  }, { signal });

  const input = bytes => {
    if (!running || choosingSave) return;
    if (!game.input(bytes)) {
      stop();
      showQuitMenu();
      return;
    }
    if (game.take_benchmark_download_request()) downloadBenchmarkReport();
    switch (game.take_save_action()) {
      case BrowserSaveAction.Download:
        downloadFile(game.export_save());
        break;
      case BrowserSaveAction.PickFile:
        openFilePicker();
        break;
    }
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
    updateBenchmark(game.benchmark_frame_submitted());

    // Keep the test-only text mirror in order without letting the
    // asynchronous parser hold up a visual frame.
    if (textMirror && !textWritePending) {
      const bytes = terminalDiff(game.mirror_frame());
      if (bytes.length) {
        textWritePending = true;
        term.write(bytes, () => { textWritePending = false; });
      }
    }
  }

  function advance(now) {
    syncSaveWarning();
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
    if (needsFit && !textWritePending) {
      renderer.handleDevicePixelRatioChange();
      fit.fit();
      game.resize(term.cols, term.rows);
      trackBenchmarkDisplay();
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
