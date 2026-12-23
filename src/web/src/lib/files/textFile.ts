import type { NodeView } from '$lib/api';
import { previewKind } from './preview';

// The server gives a text file no media type (it types by magic numbers), so the name decides. HTML, SVG, XML and
// JavaScript open as source: the editor shows their characters and never builds a page or an image of them (AC-47).
const TEXT_EXTENSIONS = new Set(
  (
    'txt text log md markdown rst csv tsv json jsonl yaml yml toml ini conf cfg properties env gitignore ' +
    'html htm xml svg js mjs cjs jsx css scss ts tsx svelte vue py rb php pl lua sh bash zsh ps1 bat cmd ' +
    'c h cc cpp hpp cs java kt swift go rs dart sql srt vtt diff patch'
  ).split(' '),
);

export const isWordFile = ({ name }: Pick<NodeView, 'name'>) => /\.docx$/i.test(name);

/**
 * Whether a click on the file opens the editor: a text extension, and nothing the viewer shows as an image or a
 * video. What the bytes really are is checked when it opens.
 */
export function opensInEditor(node: Pick<NodeView, 'name' | 'media_type'>): boolean {
  const dot = node.name.lastIndexOf('.');
  if (dot === -1 || previewKind(node.media_type) !== 'none') return false;
  if (isWordFile(node)) return true;
  return TEXT_EXTENSIONS.has(node.name.slice(dot + 1).toLowerCase());
}

const BOM = '\uFEFF';

/** A text as the editor holds it (LF only), and what has to be put back when it is written. */
export interface TextDocument {
  text: string;
  crlf: boolean;
  bom: boolean;
}

export function encodeText({ text, crlf, bom }: TextDocument): Blob {
  const lines = crlf ? text.replace(/\n/g, '\r\n') : text;
  return new Blob([bom ? BOM + lines : lines]);
}
