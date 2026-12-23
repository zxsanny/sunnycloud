// AZ-3947 browser legs on the web harness, against the real api, worker and decoders: IT-16-2 file-browser half,
// FT-N-11 and FT-P-39 (AC-2: the DS-17 hostile files are a download only, run nothing and are never put in an image,
// frame or media element; the image controls open inline), AC-3 (a file named `x.png` that the server types as HTML
// is a download only) and ST-16-1 for the transfers panel and the app notices (AC-4). The listing half of ST-16-1 is
// files-browse.spec.ts; the share-link halves are E-26/c13's. ST-16-2 (AC-5) is render-storage.spec.ts.
import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { randomBytes } from 'node:crypto';
import type { Locator, Page } from '@playwright/test';
import {
  createFolderInUi,
  entry,
  filesRegion,
  notice,
  openFreshFolder,
  serverListing,
} from './harness/app';
import { settings } from './harness/env';
import { expect, origin, test } from './harness/fixtures';
import { renderMode } from '../../src/lib/files/renderMode';
import { opensInEditor } from '../../src/lib/files/textFile';

/** A real upload on the stack: staging, commit, then the pushed change of the open folder. */
const JOB = { timeout: 60_000 };
/** A video's poster: a job on the worker's video lane, then the pushed ready state. */
const POSTER_JOB = { timeout: 180_000 };
/** A 2 s 1280x720 H.264 clip with its index at the front, from `tests/tools/gen_media.py`. */
const VIDEO_NAME = 'clip-compliant-front.mp4';
const CREATE = { method: 'POST', path: '/api/v1/nodes' };
const CHILDREN = {
  method: 'GET',
  path: (p: string) => /^\/api\/v1\/nodes\/[^/]+\/children$/.test(p),
};

interface Upload {
  name: string;
  bytes: Buffer;
  /** The media type the server must give it: it types an upload by its head bytes only (03 `sniff.rs`). */
  media: string | null;
}

// --- Test files: DS-17 (`gen_hostile.py` shapes, as 03's `security_content.rs`), each marked so a run is seen. --

/** What every hostile script does if it ever runs in the page. */
const RUN = 'window.__hostileRan=(window.__hostileRan||0)+1';

function hostileSet(): Upload[] {
  // A random tail makes each content new to the stack.
  const tail = randomBytes(6).toString('hex');
  const page = `<!DOCTYPE html><html><body><script>${RUN}</script>${tail}</body></html>`;
  const text = (value: string) => Buffer.from(value, 'utf8');
  return [
    { name: 'page.html', bytes: text(page), media: 'text/html' },
    {
      name: 'drawing.svg',
      bytes: text(
        `<svg xmlns="http://www.w3.org/2000/svg"><script>${RUN}</script><!--${tail}--></svg>`,
      ),
      media: null,
    },
    {
      name: 'onload.svg',
      bytes: text(`<svg xmlns="http://www.w3.org/2000/svg" onload="${RUN}"><!--${tail}--></svg>`),
      media: null,
    },
    {
      name: 'note.xml',
      bytes: text(`<?xml version="1.0"?><note><to>${tail}</to></note>`),
      media: null,
    },
    { name: 'app.js', bytes: text(`${RUN};// ${tail}\n`), media: null },
    {
      name: 'doc.pdf',
      bytes: text(`%PDF-1.7\n1 0 obj<</Type/Catalog>>endobj\ntrailer<<>>\n%${tail}\n%%EOF\n`),
      media: 'application/pdf',
    },
    {
      name: 'polyglot.gif',
      bytes: Buffer.concat([
        Buffer.from('GIF89a/*\x00\x00\x00\x00*/=1;', 'latin1'),
        text(`<html><body><script>${RUN}</script>${tail}</body></html>`),
      ]),
      media: 'text/html',
    },
    // AC-3: the name says image, the bytes are HTML; the server's type decides.
    { name: 'x.png', bytes: text(page), media: 'text/html' },
  ];
}

