// Loads the addon, which is written in C (../native) and calls the library.
// `NATIVANE_ADDON` is the path of another build of it.

import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";

import type { Functions } from "./generated.ts";

/** What the addon has besides the generated table. */
interface ByHand {
  /** The handle of a new application, or 0. */
  appNew: (id: string) => bigint;
  /**
   * `handler` is told of each error, and whether the call that has failed returns it as well.
   * `ended` runs when the application has ended and the library has released the rest of it.
   */
  appOnError: (
    app: bigint,
    handler: (status: number, isReturned: boolean) => void,
    ended: () => void,
  ) => number;
  /**
   * Calls a function with which the application reacts to something as the library calls its
   * handlers: what it leaves to promises goes on after it, if it is not within another one.
   */
  react: (function_: () => void) => void;
  /** What was wrong with the last call that has failed. */
  lastError: () => string;
  /** The status of it. */
  lastStatus: () => number;
  /** Its name in the library. */
  lastFunction: () => string;
  /**
   * Runs an application on the loop of Node. `ended` is called once: with 0, or with the status
   * and the message of its error.
   */
  loopRun: (app: bigint, ended: (status: number, message: string) => void) => void;
  /** How many functions of JavaScript the library holds. */
  callbacks: () => number;
}

/** Only in a build for the tests, against a library with the feature `test-support`. */
export interface ForTests {
  /** One step, which waits for nothing: 1 if the application goes on, 0 if it has ended. */
  testStep: (app: bigint) => number;
  /** The whole run, in which no promise goes on. */
  testRun: (app: bigint) => number;
  /**
   * How many steps have run, how often Node has worked within one, and whether the addon knows
   * what Node waits for.
   */
  testLoop: () => { steps: number; roundsWithin: number; watches: boolean };
  /** Has this thread do without that, if it has not run an application yet. */
  testBlind: () => void;
  /** Has the platform run a loop of its own soon, for so many ms. False if there is none. */
  testNested: (ms: number) => boolean;
  /** Whether that loop is under way. */
  testIsNested: () => boolean;
  /** Ends it. */
  testEndNested: () => void;
  /** Presses Ctrl-C in the console of this process. Only on Windows. */
  testCtrlC: () => void;
  /** Destroys an application when Node takes down the environment of this addon. */
  testDestroyAtEnd: (app: bigint) => void;
  /** Whether from now on no text fits into a string. */
  testNoRoom: (isSo: boolean) => void;
  testPerform: (node: bigint, action: string) => number;
  testProperty: (node: bigint, name: string) => string;
  testDescribe: (node: bigint) => string;
  testRows: (table: bigint) => string;
  testParts: (host: bigint) => string;
  testChild: (node: bigint, index: number) => bigint;
  /** The platform refuses the clipboard from then on if `refusal` is not empty. */
  testSetClipboard: (app: bigint, text: string, refusal: string) => number;
  testClipboard: (app: bigint) => string;
}

const path = process.env["NATIVANE_ADDON"] ??
  fileURLToPath(new URL("../build/nativane.node", import.meta.url));

export const native = createRequire(import.meta.url)(path) as Functions & ByHand;
