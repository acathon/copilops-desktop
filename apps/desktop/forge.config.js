// Electron Forge packaging (docs/ELECTRON_SECURITY.md §6).
// Ships only dist/ inside app.asar, the release runtime in resources/, and flips
// the security fuses on the packaged executable.
const path = require('node:path');
const { FusesPlugin } = require('@electron-forge/plugin-fuses');
const { FuseV1Options, FuseVersion } = require('@electron/fuses');

const cargoTarget =
  process.env.CARGO_TARGET_DIR ?? path.join(process.env.LOCALAPPDATA ?? '', 'copilops-dev', 'target');
const runtimeExe = path.join(cargoTarget, 'release', 'copilops-runtime.exe');

/** Only package.json and the built bundles go into app.asar. */
function ignore(file) {
  if (!file) return false;
  if (file === '/package.json' || file === '/dist' || file.startsWith('/dist/')) return false;
  return true;
}

module.exports = {
  packagerConfig: {
    name: 'CopilOps Desktop',
    executableName: 'copilops-desktop',
    asar: true,
    ignore,
    extraResource: [runtimeExe],
    win32metadata: {
      CompanyName: 'CopilOps',
      ProductName: 'CopilOps Desktop',
      FileDescription: 'CopilOps Desktop',
    },
  },
  makers: [{ name: '@electron-forge/maker-zip', platforms: ['win32'] }],
  plugins: [
    new FusesPlugin({
      version: FuseVersion.V1,
      [FuseV1Options.RunAsNode]: false,
      [FuseV1Options.EnableCookieEncryption]: true,
      [FuseV1Options.EnableNodeOptionsEnvironmentVariable]: false,
      [FuseV1Options.EnableNodeCliInspectArguments]: false,
      [FuseV1Options.EnableEmbeddedAsarIntegrityValidation]: true,
      [FuseV1Options.OnlyLoadAppFromAsar]: true,
      [FuseV1Options.GrantFileProtocolExtraPrivileges]: false,
    }),
  ],
};
