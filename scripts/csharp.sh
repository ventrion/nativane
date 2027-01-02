# Whether the scripts for packages and for extensions do what C# needs, whose binding is
# experimental: they do if there is an SDK of .NET 10. NATIVANE_CSHARP says something else:
#
#   need        without the SDK it is an error, as in the jobs of release.yml for C#
#   elsewhere   another computer makes the packages for C#, and here are only the libraries
#
# It has to work with the Bash of macOS, version 3.2, and with Git Bash.

# with_csharp <what>: fails if it is to be left out, and says so in a line.
with_csharp() {
    if [[ ${NATIVANE_CSHARP:-} == elsewhere ]]; then
        echo "$1: left out, as NATIVANE_CSHARP says"
        return 1
    fi
    ! dotnet --list-sdks 2> /dev/null | grep -q '^10\.' || return 0
    if [[ ${NATIVANE_CSHARP:-} == need ]]; then
        echo "$1: there is no SDK of .NET 10" >&2
        exit 1
    fi
    echo "$1: left out, as there is no SDK of .NET 10"
    return 1
}
