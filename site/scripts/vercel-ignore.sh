#!/bin/sh
# Vercel's Ignored Build Step, run from site/. It deploys only when site/ changed, so a change
# to the app makes no preview and no production deployment.
# Exit 0 skips the deployment and exit 1 builds it. Vercel fails the deployment
# on any other code, so every git error below becomes a build.
repo=https://github.com/cmglezpdev/reclaim.git

# Compare with the last successful deployment of this branch. Vercel's clone has only the
# newest 10 commits, so fetch that one when it is missing. The clone may have no remote.
previous=$VERCEL_GIT_PREVIOUS_SHA

if [ -n "$previous" ] && {
  git cat-file -e "$previous^{commit}" 2>/dev/null ||
    git fetch --quiet --depth=1 "$repo" "$previous" 2>/dev/null
}; then
  git diff --quiet "$previous" HEAD -- . && exit 0
  exit 1
fi

# Production has nothing else to compare with.
[ "$VERCEL_ENV" = production ] && exit 1

# A branch's first preview compares the whole branch with main. Deepen the branch too,
# or one with more than 10 commits never reaches main.
git fetch --quiet --depth=100 "$repo" main "$(git rev-parse HEAD)" || exit 1
base=$(git merge-base FETCH_HEAD HEAD) || exit 1
git diff --quiet "$base" HEAD -- . && exit 0
exit 1
