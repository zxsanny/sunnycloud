// The version the web bundle reports in `X-Sunnycloud-Client: web/<version>` (AZ-4421). The server's minimum-version
// gate (11 http_api, version/gate.rs) parses that value as strict MAJOR.MINOR.PATCH and refuses any other text, so the
// bundle must carry a release version of that shape.
//
// The api image's version is the VERSION build argument of deploy/docker/api.Dockerfile, handed to the web build as
// IMAGE_VERSION. A release build (VERSION is MAJOR.MINOR.PATCH) makes the bundle report exactly that version. The
// image builds of CI and `compose.dev.yml` use VERSION=0.0.0-ci / 0.0.0-dev / dev: no release, and the gate would
// refuse such a header, so those builds and every build outside the image keep the package.json version. A VERSION
// that looks like a release (starts with `v`, or is only dot-separated numbers) but is not MAJOR.MINOR.PATCH
// (`v1.2.3`, `1.2`, `1.2.3.4`, `01.2.3`) fails the build: it would silently ship the package.json 0.x while the server reports
// the raw value, and a `min_client_version` above 0.x would then answer the web app 426.
// WEB_VERSION is an explicit override of the bundle's version; next to a release IMAGE_VERSION it must be equal.

const SEMVER = /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/;

/** True for the shape the server's gate accepts: three decimal components, no sign, leading zero, pre-release or build part. */
export function isReleaseVersion(text) {
  return SEMVER.test(text);
}

/** The documented non-release forms: CI and dev builds keep package.json's version. */
const NON_RELEASE = /^0\.0\.0-(ci|dev)$/;

/** True for text meant as a release: an optional `v`, then two numeric components (`v1.2.3`, `1.2`, `1.2.3-rc.1`). */
function looksLikeRelease(text) {
  return !NON_RELEASE.test(text) && /^v?\d+\.\d+/i.test(text);
}

function given(value) {
  const text = value?.trim();
  return text === undefined || text === '' ? undefined : text;
}

/**
 * The version of the web bundle. `env` holds the optional IMAGE_VERSION (the api image's version) and WEB_VERSION;
 * `packageVersion` is the version of package.json. Throws when the bundle's version differs from a release image's
 * version, when an explicit WEB_VERSION is not a release version, or when the image's VERSION looks like a release but
 * is not MAJOR.MINOR.PATCH.
 */
export function resolveWebVersion(env, packageVersion) {
  const image = given(env.IMAGE_VERSION);
  const web = given(env.WEB_VERSION);
  if (web !== undefined && !isReleaseVersion(web)) {
    throw new Error(
      `WEB_VERSION "${web}" is not MAJOR.MINOR.PATCH, the only form the server's version gate accepts`,
    );
  }
  if (image !== undefined && !isReleaseVersion(image) && looksLikeRelease(image)) {
    throw new Error(
      `VERSION "${image}" looks like a release but is not MAJOR.MINOR.PATCH, the only form the server's version gate accepts`,
    );
  }
  if (image !== undefined && isReleaseVersion(image)) {
    if (web !== undefined && web !== image) {
      throw new Error(
        `The web version ${web} (WEB_VERSION) differs from the api image's version ${image} (VERSION)`,
      );
    }
    return image;
  }
  return web ?? packageVersion;
}
