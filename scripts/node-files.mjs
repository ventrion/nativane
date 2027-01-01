// node-files.mjs <directory>: gets the headers of the version of Node that runs this, as
// headers.tar.gz, and on Windows its import library, as node.lib, and compares them with the
// checksums of that version.

import { createHash } from "node:crypto";
import { writeFile } from "node:fs/promises";
import { basename, dirname, join } from "node:path/posix";

const [, , directory] = process.argv;
const { headersUrl, libUrl } = process.release;

const get = async (url) => {
  const answer = await fetch(url);
  if (!answer.ok) throw new Error(`${url}: ${answer.status}`);
  return Buffer.from(await answer.arrayBuffer());
};

const base = dirname(headersUrl);
const sums = (await get(`${base}/SHASUMS256.txt`)).toString("utf8");
const files = [[headersUrl, "headers.tar.gz"]];
// Only a Node for Windows says where one is.
if (libUrl) files.push([libUrl, "node.lib"]);
for (const [url, name] of files) {
  const file = await get(url);
  const sum = createHash("sha256").update(file).digest("hex");
  // Such as "win-x64/node.lib" or "node-v24.0.0-headers.tar.gz".
  const path = url.slice(base.length + 1);
  if (!sums.split("\n").includes(`${sum}  ${path}`)) throw new Error(`${path} has another checksum`);
  await writeFile(join(directory, name), file);
  console.log(`got ${basename(url)}`);
}
