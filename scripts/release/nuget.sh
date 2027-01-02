# How library.sh and extension.sh make the packages for C# and try them. They source it after
# common.sh.
#
# A package for NuGet has the library for all platforms, and is not built on one alone: each puts
# its library into `runtimes/<platform>/native`, and the package is made of what is there.
#
# It has to work with the Bash of macOS, version 3.2, and with Git Bash.

# The platform in the names of .NET. That of macOS is for both processors, as the library is.
runtime=linux-x64
[[ $(uname -m) != aarch64 ]] || runtime=linux-arm64
[[ ! $is_macos ]] || runtime=osx
[[ ! $is_windows ]] || runtime=win-x64
# All that Nativane has a library for. An extension may leave some out.
runtimes=(linux-x64 linux-arm64 osx win-x64)

# shellcheck source=scripts/csharp.sh
source "$root/scripts/csharp.sh"
export DOTNET_CLI_TELEMETRY_OPTOUT=1 DOTNET_NOLOGO=1
# Nothing stays behind that holds the files of a directory which is removed.
export MSBUILDDISABLENODEREUSE=1 UseSharedCompilation=false

nuget_py() {
    uv run --no-project --python '>=3.11' python "$root/scripts/release/nuget.py" "$@" | tr -d '\r'
}

# runtimes_in <directory>: those whose library is in <directory>/runtimes, each in a line.
runtimes_in() {
    local one
    for one in "${runtimes[@]}"; do
        ! compgen -G "$1/runtimes/$one/native/*" > /dev/null || echo "$one"
    done
}

# runtimes_of <system>...: those of linux, macos and windows, as Cargo.toml of an extension names
# them, each in a line.
runtimes_of() {
    local one
    for one in "$@"; do
        case $one in
            linux) printf '%s\n' linux-x64 linux-arm64 ;;
            macos) echo osx ;;
            windows) echo win-x64 ;;
        esac
    done
}

# need_runtimes <directory> <runtime>...: fails if the library is not there for just these.
need_runtimes() {
    local found wanted directory=$1
    shift
    found=$(runtimes_in "$directory" | sort | tr '\n' ' ')
    wanted=$(printf '%s\n' "$@" | sort | tr '\n' ' ')
    [[ "$found" == "$wanted" ]] || {
        echo "$directory/runtimes has the library for \"$found\", and not for \"$wanted\"" >&2
        exit 1
    }
}

# targets_in <directory>: what Rust calls them.
targets_in() {
    local one
    for one in $(runtimes_in "$1"); do
        case $one in
            linux-x64) echo x86_64-unknown-linux-gnu ;;
            linux-arm64) echo aarch64-unknown-linux-gnu ;;
            osx) printf '%s\n' aarch64-apple-darwin x86_64-apple-darwin ;;
            win-x64) echo x86_64-pc-windows-msvc ;;
        esac
    done
}

# The version of the package Nativane, which has a suffix as long as C# is experimental.
csharp_version() {
    dotnet msbuild "$root/bindings/csharp/src/Nativane/Nativane.csproj" -getProperty:Version |
        tr -d '\r'
}

# pack_nuget <project> <files> <to> <work> [argument of dotnet...]: the package of a project in
# C# and that of its symbols, with what is in the directory <files> (nuget.targets). What is
# built goes to <work>.
pack_nuget() {
    local project=$1 files=$2 to=$3 work=$4 made wanted home=$HOME places
    shift 4
    rm -rf "${to:?}" "${work:?}"
    # As one of CI the build writes no directory of this computer into the files, also not where
    # the binding calls itself. This is read before nuget.targets.
    dotnet pack "$project" --artifacts-path "$work" -o "$to" -p:ContinuousIntegrationBuild=true \
        "-p:CustomBeforeMicrosoftCommonTargets=$root/scripts/release/nuget.targets" \
        "-p:NativanePackageFiles=$files" "$@"
    [[ ! $is_windows ]] || home=$(cygpath -m "$HOME")
    places=("$home" "$root" "$(dirname "$project")" "$work")
    # A debug build of a library names where its sources are.
    [[ ${NATIVANE_PACKAGES:-} != quick ]] || places=()
    wanted=$(runtimes_in "$files" | tr '\n' ' ')
    for made in "$to"/*.nupkg "$to"/*.snupkg; do
        [[ $made != *.snupkg ]] || wanted=''
        ls -l "$made"
        nuget_py check "$made" "$wanted" ${places[@]+"${places[@]}"}
    done
}

# nuget_place <directory> <packages>...: has the projects below the directory take packages from
# these directories alone, and from nuget.org only what belongs to .NET, such as its runtime.
nuget_place() {
    local place=$1 one i=0 sources='' mapping=''
    shift
    for one in "$@"; do
        i=$((i + 1))
        sources+="<add key=\"packed-$i\" value=\"$one\" />"
        mapping+="<packageSource key=\"packed-$i\"><package pattern=\"*\" /></packageSource>"
    done
    cat > "$place/nuget.config" <<END
<configuration>
  <packageSources>
    <clear />$sources
    <add key="nuget.org" value="https://api.nuget.org/v3/index.json" />
  </packageSources>
  <packageSourceMapping>
    <clear />$mapping
    <packageSource key="nuget.org">
      <package pattern="Microsoft.*" /><package pattern="runtime.*" /><package pattern="FSharp.Core" />
    </packageSource>
  </packageSourceMapping>
  <fallbackPackageFolders><clear /></fallbackPackageFolders>
</configuration>
END
    fresh_nuget_cache
}

# A cache of our own, which keeps what belongs to .NET and no package from before.
fresh_nuget_cache() {
    local one
    export NUGET_PACKAGES=$target/nuget-packages
    mkdir -p "$NUGET_PACKAGES"
    for one in "$NUGET_PACKAGES"/*/; do
        case $(basename "$one") in
            microsoft.* | runtime.* | fsharp.core | '*') ;;
            *) rm -rf "${one:?}" ;;
        esac
    done
}

