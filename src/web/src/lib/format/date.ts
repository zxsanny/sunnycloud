const FORMAT = new Intl.DateTimeFormat('en-GB', {
  day: 'numeric',
  month: 'short',
  year: 'numeric',
});

const WITH_TIME = new Intl.DateTimeFormat('en-GB', { dateStyle: 'medium', timeStyle: 'short' });

function written(format: Intl.DateTimeFormat, iso: string | null | undefined): string {
  if (!iso) return '';
  const at = new Date(iso);
  return Number.isNaN(at.getTime()) ? '' : format.format(at);
}

/** `30 Oct 2026` from an RFC 3339 time; an unreadable value gives an empty string. */
export function formatDate(iso: string | null | undefined): string {
  return written(FORMAT, iso);
}

/** `30 Oct 2026, 14:05` from an RFC 3339 time; an unreadable value gives an empty string. */
export function formatDateTime(iso: string | null | undefined): string {
  return written(WITH_TIME, iso);
}
