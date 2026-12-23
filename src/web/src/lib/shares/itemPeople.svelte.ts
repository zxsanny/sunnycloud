import type { Api, ApiError, PersonList, ShareMemberList } from '$lib/api';
import { formatDate, formatDateTime } from '$lib/format';

export type Person = PersonList['items'][number];
export type ItemMember = ShareMemberList['items'][number];
export type Access = ItemMember['role'];

type PeopleApi = Pick<Api, 'getPeople' | 'getMembers' | 'putMember' | 'deleteMember'>;

function failureText(error: ApiError): string {
  if (error.status === 404) return 'This person or this item no longer exists.';
  if (error.status === 422 || error.status === 403) return 'This item cannot be shared.';
  return 'The change was not saved. Try again.';
}

/** Who has access to one file or folder, and the people it can be shared with, for the owner's dialog. */
export class ItemPeople {
  members = $state<ItemMember[]>([]);
  status = $state<'loading' | 'ready' | 'failed'>('loading');
  /** The answer to the last typed name, at most 20 people; null until the first answer. */
  found = $state<Person[] | null>(null);
  searchFailed = $state(false);
  /** The person whose access is being changed. */
  busy = $state<string | null>(null);
  failure = $state<string | null>(null);
  /** The person a vault was just shared with, and whether they were told by email; null when no email was due. */
  told = $state<{ name: string; emailed: boolean } | null>(null);

  /** The people of the last answer who have no access yet. */
  candidates = $derived(
    (this.found ?? []).filter((person) => !this.members.some((m) => m.member_id === person.id)),
  );

  private asked = 0;

  constructor(
    private readonly api: PeopleApi,
    private readonly nodeId: string,
  ) {}

  async load() {
    const result = await this.api.getMembers(this.nodeId);
    if (result.ok) this.members = result.value.items;
    this.status = result.ok ? 'ready' : 'failed';
  }

  /** An answer that comes after a newer question is dropped. */
  async find(name: string) {
    this.asked += 1;
    const question = this.asked;
    const result = await this.api.getPeople(name);
    if (question !== this.asked) return;
    this.searchFailed = !result.ok;
    if (result.ok) this.found = result.value.items;
  }

  /**
   * `joined 3 Dec 2026`, for a person whose name another account has too; null for everybody else. Two of one name who
   * joined on the same day are shown with the time.
   */
  joined(one: Pick<Person, 'name' | 'joined_at'>): string | null {
    if (one.joined_at === null) return null;
    const day = formatDate(one.joined_at);
    const sameDay = [...this.members, ...(this.found ?? [])].some(
      (other) =>
        other.name.toLowerCase() === one.name.toLowerCase() &&
        other.joined_at !== one.joined_at &&
        formatDate(other.joined_at) === day,
    );
    return `joined ${sameDay ? formatDateTime(one.joined_at) : day}`;
  }

  /** Gives the person access, or changes the access they have. */
  share(personId: string, access: Access) {
    const name = this.candidates.find((person) => person.id === personId)?.name;
    return this.change(personId, async () => {
      const result = await this.api.putMember(this.nodeId, personId, access);
      if (result.ok && result.value.emailed !== null && name !== undefined)
        this.told = { name, emailed: result.value.emailed };
      return result;
    });
  }

  remove(personId: string) {
    return this.change(personId, () => this.api.deleteMember(this.nodeId, personId));
  }

  /** The list is read again after every change, so it shows what the server holds. */
  private async change(
    personId: string,
    send: () => Promise<{ ok: true } | { ok: false; error: ApiError }>,
  ) {
    if (this.busy !== null) return;
    this.busy = personId;
    this.failure = null;
    this.told = null;
    const result = await send();
    if (!result.ok) this.failure = failureText(result.error);
    await this.load();
    this.busy = null;
  }
}
