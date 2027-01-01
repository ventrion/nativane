// The program in TypeScript of the suite for bindings. The comment in
// `crates/nativane-conformance/src/bin/nativane-binding/main.rs` says what it does.
//
//     node bindings/typescript/conformance/main.ts <scenario>
//
// The binding has no function for a widget of the platform yet, so there is no scenario
// `content`.

import process from "node:process";

import { run, type Ui } from "nativane";

import { every } from "./every.ts";
import { errors, failingHandler, laterErrors, noWindow } from "./failures.ts";
import { flood, post } from "./outside.ts";
import * as scenarios from "./scenarios.ts";

const ID = "dev.nativane.Binding";

const interfaces = new Map<string, (ui: Ui) => void>([
  ["every", every],
  ["signals", scenarios.signals],
  ["children", scenarios.children],
  ["records", scenarios.records],
  ["list", scenarios.list],
  ["windows", scenarios.windows],
  ["scrolling", scenarios.scrolling],
  ["context_menu", scenarios.contextMenu],
  ["clipboard", scenarios.clipboard],
  ["quit", scenarios.quit],
  ["errors", errors],
  ["no_window", noWindow],
  ["post", post],
  ["flood", flood],
]);

// Those that set the handler for errors, too.
const applications = new Map<string, (id: string) => Promise<void>>([
  ["later_errors", laterErrors],
  ["failing_handler", failingHandler],
]);

const scenario = process.argv.at(-1) ?? "";
const application = applications.get(scenario);
const build = interfaces.get(scenario);
if (application !== undefined) await application(ID);
else if (build !== undefined) await run(ID, build);
else throw new Error(`there is no scenario ${JSON.stringify(scenario)}`);
