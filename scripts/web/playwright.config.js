// Run through scripts/check.sh web, which sets the VEYRA_WEB_* variables.
const { defineConfig, devices } = require('@playwright/test');

module.exports = defineConfig({
  testDir: process.env.VEYRA_WEB_TESTS,
  outputDir: process.env.VEYRA_WEB_OUTPUT,
  globalSetup: require.resolve('./serve.js'),
  globalTimeout: 300_000,
  timeout: 30_000,
  expect: { timeout: 5_000 },
  forbidOnly: !!process.env.CI,
  workers: 2,
  reporter: 'line',
  use: { ...devices['Desktop Chrome'], baseURL: process.env.VEYRA_WEB_URL },
});
