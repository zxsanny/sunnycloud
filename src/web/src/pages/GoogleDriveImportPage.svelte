<script lang="ts">
  import { onMount } from 'svelte';
  import {
    api,
    type ApiError,
    type GoogleDriveConnection,
    type GoogleDriveImportAction,
    type GoogleDriveImportStart,
    type Result,
  } from '$lib/api';
  import { isFollowableUrl } from '$lib/auth';
  import type { DriveImportFrame } from '$lib/realtime';
  import { followExternal, navigate, route } from '$lib/router';
  import { Banner, Button, Skeleton } from '$lib/ui';
  import { realtime } from '../app/realtime';
  import AppShell from './AppShell.svelte';
  import SectionError from './account/SectionError.svelte';
  import ChooseCard from './import/ChooseCard.svelte';
  import ConnectionCard from './import/ConnectionCard.svelte';
  import DoneCard from './import/DoneCard.svelte';
  import ProgressCard from './import/ProgressCard.svelte';
  import SkippedList from './import/SkippedList.svelte';
  import {
    actionsOf,
    callbackOutcome,
    failureText,
    fromFrame,
    fromRun,
    pageState,
    type Action,
    type Notice,
    type PageState,
    type RunView,
  } from './import/view';

  /** Google's callback lands here (11's `DRIVE_ROUTE`). */
  const PAGE = '/imports/google-drive';
  const NOT_CONNECTED: GoogleDriveConnection = {
    state: 'not_connected',
    google_email: null,
    connected_at: null,
  };

  let featureOff = $state(false);
  let connection = $state<GoogleDriveConnection | null>(null);
  let loadError = $state<ApiError | null>(null);
  let run = $state<RunView | null>(null);
  let choosing = $state(false);
  let notice = $state<Notice | null>(null);
  let busy = $state<Action | null>(null);
  let actionError = $state<ApiError | null>(null);
  /** The run could not be read (anything but "no run yet"): the page offers nothing that could clash with one. */
  let runError = $state<ApiError | null>(null);
  /** The server sent an authorization address the page does not follow. */
  let refused = $state(false);

  /** The states whose cards are about a run, so its skipped files are listed under them. */
  const SHOWS_RUN: PageState[] = ['planning', 'running', 'paused', 'done', 'connected'];

  const shown = $derived(pageState({ featureOff, connection, run, choosing }));
  const actions = $derived(actionsOf(shown, run));
  const outcome = $derived.by(() => {
    if (run?.state === 'failed') return failureText(run);
    if (run?.state === 'cancelled')
      return 'The last import was stopped. The files copied so far stay; the same import copies only the rest.';
    return null;
  });

  async function loadConnection() {
    loadError = null;
    const result = await api.getGoogleDriveConnection();
    if (result.ok) connection = result.value;
    else if (result.error.code === 'feature_off') featureOff = true;
    else loadError = result.error;
  }

  /** Frames heard so far: an answer to a request sent before the last frame is older than that frame. */
  let frames = 0;

  /** The run of an answer, unless a frame came while it was on its way: that frame is the newer picture. */
  function answered(view: RunView | null, sentAt: number) {
    if (frames === sentAt) run = view;
  }

  /** The first picture of the run; from then on the pushed frames replace it. */
  async function loadRun() {
    const sentAt = frames;
    const result = await api.getGoogleDriveRunsCurrent();
    if (result.ok) {
      runError = null;
      answered(fromRun(result.value), sentAt);
    } else if (result.error.status !== 404) {
      runError = result.error;
    } else if (result.error.code !== 'feature_off') {
      runError = null;
      answered(null, sentAt);
    }
  }

  function pushed(frame: DriveImportFrame) {
    frames += 1;
    run = fromFrame(frame);
    runError = null;
    // A run under way (started in another tab, say) replaces the form, which must not come back when it ends.
    if (frame.state === 'planning' || frame.state === 'running' || frame.state === 'paused') {
      choosing = false;
    }
  }

  /** One call at a time; a refusal is shown above the cards and leaves the page as it was. */
  async function act<T>(action: Action, call: () => Promise<Result<T>>): Promise<T | null> {
    busy = action;
    actionError = null;
    const result = await call();
    busy = null;
    if (!result.ok) {
      actionError = result.error;
      return null;
    }
    return result.value;
  }

  async function connect() {
    const action = shown === 'reconnect-needed' ? 'reconnect' : 'connect';
    busy = action;
    actionError = null;
    refused = false;
    const result = await api.postGoogleDriveConnection();
    if (result.ok && isFollowableUrl(result.value.authorization_url)) {
      followExternal(result.value.authorization_url);
      return;
    }
    busy = null;
    if (result.ok) refused = true;
    else actionError = result.error;
  }

  async function disconnect() {
    const done = await act('disconnect', async () => {
      const result = await api.deleteGoogleDriveConnection();
      return result.ok ? { ok: true as const, value: true } : result;
    });
    if (done !== null) {
      connection = NOT_CONNECTED;
      choosing = false;
    }
  }

  async function start(choices: GoogleDriveImportStart) {
    const sentAt = frames;
    const started = await act('start', () => api.postGoogleDriveRun(choices));
    if (started !== null) {
      answered(fromRun(started), sentAt);
      choosing = false;
    }
  }

  async function steer(action: Action, wire: GoogleDriveImportAction) {
    const sentAt = frames;
    const changed = await act(action, () => api.patchGoogleDriveRunsCurrent(wire));
    if (changed !== null) answered(fromRun(changed), sentAt);
  }

  // The socket pushes a frame only when something changes, so the run is read again whenever the socket becomes
  // live: what changed while it was down (or before it first came up) is not missed. No timer asks the server.
  let wasLive = false;
  $effect(() => {
    const live = realtime.state === 'live';
    if (live && !wasLive) void loadRun();
    wasLive = live;
  });

  onMount(() => {
    notice = callbackOutcome(route.query);
    if (notice !== null) navigate(PAGE, { replace: true });
    realtime.start();
    realtime.followDriveImport(pushed);
    void Promise.all([loadConnection(), loadRun()]);
    return () => {
      realtime.followDriveImport(null);
      realtime.stop();
    };
  });