/** DS-17 positive controls: the smallest heads of each image type (as `security_content.rs`). */
function controlSet(): Upload[] {
  const bytes = (value: string) => Buffer.from(value, 'latin1');
  return [
    {
      name: 'control.jpg',
      bytes: bytes('\xff\xd8\xff\xe0\x00\x10JFIF\x00\x01\x01\x00\x00\x01\x00\x01\x00\x00\xff\xd9'),
      media: 'image/jpeg',
    },
    {
      name: 'control.png',
      bytes: bytes(
        '\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR\x00\x00\x00\x01\x00\x00\x00\x01\x08\x06\x00\x00\x00',
      ),
      media: 'image/png',
    },
    {
      name: 'control.webp',
      bytes: bytes(
        'RIFF\x1a\x00\x00\x00WEBPVP8L\x0d\x00\x00\x00\x2f\x00\x00\x00\x10\x07\x10\x11\x11\x88\x88\xfe\x07\x00',
      ),
      media: 'image/webp',
    },
    {
      name: 'control.gif',
      bytes: bytes(
        'GIF89a\x01\x00\x01\x00\x80\x00\x00\xff\xff\xff\x00\x00\x00!\xf9\x04\x01\x00\x00\x00\x00,\x00\x00\x00\x00\x01\x00\x01\x00\x00\x02\x02D\x01\x00;',
      ),
      media: 'image/gif',
    },
  ];
}

// --- Page helpers. ---------------------------------------------------------------------------------------------

/** The page's upload picker given the files at once. */
async function pick(page: Page, files: Upload[]): Promise<void> {
  await filesRegion(page)
    .getByLabel('Choose files to upload')
    .setInputFiles(
      files.map((file) => ({
        name: file.name,
        mimeType: 'application/octet-stream',
        buffer: file.bytes,
      })),
    );
}

/** The list row of an entry (rows outside the rendered window are not in the DOM). */
function rowOf(page: Page, name: string): Locator {
  return filesRegion(page)
    .getByRole('row')
    .filter({ has: page.getByTitle(name, { exact: true }) });
}

/** The transfers panel row of a job, by its name. */
function panelRow(page: Page, name: string): Locator {
  return page
    .getByRole('complementary', { name: /^Transfers/ })
    .getByRole('listitem')
    .filter({ has: page.getByText(name, { exact: true }) });
}

/** Counts `alert` calls and dialogs: a hostile name or text that ran as markup would call it. */
async function watchScripts(page: Page) {
  await page.addInitScript(() => {
    const flag = window as unknown as { __alerts: number };
    flag.__alerts = 0;
    window.alert = () => {
      flag.__alerts += 1;
    };
  });
  let dialogs = 0;
  page.on('dialog', (dialog) => {
    dialogs += 1;
    void dialog.dismiss();
  });
  return {
    async ran() {
      const counted = await page.evaluate(() => {
        const flags = window as unknown as { __alerts?: number; __hostileRan?: number };
        return { alerts: flags.__alerts ?? 0, hostile: flags.__hostileRan ?? 0 };
      });
      return { ...counted, dialogs };
    },
  };
}

// --- Cases. ------------------------------------------------------------------------------------------------------

