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
//
//   node scripts/release/npm.mts pack-extension <directory> <work> <to>
//     Makes the package of the extension in <directory>, as a file in <to>, with the library for
//     the platform on which this runs. <work> has that in `lib`, and its licences in `licences`.
//
//   node scripts/release/npm.mts join <to> <systems> <file>...
//     Makes of the packages of one extension, each for another platform, the one that is
//     published, with the libraries of all. <systems> names those for which there has to be each
//     library, as in `linux macos windows`, or is empty.
//
//   node scripts/release/npm.mts try-extension <version> <packed> <directory> <package> <project>
//     Has npm install the file <package> of the extension in <directory>, with Nativane in this
//     version from <packed>, and checks the types of its programs, which are there then.

import { execFileSync, spawn, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { once } from "node:events";
import {
  cpSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { createServer } from "node:http";
import type { AddressInfo } from "node:net";
import { tmpdir } from "node:os";
import { basename, dirname, join, resolve } from "node:path";

import { packageFor, PLATFORMS } from "../../bindings/typescript/src/platforms.ts";

const ROOT = join(import.meta.dirname, "../..");
const BINDING = join(ROOT, "bindings/typescript");
const NAME = "nativane";

const own = packageFor(process.platform, process.arch);
if (own === undefined) throw new Error("there is no package for this platform");
const OWN = own;
/** As an extension names the directory of its library, such as `linux-x64`. */
const PLATFORM = OWN.slice("@nativane/".length);

const library = process.platform === "win32"
  ? "nativane_ffi.dll"
  : `libnativane_ffi.${process.platform === "darwin" ? "dylib" : "so"}`;

/** The name that `npm pack` gives a package. */
const packed = (name: string, version: string) =>
  `${name.replace("@", "").replace("/", "-")}-${version}.tgz`;

const json = (value: object) => JSON.stringify(value, undefined, 2) + "\n";

type Manifest = Record<string, unknown> & { name: string; version: string };

/** What the source of a package says of it, for the package itself. */
function manifestIn(directory: string): Manifest {
  const manifest = JSON.parse(readFileSync(join(directory, "package.json"), "utf8"));
  for (const gone of ["private", "scripts", "devDependencies"]) delete manifest[gone];
  return manifest;
}

/** What the file of a package says of it. */
function manifestOf(file: string): Manifest {
  // From within, as `tar` takes the `D:` of a path for a computer.
  const inside = ["-xzOf", basename(file), "package/package.json"];
  return JSON.parse(execFileSync("tar", inside, { cwd: dirname(file), encoding: "utf8" }));
}

/** The files that `exports` names, as they are built: Node strips no types in `node_modules`. */
function builtExports(exports: string | Record<string, string>): object {
  const built = (file: string) => {
    const without = file.replace("./src/", "./dist/").replace(/\.ts$/, "");
    return { types: `${without}.d.ts`, default: `${without}.js` };
  };
  if (typeof exports === "string") return built(exports);
  return Object.fromEntries(Object.entries(exports).map(([name, file]) => [name, built(file)]));
}

/** Node itself with what belongs to it. On Windows `npm` is a script for the shell. */
function npm(...given: string[]): [string, string[]] {
  const beside = dirname(process.execPath);
  const places = [join(beside, "node_modules"), join(beside, "../lib/node_modules")];
  const script = places.map((place) => join(place, "npm/bin/npm-cli.js")).find(existsSync);
  return script === undefined ? ["npm", given] : [process.execPath, [script, ...given]];
}

/** Makes the file of the package in a directory. */
function packDirectory(directory: string, to: string): void {
  const [program, given] = npm("pack", "--silent", "--pack-destination", to);
  execFileSync(program, given, { cwd: directory, stdio: "inherit" });
}

const tsc = (...given: string[]): [string, string[]] => [
  process.execPath,
  [join(BINDING, "node_modules/typescript/bin/tsc"), ...given],
];

function pack(version: string, from: string, to: string): void {
  const work = join(to, "npm-packages");
  rmSync(work, { recursive: true, force: true });
  const shared = manifestIn(BINDING);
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
    description: `The library of Nativane for ${PLATFORM}`,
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
    exports: builtExports(shared["exports"] as Record<string, string>),
    // In this version alone: the addon belongs to these files.
    optionalDependencies: Object.fromEntries(Object.keys(PLATFORMS).map((one) => [one, version])),
  }, readFileSync(join(BINDING, "README.md"), "utf8"));
  const compile = tsc("-p", join(BINDING, "tsconfig.package.json"), "--outDir", join(main, "dist"));
  execFileSync(...compile, { stdio: "inherit" });

  for (const directory of [platform, main]) packDirectory(directory, to);
  rmSync(work, { recursive: true });
}

/** The name of a file with a package of an extension for this platform alone. */
const packedHere = (name: string, version: string) =>
  packed(name, version).replace(/\.tgz$/, `-${PLATFORM}.tgz`);

