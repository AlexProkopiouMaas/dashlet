// Real installed WebView2 + native IPC. No mocked app data or startup commands.
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { writeFile } from 'node:fs/promises';
import path from 'node:path';

const hosted = process.env.GITHUB_ACTIONS === 'true' && process.env.RUNNER_ENVIRONMENT === 'github-hosted';
let localVm = false;
if (process.env.DASHLET_DISPOSABLE_VBOX_UUID && process.platform === 'win32') {
  const identity = spawnSync('powershell.exe', ['-NoProfile', '-Command',
    '@{model=(Get-CimInstance Win32_ComputerSystem).Model; uuid=(Get-CimInstance Win32_ComputerSystemProduct).UUID} | ConvertTo-Json -Compress'],
    { encoding: 'utf8' });
  assert.equal(identity.status, 0, identity.stderr);
  const hardware = JSON.parse(identity.stdout);
  localVm = hardware.model === 'VirtualBox' && process.env.COMPUTERNAME === (process.env.DASHLET_DISPOSABLE_VBOX_COMPUTER ?? 'DASHLET-TEST') &&
    hardware.uuid.toLowerCase() === process.env.DASHLET_DISPOSABLE_VBOX_UUID.toLowerCase();
}
if ((!hosted && !localVm) || process.env.DASHLET_ISOLATED_INSTALLER_TEST !== '1' || process.platform !== 'win32') {
  throw new Error('Only run on a disposable GitHub-hosted Windows runner or identity-verified VirtualBox guest');
}
const { chromium, expect } = await import('@playwright/test');
const reportDirectory = process.env.DASHLET_REPORT_DIRECTORY;
assert.ok(reportDirectory && process.env.DASHLET_INSTALLED_EXE && process.env.DASHLET_EXPECTED_VERSION);
const browser = await chromium.connectOverCDP('http://127.0.0.1:9222', { timeout: 30_000 });
const report = { status: 'running', nativeIpc: true };
let page;
try {
  await expect.poll(() => browser.contexts().flatMap(context => context.pages()).length,
    { timeout: 30_000 }).toBeGreaterThan(0);
  page = browser.contexts().flatMap(context => context.pages())[0];
  page.setDefaultTimeout(15_000);
  await expect(page.getByRole('button', { name: 'Full', exact: true })).toBeVisible();
  await expect(page.locator('.cpu strong')).toHaveText(/\d+\.\d+%/);
  const readSettings = () => page.evaluate(() => window.__TAURI_INTERNALS__.invoke('load_settings'));
  const defaults = await readSettings();
  // Native positioning may persist the initial tray location before this read.
  // That timing must not make correct first-run defaults look like seeded data.
  assert.ok(defaults.position === null || (Array.isArray(defaults.position) &&
    defaults.position.length === 2 && defaults.position.every(Number.isSafeInteger)));
  assert.deepEqual({ ...defaults, position: null }, {
    version: 3, sections: ['cpu', 'memory', 'drives', 'controls'], hidden: [],
    drives: [], all_drives: true, tint: '#2491ef', opacity: 95,
    mode: 'popup', locked: false, position: null, shortcut: 'Ctrl+Alt+D', output_device: null, show_on_hover: true
  });
  report.firstRunDefaults = defaults;
  await page.locator('main').screenshot({ path: path.join(reportDirectory, 'first-run-minimal.png') });
  await page.getByRole('button', { name: 'Settings', exact: true }).click();
  await expect(page.getByText('v' + process.env.DASHLET_EXPECTED_VERSION, { exact: true })).toBeVisible();
  const startup = page.getByLabel('Start Dashlet when I sign in', { exact: true });
  await expect(startup).toBeEnabled();
  await expect(startup).not.toBeChecked();
  function startupRegistration(hive = 'HKCU') {
    const query = spawnSync('reg.exe', ['query', hive + '\\Software\\Microsoft\\Windows\\CurrentVersion\\Run', '/v', 'Dashlet', '/reg:64'], { encoding: 'utf8' });
    if (query.status === 1) return null;
    assert.equal(query.status, 0, query.stderr);
    return query.stdout;
  }
  const machineStartupBefore = startupRegistration('HKLM');
  report.machineStartupBefore = machineStartupBefore;
  assert.equal(startupRegistration(), null);
  await startup.check();
  await expect(startup).toBeEnabled();
  await expect.poll(() => startupRegistration() ?? '').toContain(process.env.DASHLET_INSTALLED_EXE);
  report.currentUserStartupAfterEnable = startupRegistration();
  report.machineStartupAfterEnable = startupRegistration('HKLM');
  assert.equal(report.machineStartupAfterEnable, machineStartupBefore);
  assert.ok(startupRegistration().includes('--autostart'));
  report.startupEnabledViaUi = true;
  await startup.uncheck();
  await expect(startup).toBeEnabled();
  await expect.poll(startupRegistration).toBeNull();
  assert.equal(startupRegistration('HKLM'), machineStartupBefore);
  report.startupDisabledViaUi = true;
  // Force a real saved preference, then verify it survives restart/uninstall in PS.
  await page.getByLabel('Lock position', { exact: true }).check();
  await expect.poll(async () => (await readSettings()).locked).toBe(true);
  await expect(page.locator('.error')).toHaveCount(0);
  await page.locator('main').screenshot({ path: path.join(reportDirectory, 'installed-settings.png') });
  await page.getByRole('button', { name: 'Done', exact: true }).click();
  await page.getByRole('button', { name: 'Full', exact: true }).click();
  await expect(page.getByRole('button', { name: 'Minimal', exact: true })).toBeVisible();
  await expect(page.locator('.error')).toHaveCount(0);
  report.status = 'passed';
} catch (error) {
  report.status = 'failed';
  report.error = String(error);
  if (page) await page.screenshot({ path: path.join(reportDirectory, 'ui-failure.png') }).catch(() => {});
  throw error;
} finally {
  await writeFile(path.join(reportDirectory, 'ui.json'), JSON.stringify(report, null, 2));
  await browser.close();
}