test('IT-16-2 file-browser half, FT-N-11, FT-P-39 (AC-2, AC-3) @webkit: hostile files are a download only and run nothing, image controls open inline', async ({
  page,
  account,
  logs,
  downloads,
}) => {
  test.setTimeout(240_000);
  // Arrange
  const scripts = await watchScripts(page);
  await account.signIn(page);
  const folder = await openFreshFolder(page, 'hostile');
  const hostile = hostileSet();
  const controls = controlSet();
  const all = [...hostile, ...controls];
  await pick(page, all);
  await expect.poll(async () => (await serverListing(page, folder)).length, JOB).toBe(all.length);
  const byName = new Map((await serverListing(page, folder)).map((node) => [node.name, node]));
  const idOf = (file: Upload) => byName.get(file.name)?.node_id ?? '';
  // The server typed each file as DS-17 expects (the page's input), before the page is judged.
  expect(
    Object.fromEntries(all.map((f) => [f.name, byName.get(f.name)?.media_type ?? null])),
  ).toEqual(Object.fromEntries(all.map((f) => [f.name, f.media])));
  for (const file of all) await expect(rowOf(page, file.name)).toHaveCount(1, JOB);

  // Act and Assert (per file): a double click opens the source of a page, a drawing or a script as text in the editor
  // (AZ-4770), and any other hostile file in the viewer (AZ-4701) with no preview. Both offer the bytes as a download,
  // and neither renders anything.
  for (const file of hostile) {
    await entry(page, file.name).dblclick();
    const dialog = page.getByRole('dialog', { name: file.name, exact: true });
    await expect(
      opensInEditor({ name: file.name, media_type: file.media })
        ? dialog.getByRole('textbox', { name: `Text of ${file.name}` })
        : dialog.getByText('No preview is available for this file. Download it to open it.'),
    ).toBeVisible();
    await expect(dialog.locator('img, video, iframe, object, embed')).toHaveCount(0);
    const link = dialog.getByRole('link', { name: 'Download' });
    await expect(link).toHaveAttribute('download', file.name);
    await expect(link).toHaveAttribute('href', `/api/v1/nodes/${idOf(file)}/content`);
    const download = page.waitForEvent('download');
    await link.click();
    const saved = await downloads.save(await download);
    expect(readFileSync(saved).equals(file.bytes), `${file.name}: the saved bytes`).toBe(true);
    await dialog.getByRole('button', { name: 'Close' }).click();
    await expect(dialog).toHaveCount(0);
  }
  // Each image control opens in the viewer as an image of its own content or of its server-made preview.
  for (const file of controls) {
    await entry(page, file.name).dblclick();
    const viewer = page.getByRole('dialog', { name: file.name, exact: true });
    await expect(viewer.locator('img')).toHaveAttribute(
      'src',
      new RegExp(`^/api/v1/nodes/${idOf(file)}/(content|thumbnail\\?size=preview)$`),
    );
    await viewer.getByRole('button', { name: 'Close' }).click();
    await expect(viewer).toHaveCount(0);
  }

  // Assert (whole run): the DOM observer of the harness saw every element of the app's documents.
  const hostileIds = hostile.map(idOf);
  const added = logs.dom.filter((d) => d.documentURI.startsWith(origin));
  expect(added.filter((d) => hostileIds.some((id) => d.src.includes(id)))).toEqual([]);
  expect(added.filter((d) => d.tag !== 'img' || d.srcdoc)).toEqual([]);
  expect(
    controls.every((file) => added.some((d) => d.src.includes(idOf(file)))),
    'the observer saw the controls inline',
  ).toBe(true);
  expect(await scripts.ran()).toEqual({ alerts: 0, hostile: 0, dialogs: 0 });
  expect(logs.csp.filter((v) => v.documentURI.startsWith(origin))).toEqual([]);
  expect(logs.pageErrors).toEqual([]);
});

test('FT-P-39 MP4 control (AC-2) @webkit: a decoder-readable MP4 opens inline as a player with its server-made poster frame', async ({
  page,
  account,
  logs,
}) => {
  test.setTimeout(300_000);
  // Arrange: the web profile's media set (tests/run.sh runs tests/tools/gen_media.py into the results directory).
  const clip = join(settings.resultsDir, 'media', VIDEO_NAME);
  expect(existsSync(clip), `the media set of the web profile: ${clip}`).toBe(true);
  const scripts = await watchScripts(page);
  await account.signIn(page);
  const folder = await openFreshFolder(page, 'video');

  // Act: the upload, its poster made by the worker and pushed as a ready state, then the open action.
  await filesRegion(page).getByLabel('Choose files to upload').setInputFiles(clip);
  await expect.poll(async () => (await serverListing(page, folder)).length, JOB).toBe(1);
  const [video] = await serverListing(page, folder);
  const poster = `/api/v1/nodes/${video?.node_id ?? ''}/thumbnail?size=small`;
  await expect(rowOf(page, VIDEO_NAME).locator('img')).toHaveAttribute('src', poster, POSTER_JOB);
  await entry(page, VIDEO_NAME).dblclick();
  const viewer = page.getByRole('dialog', { name: VIDEO_NAME, exact: true });

  // Assert: inline by the server's type, played in the app's own player (AZ-4633) with the poster frame; the player
  // reads the server's MP4 or the original; no frame or object element anywhere.
  const id = video?.node_id ?? '';
  expect(video?.media_type).toBe('video/mp4');
  expect(renderMode(video?.media_type)).toBe('inline');
  const player = viewer.locator('video');
  await expect(player).toHaveAttribute('poster', poster);
  await expect(player).toHaveAttribute(
    'src',
    new RegExp(`^/api/v1/nodes/${id}/(transcode|content)$`),
  );
  const added = logs.dom.filter((d) => d.documentURI.startsWith(origin));
  expect(added.filter((d) => !['img', 'video'].includes(d.tag) || d.srcdoc)).toEqual([]);
  expect(
    added.some((d) => d.tag === 'video' && d.src.includes(id)),
    'the observer saw the player inline',
  ).toBe(true);
  expect(await scripts.ran()).toEqual({ alerts: 0, hostile: 0, dialogs: 0 });
  expect(logs.csp.filter((v) => v.documentURI.startsWith(origin))).toEqual([]);
  expect(logs.pageErrors).toEqual([]);
});

