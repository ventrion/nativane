// The packages for npm: that of TypeScript, and that with the library and the addon for the
// platform on which this runs.
//
//   node scripts/release/npm.mts pack <version> <library> <to>
//     Makes both, as files in <to>. <library> is the directory with the library and the addon,
//     and with THIRD-PARTY.txt for a release. Needs the packages of bindings/typescript.
//
//   node scripts/release/npm.mts try <version> <packed> <project>
//     Has npm install them in the new directory of a project, as it will from the registry,
//     and looks at what a program gets. Then the examples are there too, to be started.

import { execFileSync, spawn, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { once } from "node:events";
import { cpSync, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import type { ServerResponse } from "node:http";
import type { AddressInfo } from "node:net";
import { dirname, join, resolve } from "node:path";

import { packageFor, PLATFORMS } from "../../bindings/typescript/src/platforms.ts";

const ROOT = join(import.meta.dirname, "../..");
const BINDING = join(ROOT, "bindings/typescript");
const NAME = "nativane";

const own = packageFor(process.platform, process.arch);
if (own === undefined) throw new Error("there is no package for this platform");
const OWN = own;

const library = process.platform === "win32"
  ? "nativane_ffi.dll"
  : `libnativane_ffi.${process.platform === "darwin" ? "dylib" : "so"}`;

/** The name that `npm pack` gives a package. */
const packed = (name: string, version: string) =>
  `${name.replace("@", "").replace("/", "-")}-${version}.tgz`;

const json = (value: object) => JSON.stringify(value, undefined, 2) + "\n";

/** Node itself with what belongs to it. On Windows `npm` is a script for the shell. */
function npm(...given: string[]): [string, string[]] {
  const beside = dirname(process.execPath);
  const places = [join(beside, "node_modules"), join(beside, "../lib/node_modules")];
  const script = places.map((place) => join(place, "npm/bin/npm-cli.js")).find(existsSync);
  return script === undefined ? ["npm", given] : [process.execPath, [script, ...given]];
}

const tsc = (...given: string[]): [string, string[]] => [
  process.execPath,
  [join(BINDING, "node_modules/typescript/bin/tsc"), ...given],
];

function pack(version: string, from: string, to: string): void {
  const work = join(to, "npm-packages");
  rmSync(work, { recursive: true, force: true });
  const shared = JSON.parse(readFileSync(join(BINDING, "package.json"), "utf8"));
  for (const gone of ["private", "scripts", "devDependencies"]) delete shared[gone];
  const make = (name: string, manifest: object, readme: string) => {
    const directory = join(work, name.replace("/", "-"));
    mkdirSync(directory, { recursive: true });
    writeFileSync(join(directory, "package.json"), json({ ...manifest, name, version }));
    writeFileSync(join(directory, "README.md"), readme);
    cpSync(join(ROOT, "LICENSE"), join(directory, "LICENSE"));
    return directory;
  };

  const { description: _, keywords: __, type: ___, exports: ____, ...rest } = shared;
  const { os, cpu, libc } = PLATFORMS[OWN]!;
  const platform = make(OWN, {
    ...rest,
    description: `The library of Nativane for ${OWN.slice("@nativane/".length)}`,
    os: [os],
    cpu,
    ...(libc && { libc }),
    main: "nativane.node",
  }, `# ${OWN}\n\nThe library of [Nativane](https://nativane.dev/) for one platform. The package [nativane](https://www.npmjs.com/package/nativane) brings it along.\n`);
  for (const file of ["nativane.node", library]) cpSync(join(from, file), join(platform, file));
  const licences = "THIRD-PARTY.txt";
  if (existsSync(join(from, licences))) cpSync(join(from, licences), join(platform, licences));

  const main = make(NAME, {
    ...shared,
    exports: Object.fromEntries(
      Object.entries(shared.exports as Record<string, string>).map(([name, file]) => {
        const built = file.replace("./src/", "./dist/").replace(/\.ts$/, "");
        return [name, { types: `${built}.d.ts`, default: `${built}.js` }];
      }),
    ),
    // In this version alone: the addon belongs to these files.
    optionalDependencies: Object.fromEntries(Object.keys(PLATFORMS).map((one) => [one, version])),
  }, readFileSync(join(BINDING, "README.md"), "utf8"));
  const compile = tsc("-p", join(BINDING, "tsconfig.package.json"), "--outDir", join(main, "dist"));
  execFileSync(...compile, { stdio: "inherit" });

  for (const directory of [platform, main]) {
    execFileSync(...npm("pack", "--silent", "--pack-destination", to), {
      cwd: directory,
      stdio: "inherit",
    });
  }
  rmSync(work, { recursive: true });
}

/**
 * A registry with these packages. It also knows those for other platforms, but has no file of
 * them, as npm must not want one. `fetched` gets the names of the files that it has sent.
 */
function registry(version: string, from: string, fetched: string[]) {
  const describe = (response: ServerResponse, name: string, base: string) => {
    const file = packed(name, version);
    let manifest: object = { ...PLATFORMS[name], os: [PLATFORMS[name]?.os], name, version };
    let integrity = "sha512-none";
    if (existsSync(join(from, file))) {
      // From within, as `tar` takes the `D:` of a path for a computer.
      const inside = ["-xzOf", file, "package/package.json"];
      manifest = JSON.parse(execFileSync("tar", inside, { cwd: from, encoding: "utf8" }));
      const sum = createHash("sha512").update(readFileSync(join(from, file)));
      integrity = `sha512-${sum.digest("base64")}`;
    }
    const versions = { [version]: { ...manifest, dist: { tarball: `${base}/${file}`, integrity } } };
    response.setHeader("content-type", "application/json");
    response.end(json({ name, "dist-tags": { latest: version }, versions }));
  };
  const files = new Map([NAME, ...Object.keys(PLATFORMS)].map((name) => [packed(name, version), name]));
  return createServer((request, response) => {
    const base = `http://${request.headers.host}`;
    const path = decodeURIComponent(new URL(request.url ?? "", base).pathname).slice(1);
    if (path === NAME || path in PLATFORMS) {
      describe(response, path, base);
    } else if (files.has(path) && existsSync(join(from, path))) {
      fetched.push(path);
      response.end(readFileSync(join(from, path)));
    } else {
      response.writeHead(404).end();
    }
  });
}

async function install(version: string, from: string, project: string): Promise<void> {
  const fetched: string[] = [];
  const server = registry(version, from, fetched).listen(0, "localhost");
  await once(server, "listening");
  const { port } = server.address() as AddressInfo;
  // Without the settings of the user, and without what was fetched before.
  const settings = join(project, "no-settings");
  writeFileSync(settings, "");
  const [program, given] = npm(
    "install",
    "--no-audit",
    "--no-fund",
    `--registry=http://localhost:${port}`,
    `--userconfig=${settings}`,
    `--cache=${join(project, ".cache")}`,
    `${NAME}@${version}`,
  );
  const [status] = await once(spawn(program, given, { cwd: project, stdio: "inherit" }), "exit");
  server.close();
  server.closeAllConnections();
  if (status !== 0) throw new Error(`npm install has ended with ${status}`);
  const expected = [packed(NAME, version), packed(OWN, version)];
  if (fetched.sort().join() !== expected.sort().join()) {
    throw new Error(`npm has fetched ${fetched.join(" ")}, not ${expected.join(" ")}`);
  }
}

const WRONG = `import { run } from "nativane";

await run("org.example.Wrong", (ui) => {
  ui.window().title("Wrong").child(ui.column().gap(-1));
});
`;

/**
 * The package `nativane` has no dependency but its own packages for the platforms, which are
 * optional. What one extension needs, as koffi, is in the package of that extension.
 */
function checkDependencies(project: string): void {
  const lock = JSON.parse(readFileSync(join(project, "package-lock.json"), "utf8"));
  const installed = Object.keys(lock.packages).filter((path) => path !== "");
  const manifest = lock.packages[`node_modules/${NAME}`];
  const others = [
    ...installed.filter((path) => !/^node_modules\/(nativane|@nativane\/[^/]+)$/.test(path)),
    ...Object.keys({ ...manifest.dependencies, ...manifest.peerDependencies }),
    ...Object.keys(manifest.optionalDependencies ?? {})
      .filter((name) => !name.startsWith(`@${NAME}/`)),
  ];
  if (others.length > 0) {
    throw new Error(`the package ${NAME} brings ${others.join(", ")} with it`);
  }
}

async function attempt(version: string, from: string, project: string): Promise<void> {
  rmSync(project, { recursive: true, force: true });
  mkdirSync(project, { recursive: true });
  writeFileSync(
    join(project, "package.json"),
    json({ name: "project", private: true, type: "module" }),
  );
  await install(version, from, project);
  checkDependencies(project);
  cpSync(join(BINDING, "examples"), project, { recursive: true });

  // The types, for a project without our settings and without the types of Node.
  const settings = ["--noEmit", "--strict", "--target", "es2024", "--module", "nodenext"];
  const check = tsc(...settings, "--types", "", "counter.ts", "form.ts", "tasks.ts");
  execFileSync(...check, { cwd: project, stdio: "inherit" });

  // An error names the line of the program, and none of the package. Without a variable that
  // leads to another addon than that of the package.
  writeFileSync(join(project, "wrong.ts"), WRONG);
  const { NATIVANE_ADDON: _, ...env } = process.env;
  const ended = spawnSync(process.execPath, ["wrong.ts"], { cwd: project, env, encoding: "utf8" });
  if (ended.status !== 1 || !/Column\.gap: .*\(wrong\.ts:4\)/.test(ended.stderr)) {
    throw new Error(`a wrong program has ended with ${ended.status}:\n${ended.stderr}`);
  }
}

const [, , command, ...given] = process.argv;
const [version, from, to] = given;
if (version === undefined || from === undefined || to === undefined || given.length > 3) {
  console.error("usage: npm.mts pack|try <version> <from> <to>, see the top of the file");
  process.exitCode = 2;
} else if (command === "pack") {
  pack(version, resolve(from), resolve(to));
} else {
  await attempt(version, resolve(from), resolve(to));
}
