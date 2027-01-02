# Releasing

All packages have one version, and are published together by [release.yml](../.github/workflows/release.yml) when a tag such as `v0.1.0` is pushed.

| What | Where | How the workflow may do it |
|---|---|---|
| The crates `nativane`, `nativane-core`, `-headless`, `-inspect`, `-gtk`, `-web`, `-win32`, `-appkit` and `-cli`, and of the extensions `nativane-canvas` and `nativane-browser` | crates.io | trusted publishing, which these crates demand; for the first version of a new one the secret `CARGO_NEW_CRATES_TOKEN` of the environment `release` |
| The wheels, with the library in them | PyPI, `nativane`, `nativane-canvas` and `nativane-browser` | trusted publishing: repository `ventrion/nativane`, workflow `release.yml`, environment `release` |
| The package for TypeScript, one with the library for each platform, and those of the extensions, each with the libraries of all platforms | npm, `nativane` and `@nativane/linux-x64`, `-linux-arm64`, `-darwin-universal`, `-win32-x64`, `@nativane/canvas` and `@nativane/browser` | trusted publishing: repository `ventrion/nativane`, workflow `release.yml`, environment `release` |
| The packages for C#, with the library for all platforms in each | nuget.org, `Nativane`, `Nativane.Drawing` and `Nativane.Browsing` | trusted publishing: a policy of the organization `Nativane` with the same repository, workflow and environment, and the secret `NUGET_USER`. **Off** until the variable `PUBLISH_NUGET` is `true` |
| The library with its headers, for C, C++ and Go | the release on GitHub | the token of the workflow |
| The Go modules | the tags `bindings/go/v0.3.0`, `extensions/canvas/go/v0.3.0` and `extensions/browser/go/v0.3.0`, which the workflow makes | the token of the workflow |
| `nativane mcp` | the MCP Registry, `io.github.ventrion/nativane`, from [server.json](../crates/nativane-cli/server.json) | the identity of the workflow |
| The formula of the command | `ventrion/homebrew-nativane` | by hand, after the release |

## Steps

1. `cargo xtask version 0.3.0`, then `cargo xtask gen`, and write `docs/releases/0.3.0.md`. With the change of the version comes that of `Cargo.lock`.
2. Put the label `run-release` on the pull request. It does all but the publishing: each crate is built from its package alone, and applications in C++, Go, Python and TypeScript are started and operated with the archives, the wheels and the packages of npm, on machines that did not build them.
3. After the merge, tag the commit on `main`: `git tag v0.3.0 && git push origin v0.3.0`.
4. The owner approves the environment `release` in the run, and again if a later job of the run asks. Nothing is published before that. The job `try-arm-mac` holds nothing up, as GitHub often has no such Mac. Without it, put the files of the artifact `library-macos` into `target/dist` on one and run `scripts/release/library.sh test`.
5. Put the new version into the formula of the tap, with the SHA-256 of the crate `nativane-cli`.
6. Bring the recipes in `packaging/` and the commands of [docs/install-cpp.md](install-cpp.md) to the release: `python3 scripts/release/recipes.py 0.3.0`, then `cargo xtask gen`, and commit. It downloads the archives, looks at them against `SHA256SUMS` and writes the version and the checksums. Not `cargo xtask version`, which is ahead of the release: the recipes name what can be downloaded. `gh workflow run check.yml --ref <branch> -f part=cpp-install` then tries each way on Linux, Windows and macOS.

`THIRD-PARTY.txt` takes what is of the standard library of Rust from the toolchain that builds, which needs its component `rust-src` for that. A new version of Rust needs nothing by hand: `scripts/release/licences.py` stops if the toolchain names a licence that it does not know or lays its file of copyrights out in another way.

A run can be repeated after a failure (`gh run rerun --failed`): what is published already is left out. A published version cannot be replaced. If one is broken, yank it on crates.io and PyPI, unlist it on nuget.org, and publish the next.

## C#

The binding is experimental. Its packages have jobs of their own, `nuget` and `try-nuget`, for which nothing else waits: if one fails, the run shows it and the other languages are released. A tag publishes them only with the variable `PUBLISH_NUGET`, below.

