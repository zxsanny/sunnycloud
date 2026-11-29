import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { purgeActiveExcept, listedAccounts, waitPurged } from './accounts';
import { createCtl } from './ctl.mjs';
import { STATE_FILE, webDir, type HarnessState } from './env';

/**
 * Every test's account is purged at the end of the run: an account a failed test left active is purged here, then
 * the teardown waits until only the first admin is left in the operator's list.
 */
export default async function globalTeardown(): Promise<void> {
  const stateFile = join(webDir(), STATE_FILE);
  if (!existsSync(stateFile)) {
    console.log('[web] global teardown: the global setup did not finish, no account to check');
    return;
  }
  const state = JSON.parse(readFileSync(stateFile, 'utf8')) as HarnessState;
  const ctl = createCtl();
  const purged = await purgeActiveExcept(ctl, new Set([state.adminId]));
  if (purged.length > 0)
    console.log(`[web] global teardown: purged leftover accounts ${purged.join(', ')}`);
  const others = (await listedAccounts(ctl)).filter((id) => id !== state.adminId);
  const left = await waitPurged(ctl, others);
  if (left.length > 0)
    throw new Error(`accounts of the web run not purged at the end: ${left.join(', ')}`);
}
