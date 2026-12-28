import { defineConfig } from "@playwright/test";

// Real-GPU WebGPU on the installed Microsoft Edge. CI runners have no Edge with a hardware GPU, so
// this config is run by hand (`bun run test:edge-webgpu`) and never by the default projects.
const port = Number.parseInt(process.env.CHARTS_TEST_PORT ?? "4174", 10);

export default defineConfig({
  testDir: "./tests_edge",
  timeout: 30_000,
  expect: { timeout: 5_000 },
  retries: 0,
  fullyParallel: false,
  workers: 1,
  reporter: [["list"]],
  outputDir: "test-results/edge",
  use: {
    baseURL: `http://127.0.0.1:${port}`,
    viewport: { width: 1280, height: 720 },
    deviceScaleFactor: 1.5,
    colorScheme: "light",
    screenshot: "only-on-failure",
    trace: "retain-on-failure",
  },
  projects: [
    {
      name: "msedge-webgpu",
      use: {
        channel: "msedge",
        headless: false,
        launchOptions: { args: ["--enable-unsafe-webgpu", "--enable-gpu", "--use-angle=d3d11"] },
      },
    },
  ],
  webServer: {
    command: "bun test_server.mjs",
    url: `http://127.0.0.1:${port}`,
    reuseExistingServer: false,
    timeout: 30_000,
  },
});
