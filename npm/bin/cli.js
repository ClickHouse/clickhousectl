#!/usr/bin/env node
// Thin shim that spawns the platform-specific clickhousectl binary installed
// through optionalDependencies. Node cannot exec(), so the shim stays alive as
// the child's parent and must not let terminal signals tear it down before the
// child: Ctrl-C and Ctrl-\ reach the whole foreground process group, so the
// child alone decides what they mean (an interactive client keeps running).
// SIGTERM and SIGHUP are usually sent to the shim alone, so they are forwarded.
// The shim then exits with the child's status.

const { spawn } = require('child_process');
const os = require('os');

const PLATFORM_PACKAGES = Object.freeze({
  'darwin-arm64': 'clickhousectl-darwin-arm64',
  'darwin-x64': 'clickhousectl-darwin-x64',
  'linux-arm64': 'clickhousectl-linux-arm64',
  'linux-x64': 'clickhousectl-linux-x64',
});

function resolveBinaryPath(
  platform = process.platform,
  arch = process.arch,
  resolve = require.resolve
) {
  const key = `${platform}-${arch}`;
  const pkgName = PLATFORM_PACKAGES[key];
  if (!pkgName) {
    throw new Error(
      `clickhousectl: unsupported platform/arch "${key}". ` +
      `Supported: ${Object.keys(PLATFORM_PACKAGES).join(', ')}.`
    );
  }
  const binarySpec = `${pkgName}/bin/clickhousectl`;
  try {
    return resolve(binarySpec);
  } catch (err) {
    if (err && err.code === 'MODULE_NOT_FOUND') {
      throw new Error(
        `clickhousectl: platform package "${pkgName}" is not installed.\n` +
        `Optional dependencies may have been omitted (e.g. --omit=optional or --no-optional), ` +
        `or node_modules may have been copied from another platform. ` +
        `Reinstall clickhousectl with optional dependencies enabled, or download manually from ` +
        `https://builds.clickhouse.com/clickhousectl/`
      );
    }
    throw err;
  }
}

function run(argv = process.argv.slice(2)) {
  let binaryPath;
  try {
    binaryPath = resolveBinaryPath();
  } catch (err) {
    console.error(err.message);
    process.exit(1);
  }

  // The install channel marker tells `clickhousectl update` that npm owns this
  // binary, so it prints npm's upgrade command instead of replacing the file.
  const child = spawn(binaryPath, argv, {
    stdio: 'inherit',
    env: { ...process.env, CLICKHOUSECTL_INSTALL_CHANNEL: 'npm' },
  });

  const IGNORED_SIGNALS = ['SIGINT', 'SIGQUIT'];
  const FORWARDED_SIGNALS = ['SIGTERM', 'SIGHUP'];
  const handled = [...IGNORED_SIGNALS, ...FORWARDED_SIGNALS];

  for (const signal of IGNORED_SIGNALS) {
    process.on(signal, () => {});
  }
  for (const signal of FORWARDED_SIGNALS) {
    process.on(signal, () => {
      try {
        child.kill(signal);
      } catch {
        // The child has already exited; its exit handler sets our status.
      }
    });
  }

  child.on('error', (err) => {
    console.error(`clickhousectl: failed to start the binary: ${err.message}`);
    process.exit(1);
  });

  child.on('exit', (code, signal) => {
    if (signal) {
      // Die by the same signal so callers see it. Drop our own handler first, or
      // the re-raise would be swallowed and the shim would exit 0.
      for (const s of handled) {
        process.removeAllListeners(s);
      }
      try {
        process.kill(process.pid, signal);
      } catch {
        // Fall through to the conventional 128 + signal number status.
      }
      process.exit(128 + (os.constants.signals[signal] ?? 0));
    } else {
      process.exit(code ?? 1);
    }
  });
}

module.exports = { PLATFORM_PACKAGES, resolveBinaryPath, run };

if (require.main === module) {
  run();
}
