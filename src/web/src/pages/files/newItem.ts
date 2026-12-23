import type { NodeView } from '$lib/api';
import { FolderNames } from '$lib/transfer';
import { blankDocx, blankXlsx } from './blankOffice';

/** What the menu of the empty space makes (AZ-4762). */
export type NewKind = 'folder' | 'text' | 'docx' | 'xlsx';

export interface NewFile {
  title: string;
  extension: string;
  blank: () => Promise<Blob>;
}

export const NEW_FILES: Record<Exclude<NewKind, 'folder'>, NewFile> = {
  text: { title: 'New Text Document', extension: '.txt', blank: async () => new Blob() },
  docx: { title: 'New Docx Document', extension: '.docx', blank: blankDocx },
  xlsx: { title: 'New Excel Document', extension: '.xlsx', blank: blankXlsx },
};

/** The name the dialog starts with: one that no loaded item has. */
export function startName({ title, extension }: NewFile, items: NodeView[]): string {
  const names = new FolderNames();
  for (const { name } of items) names.free(name, 'folder');
  return names.free(title + extension, 'file');
}

/** The typed name with the ending that lets a computer open the file; a text may have another one, such as `.md`. */
export function fileName(typed: string, extension: string): string {
  const has =
    extension === '.txt' ? /[^.]\.[^.\s]+$/.test(typed) : typed.toLowerCase().endsWith(extension);
  return has ? typed : typed + extension;
}
