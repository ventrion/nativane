// The same where the addon cannot know what Node waits for, as with a libuv of Windows that
// has another structure.

import { nestedTests } from "./nested.ts";
import { acts } from "./running.ts";

acts.testBlind();
nestedTests(true);
