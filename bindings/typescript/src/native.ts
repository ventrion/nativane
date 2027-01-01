// Loads the addon, which is written in C (../native) and calls the library.
// `NATIVANE_ADDON` is the path of another build of it.

import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";

import type { Functions } from "./generated.ts";

/** What the addon has besides the generated table. */
interface ByHand {
  /** The handle of a new application, or 0. */
  appNew: (id: string) => bigint;
  /** What was wrong with the last call that has failed. */
  lastError: () => string;
  /** How many functions of JavaScript the library holds. */
  callbacks: () => number;
}

/** Only in a build for the tests, against a library with the feature `test-support`. */
export interface ForTests {
  testRun: (app: bigint) => number;
  testPost: (app: bigint, task: () => void) => number;
  testQuit: (app: bigint) => number;
  testPerform: (node: bigint, action: string) => number;
  testProperty: (node: bigint, name: string) => string;
}

const path = process.env["NATIVANE_ADDON"] ??
  fileURLToPath(new URL("../build/nativane.node", import.meta.url));

export const native = createRequire(import.meta.url)(path) as Functions & ByHand;
