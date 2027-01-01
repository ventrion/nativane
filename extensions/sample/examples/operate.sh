# What scripts/release/extension.sh does with each program of this extension that it has
# built from the packages.
nativane issues
nativane set-value number 7 | grep 'value="7"'
nativane click number more | grep 'value="8"'
nativane click reset
