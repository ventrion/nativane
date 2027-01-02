// Loads the addon, which is written in C (../native) and calls the library. Both are in the
// package for the platform. `NATIVANE_ADDON` is the path of another build of the addon.

import { createRequire } from "node:module";

import type { Functions } from "./generated.ts";
import { packageFor } from "./platforms.ts";

/** What the addon has besides the generated table. */
interface ByHand {
  /** The handle of a new application, or 0. */
  appNew: (id: string) => bigint;
  /**
   * `handler` is told of each error, and whether the call that has failed returns it as well.
   * `ended` runs when the application has ended and the library has released the rest of it.
   * `lost` runs, in a later step, after the library has called something where no JavaScript can
   * run, as koffi gives C another stack.
   */
  appOnError: (
    app: bigint,
    handler: (status: number, isReturned: boolean) => void,
    ended: () => void,
    lost: () => void,
  ) => number;
  /**
   * Calls a function with which the application reacts to something as the library calls its
   * handlers: what it leaves to promises goes on after it, if it is not within another one.
   */
  react: (function_: () => void) => void;
  /**
   * Runs a function once the node is gone, as the library releases what it was given for it.
   * 0 if the library refuses, and the function has run then.
   */
  nodeOnEnd: (node: bigint, ended: () => void) => bigint;
  /** The width and the height that the layout has given the node, or nothing if it is gone. */
  nodeComputedSize: (node: bigint) => readonly [width: number, height: number] | undefined;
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
  /**
   * Has a library that is loaded stay until the process ends, whoever closes it. Throws if there
   * is none at this path.
   */
  keepLibrary: (path: string) => void;
  /**
   * Shows the widget with this address in a NativeHost. `undefined` if the library is one without
   * a screen.
   */
  nativeHostSetContent: (host: bigint, widget: bigint) => number | undefined;
  nativeHostRemoveContent: (host: bigint) => number | undefined;
  /** Makes a control of Windows, and returns its address, or 0. `undefined` elsewhere. */
  win32Control: (
    app: bigint,
    className: string,
    text: string,
    style: number,
    width: number,
    height: number,
  ) => bigint | undefined;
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
  testLoop: () => { steps: number; roundsWithin: number; watches: boolean; isStepping: boolean };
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

function load(): unknown {
  const require = createRequire(import.meta.url);
  const addon = process.env["NATIVANE_ADDON"];
  if (addon) return require(addon);
  const name = packageFor(process.platform, process.arch);
  if (name === undefined) {
    throw new Error(`Nativane has no library for ${process.platform} on ${process.arch}`);
  }
  try {
    return require(name);
  } catch (error) {
    const isMissing = error instanceof Error && "code" in error && error.code === "MODULE_NOT_FOUND";
    if (!isMissing) throw error;
    // npm leaves it out with `--omit=optional`, or if the packages were installed on another
    // platform and copied here.
    throw new Error(
      `the package ${name} is missing, which has the library for this platform: run \`npm install\` here, without leaving out optional packages`,
      { cause: error },
    );
  }
}

export const native = load() as Functions & ByHand;
