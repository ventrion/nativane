// A worker loads the library of an extension and ends, and the process still has the library
// then, as what it has begun may go on. A program for extension.test.ts, in which nothing else
// loads the library.

import { once } from "node:events";
import { realpathSync } from "node:fs";
import process from "node:process";
import { isMainThread, Worker } from "node:worker_threads";

import "./packages.ts";

const { library_: library } = await import("../../extension-test/typescript/src/index.ts");

const file = realpathSync(process.env["NATIVANE_EXTENSION_TEST_LIBRARY"]!);

const report = process.report as unknown as {
  excludeNetwork: boolean;
  getReport: () => { sharedObjects: string[] };
};
// Else it asks for the names of the connections.
report.excludeNetwork = true;

/** Whether the process has the library. */
function isLoaded(): boolean {
  const { sharedObjects } = report.getReport();
  return sharedObjects.some((object) => object.toLowerCase() === file.toLowerCase());
}

if (isMainThread) {
  console.log(isLoaded());
  await once(new Worker(new URL(import.meta.url)), "exit");
  console.log(isLoaded());
} else {
  console.log(library.function("version", "u32", [])() !== 0);
}
