"""What scripts/release/extension.sh reads and writes of an extension.

    python3 extension.py describe <directory> <version of Nativane>
    python3 extension.py module <directory> <version> <proxy>

`describe` prints the variables of the shell that follow from the directory, after it has
refused what would make packages that do not fit each other. `module` puts a module of Go
into a directory that serves as a proxy of Go: `GOPROXY=file://...`. The files of the module
are those that a tag of the repository gives to everybody.
"""

import json
import os
import re
import shlex
import subprocess
import sys
import tomllib
import zipfile
from pathlib import Path

GO_NATIVANE = "github.com/ventrion/nativane/bindings/go"
# The systems of which packages are made, as Cargo.toml of an extension may name them.
PLATFORMS = ("linux", "macos", "windows")


def fail(message: str) -> None:
    sys.exit(f"extension: {message}")


def fits(wanted: str, nativane: str) -> bool:
    """Whether a package that wants `wanted` is served by `nativane`: before 1.0 only a
    version of the same minor one, at least this one."""
    of = [int(part) for part in wanted.split(".")]
    have = [int(part) for part in nativane.split(".")]
    return len(of) == 3 and of[:2] == have[:2] and of[2] <= have[2]


def manifest(directory: Path) -> tuple[dict, dict]:
    """The package of Cargo in the directory, and the metadata of its workspace."""
    metadata = json.loads(
        subprocess.run(
            ["cargo", "metadata", "--no-deps", "--format-version", "1",
             "--manifest-path", str(directory / "Cargo.toml")],
            check=True, stdout=subprocess.PIPE, encoding="utf-8",
        ).stdout  # fmt: skip
    )
    here = (directory / "Cargo.toml").resolve()
    for package in metadata["packages"]:
        if Path(package["manifest_path"]).resolve() == here:
            return package, metadata
    fail(f"{here} is no package")