# nuget_program <place> <name> <source> <package> <version>: a project with one package, as a user
# has it, in <place>/<name>.
nuget_program() {
    local ending=cs compile=''
    if [[ $3 == *.fs ]]; then
        ending=fs compile='<Compile Include="Program.fs" />'
    fi
    mkdir -p "$1/$2"
    cp "$3" "$1/$2/Program.$ending"
    cat > "$1/$2/$2.${ending}proj" <<END
<Project Sdk="Microsoft.NET.Sdk">
  <PropertyGroup>
    <OutputType>Exe</OutputType>
    <TargetFramework>net10.0</TargetFramework>
    <Nullable>enable</Nullable>
    <TreatWarningsAsErrors>true</TreatWarningsAsErrors>
  </PropertyGroup>
  <ItemGroup>
    $compile
    <PackageReference Include="$4" Version="$5" />
  </ItemGroup>
</Project>
END
}

# The ways to give a program to others. publish_ways puts each into <place>/out/<name>/<way>.
nuget_ways=(framework one-file trimmed aot)

# publish_ways <place> <name>: publishes the program in all of them, for this computer.
publish_ways() {
    local place=$1 name=$2 way arguments on=$runtime files
    if [[ $is_macos ]]; then
        on=osx-x64
        [[ $(uname -m) != arm64 ]] || on=osx-arm64
    fi
    for way in "${nuget_ways[@]}"; do
        case $way in
            framework) arguments=(--no-self-contained) ;;
            one-file) arguments=(--self-contained -p:PublishSingleFile=true
                -p:IncludeNativeLibrariesForSelfExtract=true -p:DebugType=embedded) ;;
            trimmed) arguments=(--self-contained -p:PublishTrimmed=true) ;;
            aot) arguments=(-p:PublishAot=true) ;;
        esac
        dotnet publish "$place/$name" -r "$on" -o "$place/out/$name/$way" \
            --artifacts-path "$place/built/$name-$way" "${arguments[@]}"
        du -sh "$place/out/$name/$way"
    done
    files=$(find "$place/out/$name/one-file" -type f | wc -l)
    ((files == 1)) || {
        echo "it is not one file:" >&2
        ls "$place/out/$name/one-file" >&2
        exit 1
    }
}

# publish_elsewhere <place> <name> <package> <library>: looks that on each platform that the package
# has a library for, the published program has that library and no other.
publish_elsewhere() {
    local place=$1 name=$2 library=$4 platform_of on all found wanted
    for platform_of in $(nuget_py platforms "$3"); do
        all=("$platform_of")
        [[ $platform_of != osx ]] || all=(osx-x64 osx-arm64)
        for on in "${all[@]}"; do
            dotnet publish "$place/$name" -r "$on" --no-self-contained -p:UseAppHost=false \
                -o "$place/out/$name/$on" --artifacts-path "$place/built/$name-$on"
            found=$(cd "$place/out/$name/$on" && find . -type f -name "*$library*")
            case $platform_of in
                osx) wanted=./lib$library.dylib ;;
                win-x64) wanted=./$library.dll ;;
                *) wanted=./lib$library.so ;;
            esac
            [[ $found == "$wanted" ]] || {
                echo "published for $on, the program has \"$found\" and not $wanted" >&2
                exit 1
            }
            echo "published for $on, the program has $found"
        done
    done
}