- **The version** is that of the workspace, which `cargo xtask version` writes, with the suffix `alpha`, which is in one place: `VersionSuffix` in `bindings/csharp/src/Nativane/Nativane.csproj`. The packages of extensions take it from there.
- **One package for all platforms.** `library.sh build` puts the library of its platform into `runtimes/`, the job `nuget` makes one package of all with `library.sh nuget`, and for an extension with `extension.sh nuget`, and `try-nuget` uses that, with `test-nuget` of both scripts. On a Mac with an ARM processor put the files of the artifact `nuget` into `target` for it.
- **The names on nuget.org** of `Nativane.Drawing` and `Nativane.Browsing` are kept by an empty `0.0.1-alpha` of each, uploaded by the owner on 2027-01-02, as that of `Nativane` is. `Nativane.Browser` is an empty package from before it was decided that a package has the name of its namespace: it is deprecated in favour of `Nativane.Browsing` and unlisted.
- **The first release, the owner:**
  1. nuget.org, Trusted Publishing: a policy that belongs to the organization `Nativane`, for the repository `ventrion/nativane`, the workflow `release.yml` and the environment `release`, and for the packages `Nativane` and `Nativane.*`, also new ones. It is there and active since 2027-01-02. `gh secret set NUGET_USER --repo ventrion/nativane --env release` with the name of the account that made the policy, not that of the organization and no e-mail address.
  2. Ask NuGet to reserve the prefix `Nativane.` for the organization, by e-mail to the address that [its page on prefixes](https://learn.microsoft.com/en-us/nuget/nuget-org/id-prefix-reservation) names. Asked on 2027-01-02. Until it is reserved, somebody else can take a name with the prefix that we do not have yet.
  3. Look at the artifact `nuget` of a run with the label `run-release`.
  4. `gh variable set PUBLISH_NUGET --repo ventrion/nativane --body true`. This is the switch: a variable of the repository, as one of the environment is not seen where the job is decided. From then on each tag publishes C# too, after the approval of the environment. `gh variable delete PUBLISH_NUGET --repo ventrion/nativane` turns it off.
  5. Before its tag, `bindings/csharp/README.md`, which is the page of the package, must not speak of the empty package; for 0.3.0 it does not. After the release, once the packages are on nuget.org (for 0.3.0 this is ready in the branch `after-0.3.0`):
     - In `site/src/data/packages.json`, set `published` of the three packages for C# to `true`, and give `Nativane.Browsing` its command in `install`.
     - Take "has no packages yet" for C# out of [docs/state.md](state.md).
     - Put the package in place of the checkout in the first lines and in "Install it" of `docs/reference/csharp.md.in`, with `docs/reference/apps/Notes.csproj`, in the table "Use it" of the [README](../README.md), and in the table and the paragraph "C# from a checkout" of [docs/canvas.md](canvas.md) and `docs/reference/browser.md.in`. Then run `cargo xtask gen`.
- **The first release of another extension** needs nothing new on nuget.org, as its name begins with `Nativane.` and the policy allows new packages.

## The first release on npm

The workflow can only publish a package of npm that exists and trusts it. So before the first release with TypeScript, the owner does this. `npm trust` needs npm 11.15.0 or later and two-factor authentication on the account, and a token that bypasses it does not do: log in with `npm login` in the browser.

1. A first version without content for each platform, and for the extensions. `nativane` itself has one. This can be done at any time before the release.

   ```sh
   for one in linux-x64 linux-arm64 darwin-universal win32-x64 canvas browser; do
       mkdir "$one"
       echo "{ \"name\": \"@nativane/$one\", \"version\": \"0.0.1\", \"license\": \"Apache-2.0\" }" > "$one/package.json"
       npm publish "./$one" --access public
   done
   ```

2. The trusted publishers, best on the day of the tag. npm forgets one that has not published within two days, and that counts until the first publish of each package has succeeded: the approval and the job `publish-npm` have to be done within them too. At the first call the browser offers to leave out the second factor for 5 minutes, which covers all seven. npm limits how fast this may be done, hence the `sleep`.

   ```sh
   for one in nativane @nativane/linux-x64 @nativane/linux-arm64 @nativane/darwin-universal @nativane/win32-x64 @nativane/canvas @nativane/browser; do
       npm trust github "$one" --repo ventrion/nativane --file release.yml --env release --allow-publish --yes
       sleep 2
   done
   ```

   If the two days have passed: `npm trust list <package>`, `npm trust revoke <package> --id=<id>`, and the loop again. A package has one configuration, and a second one is an error.

3. After the release, in the settings of each of the seven packages, "Publishing access": "Require two-factor authentication and disallow tokens". The workflow needs none.

4. In `site/src/data/packages.json`, `published` of npm is `true` from then on, and the browser view gets its command (the branch `after-0.3.0`). Until then the website says "Not published yet" in place of the command.

The names of the platforms are in `bindings/typescript/src/platforms.ts`, from which the scripts take them.

## Extensions

`scripts/release/extension.sh build` makes the packages of an extension, and `test` tries them ([docs/extensions.md](extensions.md#11-make-the-packages)). `release.yml` runs both for every directory of `extensions/` on each platform, with the label `run-release` or by hand, and keeps them as artifacts `extensions-<platform>`. It also does both with `acme-gauge`, which `scripts/extension-outside.sh` begins next to the checkout, as only there an extension is built as others build theirs. The sample is tried too and is never published.

What is released is named in four places: `EXTENSIONS` in `release.yml`, by the directory, the list in `scripts/release/crates.sh`, no `publish = false` in the `Cargo.toml` of the extension, and `site/src/data/packages.json`. The check of the crates fails if the second and the third differ.

### The first release of an extension

An extension that is new to the registries needs this before the tag. **For the next release that is `browser`, as `nativane-browser`.** **Without the token nothing goes to crates.io at all**, as the script looks for that first; without the publisher only its wheels fail, and the run can be repeated.

- **The owner, crates.io:** a new crate can trust no workflow yet, so its first version needs a token: the secret `CARGO_NEW_CRATES_TOKEN` of the environment `release`. It is there since 2027-01-02, with the scope `publish-new` alone and for the crates `nativane-*` alone, and the owner keeps it until the new features are done; then the token and the secret are deleted. If it has ended before, make one like it and store it with `gh secret set CARGO_NEW_CRATES_TOKEN --repo ventrion/nativane --env release`. The crates that are there already are not published with it. After the release, add the trusted publisher in the settings of the new crate (repository `ventrion/nativane`, workflow `release.yml`, environment `release`), and demand it.
- **The owner, PyPI:** a *pending* trusted publisher for the project `nativane-browser`, with the same repository, workflow and environment. Added on 2027-01-02. The first upload makes the project, and there is no token. It belongs to the account or the organization in which the publisher was added.
- **Its directory:** a `LICENSE`, a `README.md` for crates.io, others in `python/` for PyPI and in `typescript/` for npm, and in `Cargo.toml` an `include`, as `extensions/canvas` has them: else the pages are empty, and the crate has `python/`, `go/` and `skills/` in it.
- **The owner, npm:** a first version without content and the trusted publisher, as [above](#the-first-release-on-npm). The job `join` makes one package of those for all platforms, which fails if one is missing, and the applications are tried with that one.
- **GitHub and Go** need nothing new: the archives go to the same release, and the module is found by its tag.

`nativane-browser` differs from `nativane-canvas` in two things. It has no packages for Windows (`platforms` under `[package.metadata.nativane]` in its `Cargo.toml`), so no wheel and no `.zip`, and its package for C# has the library for Linux and macOS alone. And it needs WebKitGTK 6.0 to be built on Linux: `release.yml` installs it, and who checks the crates or makes the packages on a machine of their own needs `libwebkitgtk-6.0-dev` too.

After that release, set `published` in `site/src/data/packages.json` to `true` with the commands that install it, as for the others (the branch `after-0.3.0`).

## 0.3.0: what the owner does

In this order. The pull request of the release has to be ready first.

1. npm, at any time before: `npm login` in the browser, with npm 11.15.0 or later, and the six first versions of [step 1](#the-first-release-on-npm).
2. NuGet: `gh variable set PUBLISH_NUGET --repo ventrion/nativane --body true`. The policy on nuget.org and the secret `NUGET_USER` are there.
3. Check that the secret `CARGO_NEW_CRATES_TOKEN` has not ended, for `nativane-browser` on crates.io. The pending publisher on PyPI is there.
4. Put the label `run-release` on the pull request, wait for the run to pass, and merge.
5. On the day of the tag: the trusted publishers of npm, [step 2](#the-first-release-on-npm).
6. `git tag v0.3.0 && git push origin v0.3.0` on the merge commit on `main`.
7. Approve the environment `release` in the run, the same day.
8. Check what is there: the crates (with `nativane-browser`), the projects on PyPI, the seven packages on npm, the three on nuget.org, the release on GitHub with its archives, the three Go tags, and the MCP Registry. Install one of each in an empty project.
9. crates.io: add the trusted publisher to `nativane-browser` and demand it. npm: [step 3](#the-first-release-on-npm). Deprecation and unlisting of `Nativane.Browser` on nuget.org, if not done.
10. Merge `after-0.3.0`, then bring the formula of the tap and the recipes (steps 5 and 6 above).

## What is decided

- **0.x is an alpha.** The number stays plain, as `0.1.0-alpha.1` is another text on PyPI than on crates.io, and is not installed unless one asks for it. The READMEs, the classifier on PyPI and the mark "pre-release" on GitHub say it. The crates want each other in exactly their own version, as only `nativane` has an API for others, and as all are published together, the canvas too.
- **The library is built on Ubuntu 24.04**, the oldest system with GTK 4.14, so it needs glibc 2.39. That of the browser view needs WebKitGTK 6.0, 2.44 or later, which the wheel does not have in it either. The tag of the wheel says that; GTK itself is not in the wheel, as an application has to use the one of the desktop.
- **`nativane-ffi` is not on crates.io.** It is a library for C, and who wants that takes the archive.
- **Not yet:** nothing goes to vcpkg or Conan Center. The repository has [a port and a recipe](../packaging) for those who want them; vcpkg would want six months of public development or a release that old, so not before the end of June 2027. The collection of Homebrew itself wants 225 stars for a project of one's own, so the tap is ours.
