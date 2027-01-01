// The worker of the example with threads in reference.test.ts.

import { parentPort } from "node:worker_threads";

parentPort?.postMessage("Done");
