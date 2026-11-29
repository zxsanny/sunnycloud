// The e2e-ctl client of the web suites and of the Safari runner (plain ESM, no dependency, so the runner starts with
// plain `node` on the owner Mac). e2e-ctl is the host process of tests/tools/e2e-ctl: `POST /v1/actions/<name>` with a
// bearer token and a JSON body; one audit line per call in e2e-results/ctl-audit.log.
import { readFileSync } from 'node:fs';

const CALL_TIMEOUT_MS = 240_000;

/**
 * @param {{ url?: string, tokenFile?: string }} [options]
 */
export function createCtl(options = {}) {
  const url = (options.url ?? process.env.E2E_CTL_URL ?? '').replace(/\/$/, '');
  if (!url) throw new Error('harness misconfigured: E2E_CTL_URL is not set (tests/run.sh sets it)');
  const tokenFile = options.tokenFile ?? process.env.E2E_CTL_TOKEN_FILE ?? '/run/secrets/ctl_token';
  const token = readFileSync(tokenFile, 'utf8').trim();

  /** `{ status, body }` of one action, without throwing on a refusal. */
  async function tryCall(action, params = {}) {
    const answer = await fetch(`${url}/v1/actions/${action}`, {
      method: 'POST',
      headers: { Authorization: `Bearer ${token}`, 'Content-Type': 'application/json' },
      body: JSON.stringify(params),
      signal: AbortSignal.timeout(CALL_TIMEOUT_MS),
    });
    return { status: answer.status, body: await answer.json() };
  }

  /** The `result` of one action; any other status throws with the typed error. */
  async function call(action, params = {}) {
    const { status, body } = await tryCall(action, params);
    if (status !== 200) {
      throw new Error(
        `e2e-ctl ${action} ${JSON.stringify(params)}: ${status} ${JSON.stringify(body).slice(0, 400)}`,
      );
    }
    return body.result;
  }

  /** Runs `sunnycloud <args>` in the api container: `{ exit_code, stdout, stderr, ... }`. */
  async function operator(...args) {
    return call('exec-operator', { args });
  }

  /** The one `token: ` value an operator command prints on stdout (setup token, invite). */
  async function operatorToken(...args) {
    const result = await operator(...args);
    if (result.exit_code !== 0)
      throw new Error(`${args.join(' ')}: exit ${result.exit_code}: ${result.stderr}`);
    const values = result.stdout
      .split('\n')
      .filter((line) => line.startsWith('token: '))
      .map((line) => line.slice('token: '.length).trim());
    if (values.length !== 1)
      throw new Error(`${args.join(' ')}: stdout has ${values.length} token lines`);
    return values[0];
  }

  /** `[status, body]` of the api's `/readyz` on its ops listener; `[0, {}]` while it has no address or listener. */
  async function ready() {
    const { status, body } = await tryCall('internal-http', { port: 9090, path: '/readyz' });
    if (status === 409) return [0, {}];
    if (status !== 200) throw new Error(`internal-http /readyz: ${status} ${JSON.stringify(body)}`);
    const answer = body.result;
    if (answer.connection !== 'open') return [0, {}];
    return [answer.status, JSON.parse(answer.body)];
  }

  /** Polls `/readyz` until 200 or the deadline; returns the last `[status, body]`. */
  async function waitReady(seconds) {
    const deadline = Date.now() + seconds * 1000;
    for (;;) {
      const seen = await ready();
      if (seen[0] === 200 || Date.now() >= deadline) return seen;
      await new Promise((resolve) => setTimeout(resolve, 1000));
    }
  }

  return { url, call, tryCall, operator, operatorToken, ready, waitReady };
}
