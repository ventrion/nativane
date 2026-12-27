# For `source`, in Git Bash: gives this shell the compiler of Visual Studio, as its
# "Native Tools Command Prompt" does.
# shellcheck shell=bash

use_msvc() {
    [[ -z ${VCToolsInstallDir:-} ]] || return 0
    local vswhere studio batch line
    vswhere="$(cygpath "${PROGRAMFILES} (x86)")/Microsoft Visual Studio/Installer/vswhere.exe"
    studio=$("$vswhere" -latest -products '*' -property installationPath \
        -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 | tr -d '\r')
    [[ -n $studio ]] || { echo "Visual Studio with C++ is not installed" >&2; return 1; }
    # In a file, as the quotes would not survive the way through two shells.
    batch=$(mktemp --suffix=.bat)
    printf '@call "%s\\VC\\Auxiliary\\Build\\vcvars64.bat" >nul\r\n@set\r\n' "$studio" > "$batch"
    while IFS= read -r line; do
        case ${line%%=*} in
            INCLUDE | LIB | LIBPATH | VCToolsInstallDir) export "${line?}" ;;
            PATH | Path) PATH=$(cygpath --unix --path "${line#*=}") ;;
        esac
    done < <(cmd //c "$(cygpath -w "$batch")" | tr -d '\r')
    rm "$batch"
    command -v cl > /dev/null
}