function packExtension(directory: string, from: string, to: string): void {
  const source = join(directory, "typescript");
  const manifest = manifestIn(source);
  const work = join(from, "npm");
  const made = join(work, "package");
  rmSync(work, { recursive: true, force: true });
  mkdirSync(made, { recursive: true });
  writeFileSync(
    join(made, "package.json"),
    json({ ...manifest, exports: builtExports(manifest["exports"] as string) }),
  );
  const readme = [join(source, "README.md"), join(directory, "README.md")].find(existsSync);
  if (readme !== undefined) cpSync(readme, join(made, "README.md"));
  // The licences of what is in a library are beside it, as they differ.
  const libraries = join(made, "lib", PLATFORM);
  // On Windows there is a library for the linker too, which nobody needs here.
  for (const file of readdirSync(join(from, "lib")).filter((name) => !name.endsWith(".lib"))) {
    cpSync(join(from, "lib", file), join(libraries, file));
  }
  for (const file of readdirSync(join(from, "licences"))) {
    cpSync(join(from, "licences", file), join(file.startsWith("LICENSE") ? made : libraries, file));
  }

  // The types of Nativane as its package has them: files of TypeScript would be built as well.
  const types = join(work, "nativane");
  const binding = join(BINDING, "tsconfig.package.json");
  execFileSync(...tsc("-p", binding, "--emitDeclarationOnly", "--outDir", types), {
    stdio: "inherit",
  });
  const settings = join(work, "tsconfig.json");
  writeFileSync(settings, json({
    extends: binding,
    compilerOptions: {
      rootDir: join(source, "src"),
      outDir: join(made, "dist"),
      types: ["node"],
      typeRoots: [join(BINDING, "node_modules/@types")],
      paths: {
        "nativane": [join(types, "index.d.ts")],
        "nativane/*": [join(types, "*.d.ts")],
        "koffi": [join(BINDING, "node_modules/koffi/index.d.ts")],
      },
    },
    include: [join(source, "src")],
  }));
  execFileSync(...tsc("-p", settings), { stdio: "inherit" });
  const { name, version } = manifest;
  packDirectory(made, work);
  cpSync(join(work, packed(name, version)), join(to, packedHere(name, version)));
  rmSync(work, { recursive: true });
}

/** The systems as an extension names them, and as Node does. */
const SYSTEMS: Record<string, string> = { linux: "linux", macos: "darwin", windows: "win32" };

function joinPackages(to: string, systems: string, files: string[]): void {
  const work = mkdtempSync(join(tmpdir(), "nativane-join-"));
  const all = files.map((file, at) => {
    const directory = join(work, String(at));
    mkdirSync(directory);
    cpSync(file, join(directory, "packed.tgz"));
    execFileSync("tar", ["-xzf", "packed.tgz"], { cwd: directory });
    return join(directory, "package");
  });
  const [first, ...others] = all;
  if (first === undefined) throw new Error("there is no package to join");
  const manifest = readFileSync(join(first, "package.json"), "utf8");
  for (const other of others) {
    if (readFileSync(join(other, "package.json"), "utf8") !== manifest) {
      throw new Error("the packages are not of one extension in one version");
    }
    for (const platform of readdirSync(join(other, "lib"))) {
      const into = join(first, "lib", platform);
      if (existsSync(into)) throw new Error(`two of the packages are for ${platform}`);
      cpSync(join(other, "lib", platform), into, { recursive: true });
    }
  }
  const { name, version } = JSON.parse(manifest);
  const there = readdirSync(join(first, "lib")).sort();
  const wanted = systems.split(" ").filter((system) => system !== "").flatMap((system) =>
    Object.keys(PLATFORMS).filter((platform) => PLATFORMS[platform]?.os === SYSTEMS[system])
  );
  // What is published cannot be replaced.
  const missing = wanted.map((platform) => platform.slice("@nativane/".length))
    .filter((platform) => !there.includes(platform));
  if (missing.length > 0) throw new Error(`${name} has no library for ${missing.join(", ")}`);
  mkdirSync(to, { recursive: true });
  packDirectory(first, to);
  rmSync(work, { recursive: true });
  console.log(`${packed(name, version)} has the libraries for ${there.join(", ")}`);
}

/** The registry of npm, for what is not ours. */
const REGISTRY = "https://registry.npmjs.org";

/**
 * A registry with the packages in these files. It also knows those of Nativane for other
 * platforms, but has no file of them, as npm must not want one. `fetched` gets the names of the
 * files that it has sent. What it does not know is not there, or with `others` in the registry
 * of npm.
 */
