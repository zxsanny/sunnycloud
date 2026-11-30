// AZ-3945 (amended 2026-11-20: pushed ThumbState frames replace the 2 s polling) browser legs on the web harness,
// against the real api, worker and decoders: IT-16-15 / FT-P-20 web half in the pushed form (AC-1, AC-2, AC-3),
// the pending look under reduced motion (AC-4) and "only thumbnail images are images" (AC-5), rows and grid tiles.
import { deflateSync } from 'node:zlib';
import { randomBytes } from 'node:crypto';
import type { Locator, Page, Route } from '@playwright/test';
import {
  createFolderInUi,
  entry,
  filesRegion,
  folderLoaded,
  openFilesPage,
  uploadInUi,
} from './harness/app';
import { expect, test } from './harness/fixtures';

const THUMB_SRC = /^\/api\/v1\/nodes\/[0-9a-f-]+\/thumbnail\?size=small$/;
const STATES_PATH = '/api/v1/thumbnail-states';
/** A real job on the stack's worker: commit, claim, decode, store, then the pushed frame. */
const JOB = { timeout: 60_000 };

// --- Test files. The server types an upload by its head bytes, never by name or declared type. ---------------

const CRC_TABLE = Array.from({ length: 256 }, (_, n) => {
  let c = n;
  for (let k = 0; k < 8; k += 1) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
  return c >>> 0;
});

function crc32(bytes: Buffer): number {
  let c = 0xffffffff;
  for (const byte of bytes) c = (CRC_TABLE[(c ^ byte) & 0xff] ?? 0) ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
}

function pngChunk(type: string, data: Buffer): Buffer {
  const length = Buffer.alloc(4);
  length.writeUInt32BE(data.length);
  const body = Buffer.concat([Buffer.from(type, 'ascii'), data]);
  const crc = Buffer.alloc(4);
  crc.writeUInt32BE(crc32(body));
  return Buffer.concat([length, body, crc]);
}

const PNG_SIGNATURE = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);

function pngHeader(side: number): Buffer {
  const header = Buffer.alloc(13);
  header.writeUInt32BE(side, 0);
  header.writeUInt32BE(side, 4);
  header[8] = 8; // bit depth
  header[9] = 2; // RGB; compression, filter and interlace stay 0
  return pngChunk('IHDR', header);
}

/** A valid 64x64 RGB PNG, a gradient with a random tint so its content hash is new to the stack. */
function realPng(): Buffer {
  const side = 64;
  const tint = randomBytes(1)[0] ?? 0;
  const rows: Buffer[] = [];
  for (let y = 0; y < side; y += 1) {
    const row = Buffer.alloc(1 + side * 3);
    for (let x = 0; x < side; x += 1) {
      row[1 + x * 3] = x * 4;
      row[2 + x * 3] = y * 4;
      row[3 + x * 3] = tint;
    }
    rows.push(row);
  }
  return Buffer.concat([
    PNG_SIGNATURE,
    pngHeader(side),
    pngChunk('IDAT', deflateSync(Buffer.concat(rows))),
    pngChunk('IEND', Buffer.alloc(0)),
  ]);
}

/**
 * Typed as a PNG by its head (the signature), but cut inside its IHDR chunk: the decoder cannot read the header and
 * answers Corrupt, a permanent failure (`src/decoder/tests/image_render.rs` "a truncated jpeg header is corrupt").
 * Damaged pixel data is not enough: libvips renders what it can read (a whole PNG with a random IDAT came out ready
 * and black in batch 150).
 */
function brokenPng(): Buffer {
  return Buffer.concat([PNG_SIGNATURE, pngHeader(64).subarray(0, 12)]);
}

const PDF = () => Buffer.from(`%PDF-1.7\n%${randomBytes(8).toString('hex')}\n%%EOF\n`, 'latin1');
/** HTML whose script would leave a mark if it ever ran in the page. */
const HTML = () =>
  Buffer.from(
    `<!doctype html><html><body><script>window.__thumbMark = 1</script>${randomBytes(8).toString('hex')}</body></html>`,
  );

// --- Page helpers. ---------------------------------------------------------------------------------------------

/** The list row of an entry (rows outside the rendered window are not in the DOM). */
function rowOf(page: Page, name: string): Locator {
  return filesRegion(page)
    .getByRole('row')
    .filter({ has: page.getByTitle(name, { exact: true }) });
}

/** The photo-grid tile of an entry. */
function tileOf(page: Page, name: string): Locator {
  return filesRegion(page)
    .getByRole('list', { name: 'Photo grid' })
    .getByRole('listitem')
    .filter({ has: page.getByTitle(name, { exact: true }) });
}

