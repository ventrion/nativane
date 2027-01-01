// The packages with the library and the addon for it. That of TypeScript asks for all of them
// as optional ones, and npm installs the one that is for the platform.

/** What npm compares with the computer. */
export interface Platform {
  readonly os: NodeJS.Platform;
  readonly cpu: readonly NodeJS.Architecture[];
  /** Linux with another C library, as Alpine has it, cannot load these. */
  readonly libc?: readonly ["glibc"];
}

export const PLATFORMS: Readonly<Record<string, Platform>> = {
  "@nativane/linux-x64": { os: "linux", cpu: ["x64"], libc: ["glibc"] },
  "@nativane/linux-arm64": { os: "linux", cpu: ["arm64"], libc: ["glibc"] },
  "@nativane/darwin-universal": { os: "darwin", cpu: ["arm64", "x64"] },
  "@nativane/win32-x64": { os: "win32", cpu: ["x64"] },
};

/** The name of the package for a computer, if there is one. */
export function packageFor(
  os: NodeJS.Platform,
  cpu: NodeJS.Architecture,
): string | undefined {
  const all = Object.entries(PLATFORMS);
  return all.find(([, its]) => its.os === os && its.cpu.includes(cpu))?.[0];
}
