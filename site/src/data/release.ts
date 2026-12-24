/** GitHub leaves drafts and prereleases out of it, and install.sh installs the same release. */
export const latestRelease =
  "https://api.github.com/repos/cmglezpdev/reclaim/releases/latest";

export function parseVersion(release: unknown): string {
  const tag =
    typeof release === "object" && release !== null && "tag_name" in release
      ? release.tag_name
      : undefined;
  if (typeof tag !== "string" || !/^v\d+\.\d+\.\d+$/.test(tag)) {
    throw new Error("GitHub returned a release without a version tag");
  }
  return tag;
}
