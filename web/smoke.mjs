// Exercise the shipped files under a Pages project path, with real browser input.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtemp, readFile, rm } from 'node:fs/promises';
import { createServer } from 'node:http';
import { tmpdir } from 'node:os';
import { extname, join, resolve, sep } from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium } from 'playwright';

const cargoToml = await readFile(new URL('../Cargo.toml', import.meta.url), 'utf8');
const appVersion = cargoToml.match(/^name = "termigate-td"\nversion = "([^"]+)"/m)?.[1];
assert(appVersion, 'could not read the app version from Cargo.toml');

const root = await mkdtemp(join(tmpdir(), 'termigate-web-'));
const prefix = '/Termigate_TD/';
const webglArgs = ['--enable-unsafe-swiftshader', '--disable-accelerated-2d-canvas'];
const server = createServer(async (req, res) => {
  const path = new URL(req.url, 'http://localhost').pathname;
  const file = resolve(root, path.slice(prefix.length) || 'index.html');
  try {
    assert(path.startsWith(prefix) && file.startsWith(root + sep));
    const bytes = await readFile(file);
    const mime = {
      '.html': 'text/html', '.css': 'text/css', '.js': 'text/javascript',
      '.wasm': 'application/wasm', '.woff2': 'font/woff2',
    };
    res.writeHead(200, { 'Content-Type': mime[extname(file)] ?? 'application/octet-stream' }).end(bytes);
  } catch {
    res.writeHead(404).end();
  }
});