test('ST-16-1 transfers panel and app notices (AC-4) @webkit: hostile names and server texts render as text, 0 scripts run', async ({
  page,
  account,
  faults,
  logs,
}) => {
  test.setTimeout(180_000);
  // Arrange
  const scripts = await watchScripts(page);
  await account.signIn(page);
  const folder = await openFreshFolder(page, 'texts');
  const head = '<img src=x onerror=alert(1)>';
  const names = [
    `${head}.txt`,
    '"><svg onload=alert(1)>.txt',
    `${head}${'n'.repeat(255 - head.length - 4)}.txt`,
  ];
  // The server refuses bidi control characters in names (shared names rule); the panel still shows the local name.
  const bidi = 'invoice\u202Etxt.exe';
  const requestId = `${head}\u202Er-9`;
  const title = `${head}"><script>alert(2)</script>\u202Eexe.txt`;
  const files = names.map((name) => ({ name, bytes: Buffer.from(`${name}\n`), media: null }));

  // Act: one pick per file. A pick of several files is one selection row ("3 files", transfer_service 1.1.0), so
  // only a single-file pick has a row that carries the file's name; each waits for the commit before the next.
  for (const [at, file] of files.entries()) {
    await pick(page, [file]);
    await expect.poll(async () => (await serverListing(page, folder)).length, JOB).toBe(at + 1);
  }
  await pick(page, [{ name: bidi, bytes: Buffer.from('bidi\n'), media: null }]);

  // Assert: panel and listing
  expect(names[2]).toHaveLength(255);
  for (const name of names) {
    const shown = panelRow(page, name).getByTitle(name, { exact: true });
    await expect(shown).toHaveText(name, JOB);
    await expect(entry(page, name).getByTitle(name, { exact: true })).toHaveText(name, JOB);
  }
  await expect(panelRow(page, bidi)).toContainText(
    'Not uploaded: This file name is not allowed.',
    JOB,
  );
  await expect(panelRow(page, bidi).getByTitle(bidi, { exact: true })).toHaveText(bidi);

  // Act: a server fault whose reference is hostile (the 500 notice shows it), then an upgrade answer whose server
  // text is hostile (the 426 notice quotes it); after a 426 the app sends nothing more, so it comes last.
  await faults.answer(
    CREATE,
    { status: 500, code: 'internal', title: 'Internal error', request_id: requestId },
    {},
    1,
  );
  await createFolderInUi(page, 'after-500');
  await expect(notice(page, 'Something went wrong on the server.')).toBeVisible();
  await expect(page.getByText(requestId, { exact: true })).toBeVisible();
  await faults.answer(CHILDREN, {
    status: 426,
    code: 'upgrade_required',
    title,
    min_version: '99.0.0',
  });
  await page.reload();

  // Assert: notices
  await expect(notice(page, 'A newer version of sunnycloud is required.')).toBeVisible();
  await expect(page.getByText(`${title}. Reload the page to update the web app.`)).toBeVisible();
  await expect(page.locator('img[src="x"], svg[onload], script:not([src])')).toHaveCount(0);
  expect(await scripts.ran()).toEqual({ alerts: 0, hostile: 0, dialogs: 0 });
  expect(logs.csp.filter((v) => v.documentURI.startsWith(origin))).toEqual([]);
  expect(logs.pageErrors).toEqual([]);
});
