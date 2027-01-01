# What scripts/release/extension.sh does with each program of this extension that it has
# built from the packages. The HTML of the application sends what its field has, which is
# nothing, the application answers with its length, and the page gives itself that as its
# title. So the engine has run a script of a page that was built into these packages.
deadline=$((SECONDS + 60))
until nativane node main | grep -q 'Notes: 0 characters'; do
    ((SECONDS < deadline)) || { nativane tree; exit 1; }
    sleep 0.1
done
nativane issues
