export const parseOhosBuild = raw => {
  const value = raw === undefined || raw === '' ? '1' : String(raw).trim();
  if (!/^[1-9]\d?$/.test(value))
    throw new Error('ANYTERM_OHOS_BUILD must be an integer from 1 to 99');
  return Number(value);
};

export const computeOhosVersionCode = (version, rawBuild) => {
  if (!/^(0|[1-9]\d*)\.(0|[1-9]\d?)\.(0|[1-9]\d?)$/.test(version))
    throw new Error('HarmonyOS packages require X.Y.Z with minor and patch in 0..99');
  const [major, minor, patch] = version.split('.').map(Number);
  const build = parseOhosBuild(rawBuild);
  const versionCode = (major * 10000 + minor * 100 + patch) * 100 + build;
  if (versionCode < 1 || versionCode > 0x7fffffff)
    throw new Error(`HarmonyOS version code out of range for ${version}`);
  return { build, versionCode };
};
