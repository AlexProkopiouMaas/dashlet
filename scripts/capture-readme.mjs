// Render the production UI with sample IPC data, never the user's live panel.
// Build dashlet/ first. Install Playwright separately and set
// DASHLET_PLAYWRIGHT_MODULE to its index.mjs if it isn't on the module path.
import { mkdir, readFile } from 'node:fs/promises';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const root = fileURLToPath(new URL('../', import.meta.url));
const build = path.join(root, 'dashlet', 'build');
const output = path.join(root, 'docs', 'images');
const { chromium } = process.env.DASHLET_PLAYWRIGHT_MODULE
  ? await import(pathToFileURL(process.env.DASHLET_PLAYWRIGHT_MODULE).href)
  : await import('playwright');
const browser = await chromium.launch({ channel: 'msedge', headless: true });
try {
  const page = await browser.newPage({ viewport: { width: 800, height: 1200 }, deviceScaleFactor: 2 });
  const errors = [];
  page.on('pageerror', error => errors.push(error.message));
  await page.route('**/*', async route => {
    const url = new URL(route.request().url());
    if (url.origin !== 'https://dashlet-preview.test') return route.abort();
    const asset = path.resolve(build, '.' + (url.pathname === '/' ? '/index.html' : decodeURIComponent(url.pathname)));
    if (!asset.startsWith(build + path.sep)) return route.abort();
    const types = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.json': 'application/json', '.png': 'image/png', '.svg': 'image/svg+xml' };
    try { await route.fulfill({ body: await readFile(asset), contentType: types[path.extname(asset)] || 'application/octet-stream' }); }
    catch { await route.fulfill({ status: 404, body: 'Missing preview asset' }); }
  });
  await page.addInitScript(() => {
    const gib = 1024 ** 3;
    let settings = { version: 2, sections: ['cpu', 'memory', 'drives', 'controls'], hidden: [], drives: [], all_drives: true, tint: '#2491ef', opacity: 100, mode: 'popup', locked: false, position: [0, 0], shortcut: 'Ctrl+Alt+D' };
    const sample = {
      cpu_percent: 12.4,
      cpu_history: Array.from({ length: 60 }, (_, i) => 9 + 4 * Math.sin(i * 0.62) + 23 * Math.exp(-(((i - 27) / 3) ** 2))),
      memory_used: 8.2 * gib, memory_total: 32 * gib,
      drives: [{ name: 'Drive 1', total: 512 * gib, available: 320 * gib }, { name: 'Drive 2', total: 1024 * gib, available: 640 * gib }],
      media: { available: true, title: 'Demo track', artist: 'Sample artist', source: 'Demo player', message: 'Active Windows media session' },
      audio: { available: true, volume: 0.4, muted: false, message: 'Default output' },
      recycle_bin: { available: true, items: 0, bytes: 0, message: '0 items · 0.0 MB' }
    };
    const callbacks = new Map();
    let id = 0;
    window.__TAURI_INTERNALS__ = {
      transformCallback(callback) { callbacks.set(++id, callback); return id; },
      unregisterCallback(callbackId) { callbacks.delete(callbackId); },
      async invoke(command, args = {}) {
        switch (command) {
          case 'load_settings': return JSON.parse(JSON.stringify(settings));
          case 'save_settings': settings = JSON.parse(JSON.stringify(args.settings)); return;
          case 'system_probe': return sample;
          case 'shortcut_status': return null;
          case 'plugin:app|version': return '0.1.0';
          case 'plugin:autostart|is_enabled': return false;
          case 'plugin:event|listen': return ++id;
          case 'plugin:event|unlisten': return;
          case 'get_panel_position': case 'set_panel_position': return [0, 0];
          case 'position_has_connected_monitor': return true;
          case 'fit_panel_height': return 1;
          case 'set_panel_size': case 'set_pin_mode': case 'set_monitor_settings_open': case 'complete_panel_startup': return;
          default: throw new Error('Unexpected preview command: ' + command);
        }
      }
    };
    window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener() {} };
  });
  await page.goto('https://dashlet-preview.test/');
  await page.getByText('Demo track · Sample artist', { exact: true }).waitFor();
  await page.evaluate(() => document.fonts.ready);
  await mkdir(output, { recursive: true });
  async function capture(name) {
    await page.mouse.move(750, 1100);
    await page.waitForTimeout(300);
    if (await page.locator('.error').count()) throw new Error(await page.locator('.error').innerText());
    if (errors.length) throw new Error(errors.join('\n'));
    await page.locator('main').screenshot({ path: path.join(output, name), animations: 'disabled', omitBackground: true });
  }
  await capture('dashlet-minimal.png');
  await page.getByRole('button', { name: 'Full', exact: true }).click();
  await page.getByRole('button', { name: 'Minimal', exact: true }).waitFor();
  await capture('dashlet-full.png');
  await page.getByRole('button', { name: 'Settings', exact: true }).click();
  await page.getByText('Dashlet version', { exact: true }).waitFor();
  await capture('dashlet-settings.png');
  console.log('Captured three app-only images with exclusively synthetic data.');
} finally { await browser.close(); }
