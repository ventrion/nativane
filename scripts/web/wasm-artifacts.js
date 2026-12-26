// Reads cargo's JSON messages on stdin and prints the .wasm files built from
// the package whose manifest is given as the argument.
const manifest = process.argv[2];
const lines = require('node:fs').readFileSync(0, 'utf8').split('\n');

for (const line of lines.filter(Boolean)) {
  const message = JSON.parse(line);
  if (message.reason !== 'compiler-artifact' || message.manifest_path !== manifest) continue;
  for (const file of message.filenames) {
    if (file.endsWith('.wasm')) console.log(file);
  }
}