</script>

<AppShell>
  <div>
    <h1 class="text-h1">Import from Google Drive</h1>
    <p class="text-small text-ink-2">
      Copy your Google Drive into your files. Nothing is ever changed in Google Drive.
    </p>
  </div>
  {#if notice}
    <Banner variant={notice.variant}>
      <strong class="font-bold">{notice.title}</strong>
      {notice.text}
      {#snippet action()}
        <Button size="sm" onclick={() => (notice = null)}>Dismiss</Button>
      {/snippet}
    </Banner>
  {/if}
  {#if actionError}
    <SectionError what="That did not go through." error={actionError} />
  {/if}
  {#if refused}
    <Banner variant="danger">
      <strong class="font-bold">Google Drive could not be connected.</strong> The server sent an address
      the app does not follow.
    </Banner>
  {/if}
  <div class="flex max-w-[720px] flex-col gap-6">
    {#if shown === 'feature-off'}
      <Banner variant="info">
        <strong class="font-bold">Google Drive import is not turned on.</strong>
        The owner of this server has not set it up. Ask them to turn it on.
      </Banner>
    {:else if loadError}
      <SectionError
        what="Google Drive could not be loaded."
        error={loadError}
        onretry={loadConnection}
      />
    {:else if connection === null}
      <Skeleton class="h-32" />
    {:else}
      <ConnectionCard {connection} {actions} {busy} onconnect={connect} ondisconnect={disconnect} />
      {#if runError && shown !== 'not-connected' && shown !== 'reconnect-needed'}
        <SectionError
          what="The Google Drive import could not be loaded."
          error={runError}
          onretry={loadRun}
        />
      {:else if (shown === 'planning' || shown === 'running' || shown === 'paused') && run}
        <ProgressCard {run} {actions} {busy} onact={(action) => void steer(action, action)} />
      {:else if shown === 'done' && run}
        <DoneCard
          {run}
          {actions}
          {busy}
          onsync={(on) => void steer('keep-in-sync', on ? 'sync_on' : 'sync_off')}
          onagain={() => (choosing = true)}
        />
      {:else if shown === 'connected' || shown === 'choosing'}
        <ChooseCard
          {actions}
          {busy}
          {outcome}
          onchoose={() => (choosing = true)}
          onback={() => (choosing = false)}
          onstart={start}
        />
      {/if}
      {#if run && run.skipped > 0 && SHOWS_RUN.includes(shown)}
        <SkippedList {run} />
      {/if}
    {/if}
  </div>
</AppShell>
