import { BrowserBenchmarkState } from '../pkg/termigate_td.js';
import './benchmark-report.css';

const dialog = document.querySelector('#benchmark-report');
const title = document.querySelector('#benchmark-title');
const metrics = document.querySelector('#benchmark-metrics');
const config = document.querySelector('#benchmark-config');
const phases = document.querySelector('#benchmark-phases');
const warningsList = document.querySelector('#benchmark-warnings');
const body = dialog.querySelector('.benchmark-body');
const numbers = new Intl.NumberFormat(undefined, { maximumFractionDigits: 0 });

function element(tag, label) {
  const node = document.createElement(tag);
  node.textContent = label;
  return node;
}

function detail(label, value, unit = '') {
  const group = document.createElement('div');
  const data = element('dd', value);
  if (unit && value !== 'N/A') data.append(element('small', ` ${unit}`));
  group.append(element('dt', label), data);
  return group;
}

function showSummary(summary, canvas, warnings) {
  document.querySelector('#benchmark-version').textContent =
    `Termigate TD v${summary.version} · Benchmark revision ${summary.revision}`;
  document.querySelector('#benchmark-run').textContent =
    `${summary.workload} · Completed · ${summary.seconds} s · ${numbers.format(summary.frames)} frames submitted`;
  metrics.replaceChildren(
    detail('Average FPS', summary.fps.toFixed(1)),
    detail('Median interval', summary.median, 'ms'),
    detail('P95 interval', summary.p95, 'ms'),
    detail('P99 interval', summary.p99, 'ms'),
  );
  const rows = summary.phases.map(phase => {
    const row = document.createElement('tr');
    const name = element('th', phase.name);
    name.scope = 'row';
    row.append(name, ...[
      `${phase.start}–${phase.end} s`, phase.fps.toFixed(1), numbers.format(phase.frames), phase.p95,
    ].map(value => element('td', value)));
    return row;
  });
  phases.replaceChildren(...rows);
  warningsList.replaceChildren(...warnings.map(warning => element('li', warning)));
  warningsList.hidden = warnings.length === 0;
  config.replaceChildren(
    detail('Terminal grid', summary.grid.replaceAll(' x ', ' × ').replace(' -> ', ' → ')),
    detail('Canvas (device px)', canvas ?? 'Unavailable'),
    detail('Frame limit', summary.frameLimit),
    detail('Intervals over 50 ms', numbers.format(summary.slowGaps)),
  );
  dialog.showModal();
  // Keep the first section visible when the report scrolls on a small screen.
  dialog.scrollTop = 0;
  body.scrollTop = 0;
  title.focus({ preventScroll: true });
}

export function createBenchmarkReport(game, renderer, { signal, textMirror, downloadFile, onClose }) {
  let activeRun;
  let downloadContext;
  const canvasSize = () => `${renderer.overlay.width} × ${renderer.overlay.height}`;
  const display = () => `${canvasSize()} at ${renderer.dpr}× DPR`;

  document.addEventListener('visibilitychange', () => {
    if (activeRun && document.hidden) activeRun.hiddenCount++;
  }, { signal });

  function trackDisplay() {
    if (!activeRun) return;
    const current = display();
    if (current !== activeRun.endDisplay) {
      activeRun.endDisplay = current;
      activeRun.displayChanges++;
    }
  }

  function update(state) {
    if (state === BrowserBenchmarkState.Idle) {
      activeRun = undefined;
      return;
    }
    if (state === BrowserBenchmarkState.Running) {
      if (!activeRun) {
        const initialDisplay = display();
        activeRun = {
          startCanvas: canvasSize(), startDisplay: initialDisplay, endDisplay: initialDisplay,
          displayChanges: 0, hiddenCount: 0,
        };
      }
      return;
    }

    const extraWarnings = [];
    if (activeRun?.hiddenCount) extraWarnings.push('The tab was hidden during the run. Browser throttling may affect the result.');
    if (activeRun?.displayChanges) extraWarnings.push('Canvas dimensions or device pixel ratio changed during the run.');
    if (textMirror) extraWarnings.push('The test text mirror was enabled and may affect frame pacing.');
    const summary = game.benchmark_summary();
    downloadContext = { run: activeRun, startedMs: summary.startedMs, extraWarnings };
    showSummary(summary, activeRun?.startCanvas, [...summary.warnings, ...extraWarnings]);
    activeRun = undefined;
  }

  document.querySelector('#benchmark-download').addEventListener('click', () => {
    const { run, startedMs, extraWarnings } = downloadContext;
    const gl = renderer.gl;
    const debug = gl.getExtension('WEBGL_debug_renderer_info');
    const environment = [
      'Platform: browser (WebAssembly)',
      'Renderer: WebGL 2 framebuffer with Canvas 2D glyphs',
      `Started at (ISO UTC): ${new Date(startedMs).toISOString()}`,
      `Browser user agent: ${navigator.userAgent}`,
      `Reported logical processors: ${navigator.hardwareConcurrency || 'Unavailable'}`,
      `Reported device memory (GiB): ${navigator.deviceMemory ?? 'Unavailable'}`,
      `WebGL renderer: ${gl.getParameter(debug?.UNMASKED_RENDERER_WEBGL ?? gl.RENDERER) ?? 'Unavailable'}`,
      `Canvas at start (device px): ${run?.startDisplay ?? 'Unavailable'}`,
      `Canvas at end (device px): ${run?.endDisplay ?? 'Unavailable'}`,
      `Canvas or pixel ratio changes: ${run?.displayChanges ?? 'Unavailable'}`,
      `Tab hidden events: ${run?.hiddenCount ?? 'Unavailable'}`,
      `Test text mirror: ${textMirror ? 'Enabled' : 'Disabled'}`,
    ].join('\n');
    downloadFile(game.benchmark_report(environment, extraWarnings.join('\n')), game.benchmark_filename());
  }, { signal });

  dialog.addEventListener('close', () => {
    downloadContext = undefined;
    game.dismiss_benchmark_report();
    onClose();
  }, { signal });

  return { dialog, update, trackDisplay, get open() { return Boolean(downloadContext); } };
}