function registry(version: string, given: string[], fetched: string[], others: boolean) {
  const packages = new Map(given.map((file) => [manifestOf(file).name, file]));
  const files = new Map(given.map((file) => [basename(file), file]));
  return createServer((request, response) => {
    const path = decodeURIComponent(new URL(request.url ?? "", "http://here").pathname).slice(1);
    const file = files.get(path);
    const ours = packages.get(path);
    if (file !== undefined) {
      fetched.push(path);
      response.end(readFileSync(file));
    } else if (ours !== undefined || path in PLATFORMS) {
      let manifest: Manifest = { ...PLATFORMS[path], os: [PLATFORMS[path]?.os], name: path, version };
      let integrity = "sha512-none";
      if (ours !== undefined) {
        manifest = manifestOf(ours);
        const sum = createHash("sha512").update(readFileSync(ours));
        integrity = `sha512-${sum.digest("base64")}`;
      }
      const name = ours === undefined ? packed(path, version) : basename(ours);
      const dist = { tarball: `http://${request.headers.host}/${name}`, integrity };
      const versions = { [manifest.version]: { ...manifest, dist } };
      response.setHeader("content-type", "application/json");
      response.end(json({ name: path, "dist-tags": { latest: manifest.version }, versions }));
    } else if (others) {
      response.writeHead(302, { location: REGISTRY + request.url }).end();
    } else {
      response.writeHead(404).end();
    }
  });
}

/** The files of Nativane that this platform needs. */
const ofNativane = (version: string, from: string) =>
  [NAME, OWN].map((name) => join(from, packed(name, version)));

/** Makes the directory of a project, and has npm install the packages in these files there. */
async function install(
  version: string,
  files: string[],
  project: string,
  others = false,
): Promise<void> {
  rmSync(project, { recursive: true, force: true });
  mkdirSync(project, { recursive: true });
  const described = { name: "project", private: true, type: "module" };
  writeFileSync(join(project, "package.json"), json(described));
  const fetched: string[] = [];
  const server = registry(version, files, fetched, others).listen(0, "localhost");
  await once(server, "listening");
  const { port } = server.address() as AddressInfo;
  // Without the settings of the user, and without what was fetched before.
  const settings = join(project, "no-settings");
  writeFileSync(settings, "");
  // Not that for a platform: the others bring it.
  const wanted = files.map(manifestOf).filter(({ name }) => !(name in PLATFORMS));
  const [program, given] = npm(
    "install",
    "--no-audit",
    "--no-fund",
    // None of the packages needs its script.
    "--ignore-scripts",
    `--registry=http://localhost:${port}`,
    `--userconfig=${settings}`,
    `--cache=${join(project, ".cache")}`,
    ...wanted.map(({ name, version }) => `${name}@${version}`),
  );
  const [status] = await once(spawn(program, given, { cwd: project, stdio: "inherit" }), "exit");
  server.close();
  server.closeAllConnections();
  if (status !== 0) throw new Error(`npm install has ended with ${status}`);
  const expected = files.map((file) => basename(file));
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

/** The types, for a project without our settings. */
function checkTypes(project: string, files: string[], ...more: string[]): void {
  const settings = ["--noEmit", "--strict", "--target", "es2024", "--module", "nodenext"];
  execFileSync(...tsc(...settings, ...more, ...files), { cwd: project, stdio: "inherit" });
}

async function attemptExtension(
  version: string,
  from: string,
  directory: string,
  file: string,
  project: string,
): Promise<void> {
  // koffi comes from the registry of npm, as for everybody.
  await install(version, [...ofNativane(version, from), file], project, true);
  const examples = join(directory, "typescript/examples");
  cpSync(examples, project, { recursive: true });
  const types = join(BINDING, "node_modules/@types");
  checkTypes(project, readdirSync(examples), "--types", "node", "--typeRoots", types);
}

async function attempt(version: string, from: string, project: string): Promise<void> {
  await install(version, ofNativane(version, from), project);
  checkDependencies(project);
  cpSync(join(BINDING, "examples"), project, { recursive: true });
  // Without the types of Node.
  checkTypes(project, ["counter.ts", "form.ts", "tasks.ts"], "--types", "");

  // An error names the line of the program, and none of the package. Without a variable that
  // leads to another addon than that of the package.
  writeFileSync(join(project, "wrong.ts"), WRONG);
  const { NATIVANE_ADDON: _, ...env } = process.env;
  const ended = spawnSync(process.execPath, ["wrong.ts"], { cwd: project, env, encoding: "utf8" });
  if (ended.status !== 1 || !/Column\.gap: .*\(wrong\.ts:4\)/.test(ended.stderr)) {
    throw new Error(`a wrong program has ended with ${ended.status}:\n${ended.stderr}`);
  }
}

const [, , command = "", ...words] = process.argv;
// A version is no path, nor are the names of systems.
const given = words.map((word, at) =>
  /^\d+\.\d+\.\d+$/.test(word) || (command === "join" && at === 1) ? word : resolve(word)
);
const [one = "", two = "", three = "", four = "", five = ""] = given;
const COMMANDS: Record<string, [words: number, () => void | Promise<void>]> = {
  "pack": [3, () => pack(one, two, three)],
  "try": [3, () => attempt(one, two, three)],
  "pack-extension": [3, () => packExtension(one, two, three)],
  "join": [Math.max(given.length, 3), () => joinPackages(one, two, given.slice(2))],
  "try-extension": [5, () => attemptExtension(one, two, three, four, five)],
};
const [count, run] = COMMANDS[command] ?? [-1];
if (run === undefined || given.length !== count) {
  console.error("usage: npm.mts <command> <word>..., see the top of the file");
  process.exitCode = 2;
} else {
  await run();
}
