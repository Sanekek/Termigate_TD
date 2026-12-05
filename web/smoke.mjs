// Exercise the shipped files under a Pages project path, with real browser input.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtemp, readFile, rm } from 'node:fs/promises';
import { createServer } from 'node:http';
import { tmpdir } from 'node:os';
import { extname, join, resolve, sep } from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium } from 'playwright';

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
    await page.addInitScript(key => {
      window.terminalPaints = 0;
      const blit = WebGL2RenderingContext.prototype.blitFramebuffer;
      WebGL2RenderingContext.prototype.blitFramebuffer = function (...args) {
        window.terminalPaints++;
        return Reflect.apply(blit, this, args);
      };
      if (!sessionStorage.fixture) {
        localStorage.setItem(key, 'version=1\ncurrency=245\ncleared=1\n');
        sessionStorage.fixture = 'loaded';
      }
    }, key);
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
    async function accelerateIntro() {
      await page.locator('#status').waitFor({ state: 'hidden' });
      // Key input speeds up the intro. A fixed simulation step can take
      // longer than two wall-clock seconds on a software WebGL backend.
      await press('Space');
    }
    async function openHubMenu() {
      // The accelerated intro finishes within 48 simulation steps.
      // Wait on paints to avoid toggling the menu twice on a slow renderer.
      await page.waitForFunction(() => window.terminalPaints >= 52, null, { timeout: 45000 });
      await press('Escape');
      await wait('KINGDOM MENU');
    }
    await page.goto(url + '?a11y=1');
    await accelerateIntro();
    await wait('KINGDOM HUB');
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
    await page.reload();
    await accelerateIntro();
    await wait('KINGDOM HUB');
    await openHubMenu();
    await clickLabel('Settings');
    await wait(/Unit HP text: off/i);
    await press('Escape');
    await page.setViewportSize({ width: 280, height: 145 });
    await wait('Terminal too small');
    await page.setViewportSize(viewport);
    await wait('KINGDOM HUB');
    if (endless) {
      const cdp = await page.context().newCDPSession(page);
      await cdp.send('Emulation.setDeviceMetricsOverride', {
        ...viewport, deviceScaleFactor: 1.3, mobile: false,
      });
      await page.waitForFunction(() => {
        const canvas = document.querySelector('.termigate-overlay');
        return canvas && devicePixelRatio > 1 &&
          Math.abs(canvas.width / canvas.getBoundingClientRect().width - devicePixelRatio) < 0.01;
      });
      await wait('KINGDOM HUB');
    }
    await press('m');
    await wait('[ Campaign ]');
    if (endless) {
      await clickLabel('[ Endless ]');
      await wait('Twin Bridges');
    }
    await press('Enter');
    await wait('PREPARE');
    await page.mouse.move(380, 300);
    await page.mouse.down({ button: 'right' });
    await page.mouse.move(470, 340, { steps: 4 });
    await page.mouse.up({ button: 'right' });
    await press('e');
    await press('q');
    await wait('Quit the game?');
    await press('y');
    await page.getByRole('button', { name: 'Play again' }).waitFor();
    if (endless) {
      // A first-time player can finish the tutorial even if browser storage is disabled.
      await page.addInitScript(() => {
        Object.defineProperty(window, 'localStorage', { get() { throw new DOMException('Blocked', 'SecurityError'); } });
      });
      await page.reload();
      await accelerateIntro();
      await wait('The courtyard gate');
      await press('Escape');
      await wait('KINGDOM HUB');
      await press('Control+c');
      await page.getByRole('button', { name: 'Play again' }).waitFor();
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

try {
  const archive = process.argv[2]
    ? resolve(process.argv[2])
    : fileURLToPath(new URL('../target/dist/Termigate-TD-web.zip', import.meta.url));
  execFileSync('unzip', ['-q', archive, '-d', root]);
  await new Promise((done, fail) => server.once('error', fail).listen(0, '127.0.0.1', done));
  const url = 'http://127.0.0.1:' + server.address().port + prefix;
  await exercise(url, false);
  await exercise(url, true);
  await checkRendererFailure(url, false);
  await checkRendererFailure(url, true);
  console.log('Browser archive passed campaign, Endless, and WebGL failure smoke tests.');
} finally {
  await new Promise(done => {
    server.close(done);
    server.closeAllConnections();
  });
  await rm(root, { recursive: true, force: true });
}
