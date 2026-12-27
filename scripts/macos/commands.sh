# For `source`, on macOS: the commands of Linux that the scripts use and macOS lacks.
# The scripts there have to work with its Bash, version 3.2. With `set -u`, that one
# takes "${a[@]}" for a mistake if `a` is empty, so they write ${a[@]+"${a[@]}"}.
# shellcheck shell=bash

# Only new versions of macOS have a `timeout`. This one knows what is used of it here:
# the time to wait until it kills what does not end, and the exit status 124.
if ! command -v timeout > /dev/null; then
    timeout() {
        perl -e '
            use POSIX ":sys_wait_h";
            my ($grace, $limit) = (shift, shift);
            $grace =~ s/^--kill-after=//;
            my $child = fork() // die;
            if (!$child) { setpgrp(0, 0); exec(@ARGV) or exit 127; }
            my $stop = sub {
                kill("TERM", -$child);
                for (1 .. 10 * $grace) {
                    last if waitpid($child, WNOHANG);
                    select(undef, undef, undef, 0.1);
                }
                kill("KILL", -$child);
                exit $_[0];
            };
            $SIG{ALRM} = sub { $stop->(124) };
            $SIG{TERM} = $SIG{INT} = sub { $stop->(143) };
            alarm($limit);
            waitpid($child, 0);
            exit($? & 127 ? 128 + ($? & 127) : $? >> 8);
        ' -- "$@"
    }
fi

if ! command -v nproc > /dev/null; then
    nproc() {
        sysctl -n hw.ncpu
    }
fi

# The scripts for C and the bindings may run at the same time there, and `cargo` puts
# each library that they build into the same file. So they take it away before the next
# one builds: lock_builds <target directory>, and unlock_builds.
lock_builds() {
    mkdir -p "$1"
    exec 9> "$1/library.lock"
    perl -e 'use Fcntl ":flock"; flock(STDIN, LOCK_EX) or die "cannot lock: $!\n"' <&9
}
unlock_builds() {
    exec 9>&-
}
