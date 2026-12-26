// Reads cargo's JSON messages on stdin and prints the .wasm files built from
// the packages whose manifests are given as arguments.
const manifests = process.argv.slice(2);
const lines = require('node:fs').readFileSync(0, 'utf8').split('\n');

for (const line of lines.filter(Boolean)) {
  const message = JSON.parse(line);
  if (message.reason !== 'compiler-artifact' || !manifests.includes(message.manifest_path)) continue;
  for (const file of message.filenames) {
    if (file.endsWith('.wasm')) console.log(file);
  }
}
