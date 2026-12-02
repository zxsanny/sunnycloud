// AZ-4421: the web bundle's client version comes from the api image's release version and a build fails when the two
// differ. The resolver is a pure function of the build environment; the last cases load vite.config.ts itself.
import { readFileSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';
import { isReleaseVersion, resolveWebVersion } from '../scripts/version.mjs';

// Vitest runs from the project root.
const root = process.cwd();
const PACKAGE_VERSION = '0.1.0';

describe('the web bundle version (AZ-4421)', () => {
  it('is the api image release version, not the package.json one', () => {
    // Act
    const version = resolveWebVersion({ IMAGE_VERSION: '1.4.2' }, PACKAGE_VERSION);

    // Assert
    expect(version).toBe('1.4.2');
  });

  it('is the package.json version outside the image build', () => {
    // Act
    const version = resolveWebVersion({}, PACKAGE_VERSION);

    // Assert
    expect(version).toBe(PACKAGE_VERSION);
  });

  it.each(['0.0.0-ci', '0.0.0-dev', 'dev', 'vite-fix', 'venv', ''])(
    'keeps the package.json version for the non-release image version "%s"',
    (image) => {
      // Act
      const version = resolveWebVersion({ IMAGE_VERSION: image }, PACKAGE_VERSION);

      // Assert
      expect(version).toBe(PACKAGE_VERSION);
    },
  );

  it.each(['v1.2.3', 'V1.2.3', 'v1.2', '1.2', '1.2.3.4', '01.2.3', '1.2.3-rc.1', '1.0.0+build'])(
    'fails the build for the release-looking image version "%s", naming it',
    (image) => {
      // Act
      const resolve = () => resolveWebVersion({ IMAGE_VERSION: image }, PACKAGE_VERSION);

      // Assert
      expect(resolve).toThrow(
        `VERSION "${image}" looks like a release but is not MAJOR.MINOR.PATCH`,
      );
    },
  );

  it('accepts an explicit WEB_VERSION equal to the release image version', () => {
    // Act
    const version = resolveWebVersion(
      { IMAGE_VERSION: '1.4.2', WEB_VERSION: '1.4.2' },
      PACKAGE_VERSION,
    );

    // Assert
    expect(version).toBe('1.4.2');
  });

  it('refuses a WEB_VERSION that differs from the release image version', () => {
    // Act
    const resolve = () =>
      resolveWebVersion({ IMAGE_VERSION: '1.4.2', WEB_VERSION: '1.4.1' }, PACKAGE_VERSION);

    // Assert
    expect(resolve).toThrow(/web version 1\.4\.1 .* differs from the api image's version 1\.4\.2/);
  });

  it('refuses a WEB_VERSION the server gate would refuse', () => {
    // Act
    const resolve = () => resolveWebVersion({ WEB_VERSION: '1.4' }, PACKAGE_VERSION);

    // Assert
    expect(resolve).toThrow(/WEB_VERSION "1\.4" is not MAJOR\.MINOR\.PATCH/);
  });

  it('recognises only the three-number form of the gate as a release version', () => {
    // Assert
    expect(['1.0.0', '0.12.3'].every(isReleaseVersion)).toBe(true);
    expect(['01.0.0', '1.0', '1.0.0-rc1', 'v1.0.0', ' 1.0.0'].some(isReleaseVersion)).toBe(false);
  });
});

describe('vite.config.ts', () => {
  /** The real config loaded in its own process, as `vite build` loads it, with `env` added to the build environment. */
  function loadConfig(env: Record<string, string>): string {
    return execFileSync(
      process.execPath,
      [
        '--eval',
        `import { loadConfigFromFile } from 'vite';
         const { config } = await loadConfigFromFile({ command: 'build', mode: 'production' }, 'vite.config.ts', process.cwd());
         process.stdout.write(config.define.__APP_VERSION__);`,
      ],
      {
        cwd: root,
        env: { ...process.env, NODE_ENV: 'production', IMAGE_VERSION: '', WEB_VERSION: '', ...env },
        stdio: ['ignore', 'pipe', 'pipe'],
        encoding: 'utf8',
        timeout: 60_000,
      },
    );
  }

  it('defines the client version from IMAGE_VERSION of a release image build', () => {
    // Act
    const defined = loadConfig({ IMAGE_VERSION: '2.5.1' });

    // Assert
    expect(JSON.parse(defined)).toBe('2.5.1');
  });

  it('defines the package.json version without an image version', () => {
    // Arrange
    const pkg = JSON.parse(readFileSync(join(root, 'package.json'), 'utf8')) as { version: string };

    // Act
    const defined = loadConfig({});

    // Assert
    expect(JSON.parse(defined)).toBe(pkg.version);
  });

  it('fails the build when VERSION is a release-looking text that is not MAJOR.MINOR.PATCH', () => {
    // Act
    const load = () => loadConfig({ IMAGE_VERSION: 'v1.2.3' });

    // Assert
    expect(load).toThrow(/VERSION "v1\.2\.3" looks like a release/);
  });

  it('fails the build when WEB_VERSION differs from the release image version', () => {
    // Act
    const load = () => loadConfig({ IMAGE_VERSION: '2.5.1', WEB_VERSION: '2.5.0' });

    // Assert
    expect(load).toThrow(/differs from the api image's version 2\.5\.1/);
  });
});
