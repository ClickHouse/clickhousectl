const assert = require('node:assert/strict');
const { spawn, spawnSync } = require('node:child_process');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { test } = require('node:test');

const npmDir = path.resolve(__dirname, '..');
const cliPath = path.join(npmDir, 'bin', 'cli.js');
const pkg = require(path.join(npmDir, 'package.json'));
const { PLATFORM_PACKAGES, resolveBinaryPath } = require(cliPath);

function makeTempDir() {
  return fs.mkdtempSync(path.join(os.tmpdir(), 'chctl-npm-test-'));
}

function stageInstalledPackage(root, binaryScript) {
  const pkgName = PLATFORM_PACKAGES[`${process.platform}-${process.arch}`];
  assert.ok(pkgName, `unsupported host platform for test: ${process.platform}-${process.arch}`);

  const mainDir = path.join(root, 'node_modules', 'clickhousectl');
  fs.mkdirSync(path.join(mainDir, 'bin'), { recursive: true });
  fs.copyFileSync(path.join(npmDir, 'package.json'), path.join(mainDir, 'package.json'));
  fs.copyFileSync(cliPath, path.join(mainDir, 'bin', 'cli.js'));
  fs.chmodSync(path.join(mainDir, 'bin', 'cli.js'), 0o755);

  if (binaryScript !== null) {
    const platDir = path.join(root, 'node_modules', pkgName);
    fs.mkdirSync(path.join(platDir, 'bin'), { recursive: true });
    fs.writeFileSync(
      path.join(platDir, 'package.json'),
      JSON.stringify({ name: pkgName, version: pkg.version }, null, 2)
    );
    const binPath = path.join(platDir, 'bin', 'clickhousectl');
    fs.writeFileSync(binPath, binaryScript, { mode: 0o755 });
    fs.chmodSync(binPath, 0o755);
  }

  return path.join(mainDir, 'bin', 'cli.js');
}

test('package.json defines exact optionalDependencies and no postinstall', () => {
  assert.equal(pkg.scripts?.postinstall, undefined);
  assert.equal(fs.existsSync(path.join(npmDir, 'install.js')), false);
  assert.deepEqual(
    Object.keys(pkg.optionalDependencies).sort(),
    Object.values(PLATFORM_PACKAGES).sort()
  );
  for (const [name, version] of Object.entries(pkg.optionalDependencies)) {
    assert.equal(version, pkg.version, `${name} must be pinned to ${pkg.version}`);
  }
  assert.ok(pkg.files.includes('bin/cli.js'));
  assert.ok(!pkg.files.includes('install.js'));
  assert.ok(!pkg.files.includes('SHA256SUMS'));
});

test('resolveBinaryPath maps all four supported platforms', () => {
  for (const [key, pkgName] of Object.entries(PLATFORM_PACKAGES)) {
    const [platform, arch] = key.split('-');
    const seen = [];
    const resolved = resolveBinaryPath(platform, arch, (spec) => {
      seen.push(spec);
      return `/fake/node_modules/${spec}`;
    });
    assert.deepEqual(seen, [`${pkgName}/bin/clickhousectl`]);
    assert.equal(resolved, `/fake/node_modules/${pkgName}/bin/clickhousectl`);
  }
});

test('resolveBinaryPath rejects unsupported platform/arch', () => {
  assert.throws(
    () => resolveBinaryPath('win32', 'x64', () => '/unused'),
    /unsupported platform\/arch "win32-x64"/
  );
});

test('resolveBinaryPath surfaces missing optional dependency with package name', () => {
  assert.throws(
    () =>
      resolveBinaryPath('linux', 'x64', () => {
        const err = new Error('Cannot find module');
        err.code = 'MODULE_NOT_FOUND';
        throw err;
      }),
    /clickhousectl-linux-x64/
  );
});