async function exercise(url, endless) {
  const browser = await chromium.launch({
    executablePath: process.env.CHROMIUM_PATH,
    args: webglArgs,
  });
  try {
    const viewport = { width: 800, height: 560 };
    const page = await browser.newPage({ viewport });
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    page.on('requestfailed', req => errors.push(req.url()));
    page.on('response', res => { if (res.status() >= 400) errors.push(res.url()); });
    await page.route('**/*', route => {
      if (route.request().url().startsWith(url)) return route.continue();
      errors.push(route.request().url());
      return route.abort();
    });
    const key = 'termigate-td.progress';
    await page.addInitScript(({ key, endless }) => {
      window.paintTimes = [];
      const blit = WebGL2RenderingContext.prototype.blitFramebuffer;
      WebGL2RenderingContext.prototype.blitFramebuffer = function (...args) {
        if (window.renderDelay) {
          const start = performance.now();
          while (performance.now() - start < window.renderDelay) {}
        }
        Reflect.apply(blit, this, args);
        window.paintTimes.push(performance.now());
        if (window.paintTimes.length > 120) window.paintTimes.shift();
      };
      if (!sessionStorage.fixture) {
        localStorage.setItem(key, 'version=1\ncurrency=245\ncleared=1\n' +
          (endless ? '' : 'fps_limit=30\n'));
        sessionStorage.fixture = 'loaded';
      }
    }, { key, endless });
    const row = label => page.locator('.xterm-accessibility-tree > div').filter({ hasText: label }).first();
    async function wait(label) {
      try {
        await row(label).waitFor({ state: 'attached', timeout: 15000 });
      } catch (cause) {
        const rows = await page.locator('.xterm-accessibility-tree > div').allTextContents();
        throw new Error('Missing ' + label + '\n' + rows.join('\n').replace(/▀+/g, '·')
          + '\n' + errors.join('\n'), { cause });
      }
    }
    async function clickLabel(label) {
      await wait(label);
      const point = await row(label).evaluate((el, label) => {
        const range = document.createRange();
        const start = el.textContent.indexOf(label);
        range.setStart(el.firstChild, start);
        range.setEnd(el.firstChild, start + label.length);
        const rect = range.getBoundingClientRect();
        return [rect.x + rect.width / 2, rect.y + rect.height / 2];
      }, label);
      await page.mouse.click(...point);
    }
    const press = key => page.keyboard.press(key);
    let introStarted;
    async function accelerateIntro() {
      await page.locator('#status').waitFor({ state: 'hidden' });
      await press('Space');
      introStarted = performance.now();
    }
    async function openHubMenu() {
      // The accelerated intro lasts 0.8 seconds of game time.
      await page.waitForTimeout(Math.max(0, 1100 - (performance.now() - introStarted)));
      await press('Escape');
      await wait('KINGDOM MENU');
    }
    async function upload(text) {
      const chooser = page.waitForEvent('filechooser');
      await clickLabel('Import save');
      await (await chooser).setFiles({
        name: 'progress.txt', mimeType: 'text/plain', buffer: Buffer.from(text),
      });
    }
    async function download() {
      const pending = page.waitForEvent('download');
      await press('Enter');
      const backup = await pending;
      assert.equal(backup.suggestedFilename(), 'termigate-td-progress.txt');
      return readFile(await backup.path(), 'utf8');
    }
    async function quit() {
      await press('q');
      await wait('Quit the game?');
      await press('ArrowDown');
      await press('Enter');
      const quitMenu = page.locator('#quit-menu');
      const restart = quitMenu.getByRole('button', { name: 'Play', exact: true });
      await restart.waitFor();
      assert.equal(await quitMenu.getByRole('button').count(), 1);
      assert(await restart.evaluate(el => el === document.activeElement));
      const versionLabel = quitMenu.locator('#quit-version');
      await versionLabel.waitFor();
      assert.equal((await versionLabel.textContent()).trim(), `Version v${appVersion}`);
    }
    // `test-text` mirrors the rendered frame into xterm's text buffer so the
    // assertions below can read labels. It is a test-only hook.
    await page.goto(url + '?test-text=1');
    await accelerateIntro();
    await wait(/TERMIGATE_TD.*Peasants/);
    const hasWebgl = await page.locator('.xterm-screen > canvas').evaluateAll(
      canvases => canvases.some(canvas => canvas.getContext('webgl2') !== null)
    );
    assert(hasWebgl, 'expected a WebGL terminal renderer');
    await openHubMenu();
    await page.mouse.move(30, 30);
    await page.mouse.wheel(0, 53);
    await wait('▶ Bestiary');
    await clickLabel('Settings');
    await clickLabel('Unit HP text:');
    const saved = await page.evaluate(key => localStorage.getItem(key), key);
    assert.match(saved, /currency=49\n/);
    assert.match(saved, /cleared=1\n/);
    assert.match(saved, /show_enemy_hp=0\n/);
    await page.waitForTimeout(100);
    assert.equal(await page.locator('#save-warning').isHidden(), true);
    await page.reload();
    await accelerateIntro();
    await wait(/TERMIGATE_TD.*Peasants/);
    await openHubMenu();
    await clickLabel('Settings');
    await wait(/Unit HP text: off/i);
    await press('Escape');
    await page.setViewportSize({ width: 280, height: 145 });
    await wait('Terminal too small');
    await page.setViewportSize(viewport);
    await wait(/TERMIGATE_TD.*Peasants/);
    if (endless) {
      const cdp = await page.context().newCDPSession(page);
      for (const scale of [1, 0.9, 1, 1.3]) {
        await cdp.send('Emulation.setDeviceMetricsOverride', {
          ...viewport, deviceScaleFactor: scale, mobile: false,
        });
        await page.waitForFunction(scale => {
          const text = document.querySelector('.termigate-overlay');
          return Math.abs(devicePixelRatio - scale) < 0.001 &&
            Math.abs(text.width / text.getBoundingClientRect().width - scale) < 0.01;
        }, scale);
        const { pixelWidth, pixelHeight, artBounds, textBounds } = await page.evaluate(() => {
          const art = document.querySelector('.termigate-layer:not(.termigate-overlay)');
          const text = document.querySelector('.termigate-overlay');
          return {
            pixelWidth: text.width / art.width,
            pixelHeight: text.height / art.height,
            artBounds: art.getBoundingClientRect().toJSON(),
            textBounds: text.getBoundingClientRect().toJSON(),
          };
        });
        assert(Number.isInteger(pixelWidth) && pixelWidth > 0, `expected integer pixel size at DPR ${scale}`);
        assert.equal(pixelHeight, pixelWidth, `expected square game pixels at DPR ${scale}`);
        assert.deepEqual(textBounds, artBounds, `expected aligned canvas layers at DPR ${scale}`);
        await wait(/TERMIGATE_TD.*Peasants/);
      }
      await wait('[war map]');
      const point = await page.locator('.termigate-layer:not(.termigate-overlay)').evaluate(art => {
        const bounds = art.getBoundingClientRect();
        const cellWidth = bounds.width / art.width;
        const cellHeight = bounds.height / (art.height / 2);
        // The last row ends with "[war map] [bestiary]".
        const offset = ' [bestiary]'.length + '[war map]'.length / 2;
        return [bounds.right - offset * cellWidth, bounds.bottom - cellHeight / 2];
      });
      await page.mouse.click(...point);
    } else {
      await press('m');
    }
    await wait('[ Campaign ]');
    if (endless) {
      await clickLabel('[ Endless ]');
      await wait('Twin Bridges');
    }
    await press('Enter');
    await wait(endless ? 'Start Endless' : 'Start wave');
    await page.mouse.move(380, 300);
    await page.mouse.down({ button: 'right' });
    await page.mouse.move(470, 340, { steps: 4 });
    await page.mouse.up({ button: 'right' });
    if (endless) {
      await press('e');
    } else {
      // Compare the cap with the actual WebGL submission rate.
      await wait('30 fps');
      const cappedFps = await page.evaluate(() => {
        const times = window.paintTimes.slice(-15);
        return (times.length - 1) * 1000 / (times.at(-1) - times[0]);
      });
      assert(cappedFps >= 27 && cappedFps <= 32, `30 FPS cap submitted ${cappedFps} FPS`);

      await page.evaluate(() => {
        window.paintTimes = [];
        const tree = document.querySelector('.xterm-accessibility-tree');
        window.addEventListener('keydown', event => {
          if (event.code !== 'KeyE') return;
          const start = performance.now();
          const observer = new MutationObserver(() => {
            // Twin Fords spawns its second wolf and first boar at 3 seconds.
            if (!tree.textContent.includes('1 left to arrive · 3 on the field')) return;
            window.waveElapsed = performance.now() - start;
            observer.disconnect();
          });
          observer.observe(tree, { subtree: true, childList: true, characterData: true });
        }, { capture: true, once: true });
        window.renderDelay = 160;
      });
      await press('e');
      // The forced render delay exceeds the native simulation's 100 ms clamp.
      await page.waitForFunction(() => window.waveElapsed, null, { timeout: 6000 });
      const waveElapsed = await page.evaluate(() => window.waveElapsed);
      assert(waveElapsed >= 2700 && waveElapsed < 4700, `3 seconds of battle took ${waveElapsed} ms`);
      const slowFps = await row(/\d+ fps/).textContent();
      const measured = await page.evaluate(() => {
        const times = window.paintTimes.slice(-10);
        window.renderDelay = 0;
        return (times.length - 1) * 1000 / (times.at(-1) - times[0]);
      });
      const displayed = Number(slowFps.match(/(\d+) fps/)[1]);
      assert(Math.abs(displayed - measured) <= 1.5, `HUD showed ${displayed} FPS at ${measured} FPS`);
    }
    if (!endless) {
      await press('Escape');
      await wait('GAME MENU');
      await press('w');
      await press('ArrowLeft');
      await wait('▶ Saves');
      await press('Enter');
      await wait('▶ Download save');
      const original = await download();
      assert.equal(original, await page.evaluate(key => localStorage.getItem(key), key));

      await upload('version=2\n');
      await wait('Invalid Termigate TD save file');
      assert.equal(await page.evaluate(key => localStorage.getItem(key), key), original);

      const imported = original.replace('show_enemy_hp=0', 'show_enemy_hp=1');
      // A byte-order mark from a Windows editor must not invalidate a save.
      await upload(`\uFEFF${imported}`);
      await wait('Import this save?');
      await wait('▶ Cancel');
      await press('Enter');
      await wait('▶ Import save');
      assert.equal(await page.evaluate(key => localStorage.getItem(key), key), original);

      await upload(imported);
      await wait('Import this save?');
      await clickLabel('Replace save');
      await wait('Save imported');
      await wait(/TERMIGATE_TD.*Peasants/);
      // Importing stamps a new save time and must keep every other field.
      const stored = await page.evaluate(key => localStorage.getItem(key), key);
      const savedAt = text => Number(text.match(/^saved_at=(\d+)$/m)?.[1]);
      const withoutTime = text => text.replace(/^saved_at=\d+\n/m, '');
      assert.equal(withoutTime(stored), withoutTime(imported));
      assert(savedAt(stored) >= savedAt(imported), 'importing must refresh the save time');
      await press('Escape');
      await wait('KINGDOM MENU');
      await clickLabel('Settings');
      await wait(/Unit HP text: on/i);
      await press('Escape');
    }
    await quit();
    if (!endless) {
      await press('Enter');
      await page.locator('.xterm').waitFor();
      await accelerateIntro();
      await wait(/TERMIGATE_TD.*Peasants/);
      await openHubMenu();
      await clickLabel('Settings');
      await wait(/Unit HP text: on/i);
    }
    if (endless) {
      // A first-time player can finish the tutorial even if browser storage is disabled.
      await page.addInitScript(() => {
        Object.defineProperty(window, 'localStorage', { get() { throw new DOMException('Blocked', 'SecurityError'); } });
      });
      await page.reload();
      await accelerateIntro();
      await wait('The courtyard gate');
      await press('Escape');
      await wait(/TERMIGATE_TD.*Peasants/);
      await press('Escape');
      await wait('KINGDOM MENU');
      await clickLabel('Saves');
      await wait('▶ Download save');
      const progress = await download();
      assert.match(progress, /tutorial_seen=1\n/);
      await upload('version=2\ncurrency=100\ncleared=1\n');
      await wait('Import this save?');
      await clickLabel('Replace save');
      await wait('Could not replace the current save');
      await press('ArrowUp');
      await wait('▶ Download save');
      assert.equal(await download(), progress);

      // The blocked-storage banner offers a way to keep progress.
      await page.locator('#save-warning').waitFor({ state: 'visible' });
      const pending = page.waitForEvent('download');
      await page.getByRole('button', { name: 'Download save' }).click();
      assert.equal((await pending).suggestedFilename(), 'termigate-td-progress.txt');

      await press('Control+c');
      await page.getByRole('button', { name: 'Play', exact: true }).waitFor();
      await page.locator('#quit-save-warning').waitFor({ state: 'visible' });
    }
    assert.deepEqual(errors, []);
  } finally {
    await browser.close();
  }
}

