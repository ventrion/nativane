# What scripts/release/extension.sh does with each program of this extension that it has
# built from the packages: the chart or the stars.
nativane issues
if nativane tree | grep -q sales; then
    nativane click sales Jan | grep 'value="Jan"'
    nativane set-value sales Feb | grep 'value="Feb"'
else
    nativane click rating 5 | grep 'value="5"'
    nativane set-value rating 2 | grep 'value="2"'
fi