const live = (page: Page) => page.getByRole('status', { name: 'Live updates: Live' });

/** A fresh folder, opened, with the live channel subscribed (its Hello reload of the listing is done). */
async function freshFolder(page: Page): Promise<string> {
  await openFilesPage(page);
  const name = `thumbs-${Date.now()}`;
  await createFolderInUi(page, name);
  await entry(page, name).click();
  await folderLoaded(page);
  await expect(live(page)).toBeVisible();
  return page.url();
}

/** Counts the page's thumbnail-state requests and opened sockets (a reconnect may ask once, as its catch-up). */
function watchStateTraffic(page: Page) {
  const seen = { stateRequests: 0, sockets: 0 };
  page.on('request', (request) => {
    if (request.method() === 'POST' && new URL(request.url()).pathname === STATES_PATH) {
      seen.stateRequests += 1;
    }
  });
  page.on('websocket', () => {
    seen.sockets += 1;
  });
  return { snapshot: () => ({ ...seen }) };
}

async function expectNoPreview(where: Locator): Promise<void> {
  await expect(where.getByText('No preview', { exact: true })).toHaveCount(1, JOB);
  await expect(where.locator('img')).toHaveCount(0);
}

/** Every image of the files region comes from the thumbnail route; nothing is framed, played or embedded. */
async function expectOnlyThumbnailImages(page: Page): Promise<void> {
  // Read through the protocol, one element at a time: Firefox's page crashed on `evaluateAll` here (batch 150).
  const images = filesRegion(page).locator('img');
  const sources: string[] = [];
  for (let i = 0; i < (await images.count()); i += 1)
    sources.push((await images.nth(i).getAttribute('src')) ?? '');
  for (const source of sources) expect(source).toMatch(THUMB_SRC);
  await expect(page.locator('iframe, object, embed, video, audio')).toHaveCount(0);
  expect(await page.evaluate(() => '__thumbMark' in window)).toBe(false);
}

// --- Cases. ------------------------------------------------------------------------------------------------------

test('IT-16-15 pushed form (AC-1, AC-3, AC-5): states arrive without a request, placeholders, only thumbnail images', async ({
  page,
  account,
}) => {
  test.setTimeout(240_000);
  // Arrange
  await account.signIn(page);
  await freshFolder(page);
  const traffic = watchStateTraffic(page);
  const before = traffic.snapshot();

  // Act
  await uploadInUi(page, 'photo.png', realPng());
  await uploadInUi(page, 'broken.png', brokenPng());
  await uploadInUi(page, 'doc.pdf', PDF());
  await uploadInUi(page, 'page.html', HTML());

  // Assert: list rows, then grid tiles; the states came by frame, so no state request was made while they did.
  await expect(rowOf(page, 'photo.png').locator('img')).toHaveAttribute('src', THUMB_SRC, JOB);
  await expectNoPreview(rowOf(page, 'broken.png'));
  await expectNoPreview(rowOf(page, 'doc.pdf'));
  await expectNoPreview(rowOf(page, 'page.html'));
  await expectOnlyThumbnailImages(page);
  const after = traffic.snapshot();
  expect({
    stateRequests: after.stateRequests - before.stateRequests,
    sockets: after.sockets - before.sockets,
  }).toEqual({ stateRequests: 0, sockets: 0 });

  await page.getByRole('button', { name: 'Photo grid' }).click();
  await expect(tileOf(page, 'photo.png').locator('img')).toHaveAttribute('src', THUMB_SRC);
  await expectNoPreview(tileOf(page, 'broken.png'));
  await expectNoPreview(tileOf(page, 'doc.pdf'));
  await expectNoPreview(tileOf(page, 'page.html'));
  await expectOnlyThumbnailImages(page);
});

