// Reads cargo's JSON messages on stdin and prints the .wasm files built from
// the packages whose manifests are given as arguments. The programs that measure,
// in scripts/measure, are left out: one for another platform is empty here, and
// wasm-bindgen refuses a module into which it has put nothing.
const manifests = process.argv.slice(2);
const lines = require('node:fs').readFileSync(0, 'utf8').split('\n');

for (const line of lines.filter(Boolean)) {
  const message = JSON.parse(line);
  if (message.reason !== 'compiler-artifact' || !manifests.includes(message.manifest_path)) continue;
  if (message.target.src_path.includes('/scripts/measure/')) continue;
  for (const file of message.filenames) {
    if (file.endsWith('.wasm')) console.log(file);
  }
}
