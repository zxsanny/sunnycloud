import { notices } from '$lib/notices';
import { transfer } from '$lib/transfer';

/** A file picked on a row goes to that upload; files picked with the banner go only to the uploads they belong to. */
export function resumePicked(files: File[], id: string | null) {
  const [first, ...others] = files;
  if (id !== null && first) void transfer.resumeUpload(first, id);
  const { changed, unknown } =
    id === null
      ? transfer.resumeSame(files)
      : { changed: [], unknown: others.map((file) => file.name) };
  const tell = (key: string, title: string, text: string) =>
    notices.show({ key, variant: 'info', title, text, dismissible: true });
  if (changed.length > 0)
    tell(
      'resume-changed',
      'Not sent: the size or date differs from the stopped upload.',
      `${changed.join(', ')}. To upload a changed file from the start, use Select file on its row.`,
    );
  if (unknown.length > 0)
    tell('resume-unmatched', 'No stopped upload has that name.', unknown.join(', '));
}
