# The scripts for C and the bindings may run at the same time, and `cargo` puts each
# library that they build into the same file, whatever its features. So only one at a
# time builds one and takes it away: lock_builds <target directory>, and unlock_builds.
# Sourced by them and by scripts/check.sh. Perl, as macOS has no `flock`.
lock_builds() {
    mkdir -p "$1"
    exec 9> "$1/library.lock"
    perl -e 'use Fcntl ":flock"; flock(STDIN, LOCK_EX) or die "cannot lock: $!\n"' <&9
}
unlock_builds() {
    exec 9>&-
}
