// Playwright smoke test for the web UI. No test framework: run with Node.
//
//   cargo run -- users create --admin --username admin      # once
//   cargo run -- --web --insecure-http --port 8080          # in another terminal
//   WEB_URL=http://127.0.0.1:8080 WEB_USER=admin WEB_PASS=... node web/tests/smoke.mjs
//
// Checks sign-in (good and bad), the shell, theme switching, keyboard access, and that the
// layout never scrolls sideways on a phone-sized screen. Needs `playwright` to be installed.
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';

// require() honours NODE_PATH, so a globally installed Playwright is found too.
const { chromium } = createRequire(import.meta.url)('playwright');

const url = process.env.WEB_URL ?? 'http://127.0.0.1:8080';
const user = process.env.WEB_USER ?? 'admin';
const pass = process.env.WEB_PASS;
assert(pass, 'Set WEB_PASS to the password of the account in WEB_USER');

const browser = await chromium.launch();
const page = await (await browser.newContext({ viewport: { width: 1280, height: 800 } })).newPage();
const problems = [];
page.on('pageerror', (e) => problems.push(String(e)));
const step = async (name, fn) => { await fn(); console.log('ok  ', name); };

await step('shows the sign-in form with labelled fields', async () => {
  await page.goto(url);
  await page.waitForSelector('#login-form');
  assert.equal(await page.getByLabel('Username').count(), 1);
  assert.equal(await page.getByLabel('Password').count(), 1);
});

await step('rejects a wrong password with a visible message', async () => {
  await page.fill('#login-user', user);
  await page.fill('#login-pass', 'definitely-wrong');
  await page.click('button[type=submit]');
  await page.waitForFunction(() => document.getElementById('login-error').textContent.length > 0);
});

await step('signs in and lists connections', async () => {
  await page.fill('#login-pass', pass);
  await page.click('button[type=submit]');
  await page.waitForSelector('#server-list');
  assert.equal(await page.textContent('#whoami'), user);
});

await step('theme selector switches palettes and is remembered', async () => {
  const bg = () => page.evaluate(() => getComputedStyle(document.body).backgroundColor);
  await page.selectOption('#theme-select', 'light');
  const light = await bg();
  await page.selectOption('#theme-select', 'dark');
  await page.waitForTimeout(250);
  assert.notEqual(await bg(), light);
  await page.reload();
  await page.waitForSelector('#server-list');
  assert.equal(await page.evaluate(() => document.documentElement.dataset.theme), 'dark');
});

await step('skip link is the first tab stop', async () => {
  await page.keyboard.press('Tab');
  assert.equal(await page.evaluate(() => document.activeElement.className), 'skip-link');
});

await step('no horizontal scrolling on a phone', async () => {
  await page.setViewportSize({ width: 390, height: 800 });
  const overflow = await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth);
  assert(overflow <= 0, `page overflows by ${overflow}px`);
});

await step('admins can open the audit log (skipped for regular users)', async () => {
  await page.setViewportSize({ width: 1280, height: 800 });
  if (!(await page.locator('#admin-nav').isVisible())) return;
  await page.click('[data-testid=nav-audit]');
  await page.waitForSelector('[data-testid=audit-row]');
  assert((await page.locator('[data-testid=audit-row]').count()) > 0);
  await page.click('#nav-connections');
  await page.waitForSelector('#server-list');
});

await step('admins can open users and access (skipped for regular users)', async () => {
  if (!(await page.locator('#admin-nav').isVisible())) return;
  await page.click('[data-testid=nav-users]');
  await page.waitForSelector('[data-testid=user-row]');
  assert((await page.locator('[data-testid=users-table]').count()) === 1);
  await page.click('#nav-connections');
  await page.waitForSelector('#server-list');
});

await step('admins can open query policies (skipped for regular users)', async () => {
  if (!(await page.locator('#admin-nav').isVisible())) return;
  await page.click('[data-testid=nav-policies]');
  await page.waitForSelector('[data-testid=policies-view]');
  await page.click('#nav-connections');
  await page.waitForSelector('#server-list');
});

await step('admins can open the connection form (skipped for regular users)', async () => {
  if (!(await page.locator('#admin-nav').isVisible())) return;
  await page.click('[data-testid=add-connection]');
  await page.waitForSelector('dialog[open] #srv-name');
  await page.keyboard.press('Escape');
  await page.waitForSelector('dialog[open]', { state: 'detached' });
});

await step('signs out', async () => {
  await page.click('#logout-btn');
  await page.waitForSelector('#login-form');
});

await browser.close();
assert.deepEqual(problems, [], `uncaught page errors: ${problems.join('; ')}`);
console.log('web smoke test passed');
