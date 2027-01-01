// Every way in which a program with an application ends, each in a process of its own.

import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

interface End {
  lines: string[];
  errors: string;
  code: number | null;
  signal: string | null;
}

/** `act` is called with each line that the program prints. */
function end(how: string, act?: (line: string, kill: (signal: NodeJS.Signals) => void) => void): Promise<End> {
  const program = fileURLToPath(new URL("./ends.ts", import.meta.url));
  const child = spawn(process.execPath, [program, how], { stdio: ["ignore", "pipe", "pipe"] });
  let output = "", errors = "";
  let seen = 0;
  child.stdout.setEncoding("utf8").on("data", (text: string) => {
    output += text;
    const lines = output.split("\n").slice(0, -1);
    for (const line of lines.slice(seen)) act?.(line, (signal) => void child.kill(signal));
    seen = lines.length;
  });
  child.stderr.setEncoding("utf8").on("data", (text: string) => (errors += text));
  return new Promise((done, fail) => {
    const late = setTimeout(() => {
      child.kill("SIGKILL");
      fail(new Error(`"${how}" does not end: ${output} ${errors}`));
    }, 20_000);
    child.on("error", fail).on("close", (code, signal) => {
      clearTimeout(late);
      done({ lines: output.trim().split("\n"), errors, code, signal });
    });
  });
}

const all = { concurrency: 4, timeout: 60_000 };

test("ends", all, async (t) => {
  const check = (how: string, expected: Omit<End, "errors">, errors: RegExp = /^$/): void => {
    void t.test(how, async () => {
      const { errors: told, ...seen } = await end(how);
      assert.deepEqual(seen, expected);
      assert.match(told, errors);
    });
  };
  const over = ["runs", "closed", "over", "exit 0"];
  check("close", { lines: over, code: 0, signal: null });
  check("quit", { lines: over, code: 0, signal: null });
  // Node ends the process there, and nothing of the application runs any more.
  check("exit in a timer", { lines: ["runs", "exit 4"], code: 4, signal: null });
  check("exit in a handler", { lines: ["runs", "exit 4"], code: 4, signal: null });
  check("an exception", { lines: ["runs", "exit 1"], code: 1, signal: null }, /nobody catches this/);
  check("a rejection", { lines: ["runs", "exit 1"], code: 1, signal: null }, /nobody catches this/);
});

const interrupt = (line: string, kill: (signal: NodeJS.Signals) => void): void => {
  if (line === "runs") kill("SIGINT");
};

// Windows cannot send Ctrl-C to one process.
test("Ctrl-C", { ...all, skip: process.platform === "win32" }, async (t) => {
  void t.test("quits, and the program goes on to its end", async () => {
    const seen = await end("interrupted", interrupt);
    assert.deepEqual(seen, { lines: ["runs", "closed", "over", "exit 130"], errors: "", code: 130, signal: null });
  });
  void t.test("is left to an application that listens itself", async () => {
    const seen = await end("interrupted with a listener", interrupt);
    assert.deepEqual(seen.lines, ["runs", "the listener", "closed", "over", "exit 0"]);
  });
  void t.test("ends the process at the second time", async () => {
    const seen = await end("interrupted twice", (line, kill) => {
      if (line === "runs" || line === "closed") kill("SIGINT");
    });
    assert.deepEqual(seen, { lines: ["runs", "closed"], errors: "", code: null, signal: "SIGINT" });
  });
});