async function checkRendererFailure(url, disabled) {
  const browser = await chromium.launch({
    executablePath: process.env.CHROMIUM_PATH,
    args: disabled ? ['--disable-webgl'] : webglArgs,
  });
  try {
    const page = await browser.newPage();
    await page.goto(url);
    if (disabled) {
      await page.getByText('Termigate TD needs WebGL 2.', { exact: false }).waitFor();
    } else {
      await page.locator('#status').waitFor({ state: 'hidden' });
      assert.equal(await page.locator('.xterm-accessibility-tree').count(), 0);
      assert.equal(await page.locator('#save-warning').isHidden(), true);
      const lost = await page.locator('.xterm-screen > canvas').evaluateAll(canvases => {
        const gl = canvases.map(canvas => canvas.getContext('webgl2')).find(Boolean);
        const extension = gl?.getExtension('WEBGL_lose_context');
        extension?.loseContext();
        return Boolean(extension);
      });
      assert(lost, 'expected a context that can be lost');
      await page.getByText('Termigate TD lost its WebGL context.', { exact: false }).waitFor();
    }
    assert.equal(await page.locator('#terminal > *').count(), 0);
  } finally {
    await browser.close();
  }
}

async function checkBenchmark(url) {
  const browser = await chromium.launch({
    executablePath: process.env.CHROMIUM_PATH,
    args: webglArgs,
  });
  try {
    const page = await browser.newPage({ viewport: { width: 800, height: 560 } });
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    page.on('requestfailed', req => errors.push(req.url()));
    await page.goto(url + '?mode=benchmark&test-text=1');
    const tree = page.locator('.xterm-accessibility-tree');
    const row = label => tree.locator('> div').filter({ hasText: label }).first();
    async function waitFor(label, timeout = 30000) {
      try {
        await row(label).waitFor({ state: 'attached', timeout });
      } catch (cause) {
        throw new Error('Missing ' + label + '\n' +
          (await tree.locator('> div').allTextContents()).join('\n'), { cause });
      }
    }
    async function clickLabel(label) {
      await waitFor(label);
      const point = await row(label).evaluate((el, label) => {
        const range = document.createRange();
        const start = el.textContent.indexOf(label);
        range.setStart(el.firstChild, start);
        range.setEnd(el.firstChild, start + label.length);
        const rect = range.getBoundingClientRect();
        return [rect.x + rect.width / 2, rect.y + rect.height / 2];
      }, label);
      await page.mouse.click(...point);
    }
    // The benchmark menu opens directly; SymbolWaveBench is the default preset
    // and 20 seconds is the shortest selectable run.
    await waitFor('Start Benchmark');
    assert((await tree.textContent()).includes('20 s'), 'expected the default 20 s duration');
    await clickLabel('Start Benchmark');
    // The in-terminal report replaces the old HTML dialog.
    await waitFor('BENCHMARK RESULTS');
    const report = await tree.textContent();
    for (const needle of ['TERMIGATE TD', 'SymbolWaveBench', 'AVG FPS', '[D]', '[Esc]']) {
      assert(report.includes(needle), 'report is missing ' + needle + '\n' + report);
    }
    const pending = page.waitForEvent('download');
    await page.keyboard.press('d');
    const file = await pending;
    assert.match(file.suggestedFilename(),
      /^termigate-td-benchmark-v.+-symbolwavebench-\d+\.txt$/);
    const text = await readFile(await file.path(), 'utf8');
    for (const needle of [
      'TERMIGATE TD | BENCHMARK REPORT', 'Workload: SymbolWaveBench',
      'Measurement window: 20 s', 'Platform: browser (WebAssembly)',
    ]) {
      assert(text.includes(needle), 'downloaded report is missing ' + needle);
    }
    await page.keyboard.press('Escape');
    await waitFor('Start Benchmark');
    assert.deepEqual(errors, []);
  } finally {
    await browser.close();
  }
}

try {
  const archive = process.argv[2]
    ? resolve(process.argv[2])
    : fileURLToPath(new URL('../target/dist/Termigate-TD-web.zip', import.meta.url));
  execFileSync('unzip', ['-q', archive, '-d', root]);
  await new Promise((done, fail) => server.once('error', fail).listen(0, '127.0.0.1', done));
  const url = 'http://127.0.0.1:' + server.address().port + prefix;
  await exercise(url, false);
  await exercise(url, true);
  await checkBenchmark(url);
  await checkRendererFailure(url, false);
  await checkRendererFailure(url, true);
  console.log('Browser archive passed campaign, Endless, benchmark, and WebGL failure smoke tests.');
} finally {
  await new Promise(done => {
    server.close(done);
    server.closeAllConnections();
  });
  await rm(root, { recursive: true, force: true });
}