test('cli shim spawns platform binary with args, exit code, and CLICKHOUSECTL_INSTALL_CHANNEL=npm', () => {
  const dir = makeTempDir();
  try {
    const stagedCli = stageInstalledPackage(
      dir,
      '#!/usr/bin/env node\n' +
        'console.log(JSON.stringify({ argv: process.argv.slice(2), channel: process.env.CLICKHOUSECTL_INSTALL_CHANNEL }));\n' +
        'process.exit(Number(process.env.TEST_EXIT_CODE || 0));\n'
    );

    const ok = spawnSync(process.execPath, [stagedCli, '--version', 'extra'], {
      encoding: 'utf8',
    });
    assert.equal(ok.status, 0, ok.stderr);
    assert.deepEqual(JSON.parse(ok.stdout), {
      argv: ['--version', 'extra'],
      channel: 'npm',
    });

    const fail = spawnSync(process.execPath, [stagedCli], {
      encoding: 'utf8',
      env: { ...process.env, TEST_EXIT_CODE: '4' },
    });
    assert.equal(fail.status, 4);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test('cli shim exits 1 and names missing package when optional dependency is absent', () => {
  const dir = makeTempDir();
  try {
    const stagedCli = stageInstalledPackage(dir, null);
    const res = spawnSync(process.execPath, [stagedCli, '--version'], {
      encoding: 'utf8',
    });
    assert.equal(res.status, 1);
    const expectedPkg = PLATFORM_PACKAGES[`${process.platform}-${process.arch}`];
    assert.match(res.stderr, new RegExp(expectedPkg));
    assert.match(res.stderr, /--omit=optional/);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test('cli shim forwards SIGTERM to child and exits by SIGTERM', async () => {
  const dir = makeTempDir();
  try {
    const stagedCli = stageInstalledPackage(
      dir,
      '#!/usr/bin/env node\n' +
        'process.once("SIGTERM", () => { console.log("child-got-sigterm"); process.kill(process.pid, "SIGTERM"); });\n' +
        'console.log("ready");\n' +
        'setInterval(() => {}, 1000);\n'
    );

    const child = spawn(process.execPath, [stagedCli], {
      stdio: ['ignore', 'pipe', 'pipe'],
    });

    let stdout = '';
    await new Promise((resolve, reject) => {
      child.stdout.on('data', (chunk) => {
        stdout += chunk.toString('utf8');
        if (stdout.includes('ready')) {
          resolve();
        }
      });
      child.on('error', reject);
      child.on('exit', (code, signal) => reject(new Error(`exited early: ${code}/${signal}`)));
    });

    child.kill('SIGTERM');

    const { code, signal } = await new Promise((resolve) => {
      child.on('exit', (c, s) => resolve({ code: c, signal: s }));
    });
    assert.match(stdout, /child-got-sigterm/);
    assert.equal(signal, 'SIGTERM');
    assert.equal(code, null);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test('cli shim ignores SIGINT so child controls exit status', async () => {
  const dir = makeTempDir();
  try {
    const stagedCli = stageInstalledPackage(
      dir,
      '#!/usr/bin/env node\n' +
        'process.on("SIGINT", () => {});\n' +
        'console.log("ready");\n' +
        'setTimeout(() => { console.log("child-finished"); process.exit(0); }, 250);\n'
    );

    const child = spawn(process.execPath, [stagedCli], {
      stdio: ['ignore', 'pipe', 'pipe'],
    });

    let stdout = '';
    await new Promise((resolve, reject) => {
      child.stdout.on('data', (chunk) => {
        stdout += chunk.toString('utf8');
        if (stdout.includes('ready')) {
          resolve();
        }
      });
      child.on('error', reject);
    });

    child.kill('SIGINT');

    const { code, signal } = await new Promise((resolve) => {
      child.on('exit', (c, s) => resolve({ code: c, signal: s }));
    });
    assert.match(stdout, /child-finished/);
    assert.equal(signal, null);
    assert.equal(code, 0);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test('npm pack includes bin/cli.js (0755) and excludes tests and removed postinstall files', () => {
  const readmePath = path.join(npmDir, 'README.md');
  const hadReadme = fs.existsSync(readmePath);
  try {
    const res = spawnSync('npm', ['pack', '--dry-run', '--json'], {
      cwd: npmDir,
      encoding: 'utf8',
    });
    assert.equal(res.status, 0, res.stderr);
    const jsonStart = res.stdout.indexOf('[');
    assert.notEqual(jsonStart, -1, `expected JSON array in stdout, got: ${res.stdout}`);
    const [packInfo] = JSON.parse(res.stdout.slice(jsonStart));
    const filesByPath = new Map(packInfo.files.map((f) => [f.path, f]));

    assert.ok(filesByPath.has('bin/cli.js'), 'bin/cli.js must be packed');
    assert.equal(filesByPath.get('bin/cli.js').mode & 0o777, 0o755);
    assert.ok(filesByPath.has('package.json'), 'package.json must be packed');
    assert.ok(filesByPath.has('README.md'), 'README.md must be packed');
    assert.equal(filesByPath.has('install.js'), false);
    assert.equal(filesByPath.has('SHA256SUMS'), false);
    for (const filePath of filesByPath.keys()) {
      assert.ok(!filePath.startsWith('test/'), `unexpected test file in tarball: ${filePath}`);
    }
  } finally {
    if (!hadReadme) {
      fs.rmSync(readmePath, { force: true });
    }
  }
});
