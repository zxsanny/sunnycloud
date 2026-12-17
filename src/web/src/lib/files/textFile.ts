import { treeOf, type Api, type NodeView } from '$lib/api';
import { previewKind } from './preview';

/** The most the editor opens and saves (AC-83): one staged upload carries it. */
export const MAX_EDIT_BYTES = 2 * 1024 * 1024;

// The server gives a text file no media type (it types by magic numbers), so the name decides. HTML, SVG, XML and
// JavaScript are left out on purpose: AC-47 treats them as active content, and a click only downloads them.
const TEXT_EXTENSIONS = new Set(
  (
    'txt text log md markdown rst csv tsv json jsonl yaml yml toml ini conf cfg properties env gitignore ' +
    'css scss ts tsx svelte vue py rb php pl lua sh bash zsh ps1 bat cmd ' +
    'c h cc cpp hpp cs java kt swift go rs dart sql srt vtt diff patch'
  ).split(' '),
);

/**
 * Whether a click on the file opens the editor: a text extension, and nothing the viewer shows as an image or a
 * video. What the bytes really are is checked when it opens.
 */
export function opensInEditor(node: Pick<NodeView, 'name' | 'media_type'>): boolean {
  const dot = node.name.lastIndexOf('.');
  if (dot === -1 || previewKind(node.media_type) !== 'none') return false;
  return TEXT_EXTENSIONS.has(node.name.slice(dot + 1).toLowerCase());
}

const BOM = '\uFEFF';

/** A text as the editor holds it (LF only), and what has to be put back when it is written. */
export interface TextDocument {
  text: string;
  crlf: boolean;
  bom: boolean;
}

/** Null when the bytes are not UTF-8 text: saving such a file from a text box would damage it. */
export function decodeText(bytes: Uint8Array): TextDocument | null {
  const bom = bytes[0] === 0xef && bytes[1] === 0xbb && bytes[2] === 0xbf;
  let raw: string;
  try {
    raw = new TextDecoder('utf-8', { fatal: true, ignoreBOM: true }).decode(
      bom ? bytes.subarray(3) : bytes,
    );
  } catch (cause) {
    if (cause instanceof TypeError) return null;
    throw cause;
  }
  if (raw.includes('\0')) return null;
  return { text: raw.replace(/\r\n?/g, '\n'), crlf: raw.includes('\r\n'), bom };
}

export function encodeText({ text, crlf, bom }: TextDocument): Blob {
  const lines = crlf ? text.replace(/\n/g, '\r\n') : text;
  return new Blob([bom ? BOM + lines : lines]);
}

export type OpenedText =
  | { ok: true; node: NodeView; revisionId: string; document: TextDocument }
  | { ok: false; reason: 'TooLarge' | 'NotText' | 'Failed' };

/**
 * Reads a file for editing. The bytes come from the very revision that a save will name as its base, so a change
 * made between the two requests cannot be overwritten unnoticed. `shareId`: the share that gives access to the file.
 */
export async function openText(
  api: Api,
  nodeId: string,
  shareId: string | null,
): Promise<OpenedText> {
  const found = await treeOf(api, shareId).getNode(nodeId);
  if (!found.ok) return { ok: false, reason: 'Failed' };
  const node = found.value;
  const revisionId = node.current_revision;
  const size = node.size;
  if (!revisionId || size === null || size === undefined) return { ok: false, reason: 'Failed' };
  if (size > MAX_EDIT_BYTES) return { ok: false, reason: 'TooLarge' };

  let bytes = new Uint8Array();
  if (size > 0) {
    const content = await api.getContentRange(
      { kind: 'revision', id: revisionId, shareId },
      0,
      size - 1,
    );
    if (!content.ok || !content.value.body) return { ok: false, reason: 'Failed' };
    try {
      bytes = new Uint8Array(await new Response(content.value.body).arrayBuffer());
    } catch (cause) {
      console.error('The file content stopped before its end.', cause);
      return { ok: false, reason: 'Failed' };
    }
    if (bytes.length !== size) return { ok: false, reason: 'Failed' };
  }
  const document = decodeText(bytes);
  if (!document) return { ok: false, reason: 'NotText' };
  return { ok: true, node, revisionId, document };
}
