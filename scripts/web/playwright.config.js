// Run through scripts/check.sh web, which sets the NATIVANE_WEB_* variables.
const { defineConfig, devices } = require('@playwright/test');

module.exports = defineConfig({
  testDir: process.env.NATIVANE_WEB_TESTS,
  outputDir: process.env.NATIVANE_WEB_OUTPUT,
  globalSetup: require.resolve('./serve.js'),
  globalTimeout: 300_000,
  timeout: 30_000,
  expect: { timeout: 5_000 },
  // A forgotten test.only would pass without running the other tests.
  forbidOnly: true,
  workers: 2,
  reporter: [['line'], ['json', { outputFile: process.env.NATIVANE_WEB_REPORT }]],
  use: { ...devices['Desktop Chrome'], baseURL: process.env.NATIVANE_WEB_URL },
});