test('AC-4: the pending skeleton says "Preview pending" and its pulse stops under reduced motion, rows and tiles', async ({
  page,
  account,
}) => {
  test.setTimeout(180_000);
  // Arrange: a file with a ready thumbnail; the reopened page's state request is held, so the row stays in the
  // pending look until the real answer is let through (a delay only: the server's own answer is delivered).
  await account.signIn(page);
  await freshFolder(page);
  await uploadInUi(page, 'photo.png', realPng());
  await expect(rowOf(page, 'photo.png').locator('img')).toHaveAttribute('src', THUMB_SRC, JOB);
  // Released before the unroute: removing the pattern lets the browser side continue a paused request by itself,
  // so a later `route.continue()` of it fails with "Route is already handled!" (batch 150 run).
  const held: Route[] = [];
  let holding = true;
  await page.route(`**${STATES_PATH}`, async (route) => {
    if (holding) held.push(route);
    else await route.continue();
  });
  await page.reload();
  const row = rowOf(page, 'photo.png');
  await expect(row.getByText('Preview pending', { exact: true })).toHaveCount(1);

  // Act and Assert (only locator assertions while a request is held: Firefox crashes on an evaluate then)
  await expect(row.locator('img')).toHaveCount(0);
  await expect(row.locator('.animate-pulse-soft')).not.toHaveCSS('animation-name', 'none');
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await expect(row.locator('.animate-pulse-soft')).toHaveCSS('animation-name', 'none');

  await page.getByRole('button', { name: 'Photo grid' }).click();
  const tile = tileOf(page, 'photo.png');
  await expect(tile.getByText('Preview pending', { exact: true })).toHaveCount(1);
  await expect(tile.locator('.animate-pulse-soft')).toHaveCSS('animation-name', 'none');
  await page.emulateMedia({ reducedMotion: 'no-preference' });
  await expect(tile.locator('.animate-pulse-soft')).not.toHaveCSS('animation-name', 'none');

  // The held answer lets the ready state replace the skeleton in place, with no reload.
  await expect.poll(() => held.length).toBeGreaterThan(0);
  holding = false;
  for (const route of held.splice(0)) await route.continue();
  await page.unroute(`**${STATES_PATH}`);
  await expect(tile.locator('img')).toHaveAttribute('src', THUMB_SRC);
  await expect(tile.getByText('Preview pending', { exact: true })).toHaveCount(0);
});

test('AC-2 pushed form: a hidden tab sends no thumbnail-state request, applies a pushed state, asks nothing on return', async ({
  page,
  account,
}) => {
  test.setTimeout(240_000);
  // Arrange: the watched page's socket runs through a route that can drop ThumbState frames (type 0x22), so one
  // file stays pending across the return and a catch-up on return would have a hash to ask for (review F7).
  let dropThumbStates = false;
  let dropped = 0;
  let connections = 0;
  await page.routeWebSocket('**/api/v1/realtime', (socket) => {
    connections += 1;
    const server = socket.connectToServer();
    server.onMessage((message) => {
      if (dropThumbStates && typeof message !== 'string' && message[0] === 0x22) {
        dropped += 1;
        return;
      }
      socket.send(message);
    });
  });
  await account.signIn(page);
  const folderUrl = await freshFolder(page);
  const uploader = await page.context().newPage();
  await uploader.goto(folderUrl);
  await folderLoaded(uploader);
  const traffic = watchStateTraffic(page);
  const setVisibility = (state: 'visible' | 'hidden') =>
    page.evaluate((value) => {
      Object.defineProperty(document, 'visibilityState', { configurable: true, get: () => value });
      Object.defineProperty(document, 'hidden', {
        configurable: true,
        get: () => value === 'hidden',
      });
      document.dispatchEvent(new Event('visibilitychange'));
    }, state);
  await setVisibility('hidden');
  const before = traffic.snapshot();
  const connectionsBefore = connections;

  // Act: while hidden, one upload's pushed ready state is applied, and a second upload's frame is dropped.
  await uploadInUi(uploader, 'while-hidden.png', realPng());
  await expect(rowOf(page, 'while-hidden.png').locator('img')).toHaveAttribute(
    'src',
    THUMB_SRC,
    JOB,
  );
  dropThumbStates = true;
  await uploadInUi(uploader, 'kept-pending.png', realPng());
  await expect(rowOf(uploader, 'kept-pending.png').locator('img')).toHaveAttribute(
    'src',
    THUMB_SRC,
    JOB,
  );
  await expect.poll(() => dropped, JOB).toBeGreaterThan(0);
  dropThumbStates = false;
  await expect(
    rowOf(page, 'kept-pending.png').getByText('Preview pending', { exact: true }),
  ).toHaveCount(1);
  const whileHidden = traffic.snapshot();
  await setVisibility('visible');
  // A third upload after the return spans the time a return catch-up or a resumed poll would have used.
  await uploadInUi(uploader, 'after-return.png', realPng());
  await expect(rowOf(page, 'after-return.png').locator('img')).toHaveAttribute(
    'src',
    THUMB_SRC,
    JOB,
  );
  const afterReturn = traffic.snapshot();

  // Assert
  expect({
    hidden: whileHidden.stateRequests - before.stateRequests,
    afterReturn: afterReturn.stateRequests - before.stateRequests,
    reconnects: connections - connectionsBefore,
    keptPending: await rowOf(page, 'kept-pending.png')
      .getByText('Preview pending', { exact: true })
      .count(),
  }).toEqual({ hidden: 0, afterReturn: 0, reconnects: 0, keptPending: 1 });
  await uploader.close();
});