def describe(directory: Path, nativane: str) -> None:
    description = directory / "extension.toml"
    if not description.is_file():
        fail(f"there is no extension.toml in {directory}: run this in the directory of an extension")
    with description.open("rb") as file:
        extension = tomllib.load(file)["extension"]
    package, metadata = manifest(directory)
    name, version = extension["name"], package["version"]
    prefix = name.replace("-", "_")
    if package["name"] != name:
        fail(f"Cargo.toml calls it {package['name']}, and extension.toml {name}")

    python = ""
    project_file = directory / "python" / "pyproject.toml"
    if (directory / "python" / "src").is_dir():
        if not project_file.is_file():
            fail("python/pyproject.toml is not there")
        with project_file.open("rb") as file:
            project = tomllib.load(file)["project"]
        if project["name"] != name or project.get("version") != version:
            fail(f'python/pyproject.toml has to say name = "{name}" and version = "{version}"')
        wanted = [
            match[1]
            for requirement in project.get("dependencies", [])
            if (match := re.fullmatch(r"nativane\s*~=\s*([0-9.]+)", requirement))
        ]
        if len(wanted) != 1 or not fits(wanted[0], nativane):
            fail(f'python/pyproject.toml has to have dependencies = ["nativane~={nativane}"]')
        python = "yes"

    module = extension.get("go", "")
    if module:
        go_mod = directory / "go" / "go.mod"
        if not go_mod.is_file():
            fail("go/go.mod is not there")
        text = go_mod.read_text(encoding="utf-8")
        if not re.search(rf"^module\s+{re.escape(module)}\s*$", text, re.MULTILINE):
            fail(f"go/go.mod has to say module {module}, as extension.toml does")
        # What a `replace` says does not count for those who use the module.
        wanted = re.findall(rf"^(?:require)?\s*{re.escape(GO_NATIVANE)}\s+v(\S+)", text, re.MULTILINE)
        if len(wanted) != 1 or not fits(wanted[0], nativane):
            fail(f"go/go.mod has to require {GO_NATIVANE} v{nativane}")

    npm = extension.get("npm", "")
    if npm:
        manifest_file = directory / "typescript" / "package.json"
        if not manifest_file.is_file():
            fail("typescript/package.json is not there")
        described = json.loads(manifest_file.read_text(encoding="utf-8"))
        if described.get("name") != npm or described.get("version") != version:
            fail(f'typescript/package.json has to say "name": "{npm}" and "version": "{version}"')
        wanted = described.get("peerDependencies", {}).get("nativane", "")
        if not re.fullmatch(r"~\d+\.\d+\.\d+", wanted) or not fits(wanted[1:], nativane):
            fail(f'typescript/package.json has to have "nativane": "~{nativane}" as a peer dependency')
    csharp = ""
    if extension.get("csharp"):
        projects = sorted((directory / "csharp").glob("*.csproj"))
        if len(projects) != 1:
            fail("csharp/ has to have one project, such as AcmeGauge.csproj for the package AcmeGauge")
        # Without it the package would not say which Nativane it needs.
        if 'Version="$(NativaneVersions)"' not in projects[0].read_text(encoding="utf-8"):
            fail(
                f"csharp/{projects[0].name} has to have"
                ' <PackageReference Include="Nativane" Version="$(NativaneVersions)" />'
                " for its package, as that of extensions/sample has it"
            )
        csharp = f"csharp/{projects[0].name}"

    if not (directory / "include" / f"{prefix}.hpp").is_file():
        fail(f"include/{prefix}.hpp is not there: run nativane-bindgen")

    metadata_of_ours = (package.get("metadata") or {}).get("nativane") or {}
    platforms = metadata_of_ours.get("platforms", list(PLATFORMS))
    if not platforms or not set(platforms) <= set(PLATFORMS):
        fail(f"Cargo.toml: package.metadata.nativane.platforms has to name some of {PLATFORMS}")

    values = {
        "platforms": " ".join(platforms),
        "name": name,
        "prefixed": prefix,
        "version": version,
        "module": module,
        "python": python,
        "npm": npm,
        "csharp": csharp,
        "cargo_target": Path(metadata["target_directory"]).as_posix(),
    }
    for key, value in values.items():
        print(f"{key}={shlex.quote(value)}")


def escaped(path: str) -> str:
    """As a proxy of Go writes a path: `!a` for `A`."""
    return re.sub("[A-Z]", lambda letter: "!" + letter[0].lower(), path)


def module(directory: Path, version: str, proxy: Path) -> None:
    text = (directory / "go.mod").read_text(encoding="utf-8")
    path = re.search(r"^module\s+(\S+)", text, re.MULTILINE)[1]
    into = proxy / escaped(path) / "@v"
    into.mkdir(parents=True, exist_ok=True)
    (into / "list").write_text(f"v{version}\n", encoding="utf-8", newline="\n")
    (into / f"v{version}.info").write_text(json.dumps({"Version": f"v{version}"}), encoding="utf-8")
    (into / f"v{version}.mod").write_bytes((directory / "go.mod").read_bytes())
    with zipfile.ZipFile(into / f"v{version}.zip", "w", zipfile.ZIP_DEFLATED) as archive:
        for folder, folders, files in os.walk(directory):
            # A directory with a go.mod of its own is another module.
            folders[:] = sorted(
                name for name in folders if not (Path(folder) / name / "go.mod").is_file()
            )
            for name in sorted(files):
                file = Path(folder) / name
                if not file.is_symlink():
                    archive.write(file, f"{path}@v{version}/{file.relative_to(directory).as_posix()}")


if __name__ == "__main__":
    match sys.argv[1:]:
        case ["describe", directory, nativane]:
            describe(Path(directory).resolve(), nativane)
        case ["module", directory, version, proxy]:
            module(Path(directory).resolve(), version, Path(proxy))
        case _:
            sys.exit(__doc__)
