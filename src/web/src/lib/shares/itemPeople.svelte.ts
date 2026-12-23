import type { Api, ApiError, PersonList, ShareMemberList } from '$lib/api';
import { formatDate, formatDateTime } from '$lib/format';

export type Person = PersonList['items'][number];
export type ItemMember = ShareMemberList['items'][number];
export type Access = ItemMember['role'];

/** A person with access to at least one of the items of the dialog. */
export interface Member extends Omit<ItemMember, 'role'> {
  /** Null when they may do different things with different items. */
  role: Access | null;
  /** To how many of the items they have access. */
  on: number;
}
/** What the dialog is about: one item, or several that are shared in one step. */
export type SharedItem = { node_id: string; name: string };

/** Requests at a time when there are many items. */
const LANES = 4;
const NAMES_SHOWN = 3;

type PeopleApi = Pick<Api, 'getPeople' | 'getMembers' | 'putMember' | 'deleteMember'>;

function failureText(error: ApiError): string {
  if (error.status === 404) return 'This person or this item no longer exists.';
  if (error.status === 422 || error.status === 403) return 'This item cannot be shared.';
  return 'The change was not saved. Try again.';
}

/** `each` in the order of `items`, a few at a time. */
async function inLanes<T, R>(items: readonly T[], each: (item: T) => Promise<R>): Promise<R[]> {
  const results: R[] = [];
  const next = items.entries();
  const lane = async () => {
    for (const [at, item] of next) results[at] = await each(item);
  };
  await Promise.all(Array.from({ length: LANES }, lane));
  return results;
}

function refusedText(refused: SharedItem[]): string {
  const names = refused.slice(0, NAMES_SHOWN).map((item) => item.name);
  const more = refused.length - names.length;
  return `Not saved for ${names.join(', ')}${more > 0 ? ` and ${more} more` : ''}. Try again.`;
}

/** Who has access to the items of the owner's dialog, and the people they can be shared with. */
export class ItemPeople {
  /** Everybody with access, item by item in the order of `items`. */
  private held = $state<ItemMember[][]>([]);
  status = $state<'loading' | 'ready' | 'failed'>('loading');
  /** The answer to the last typed name, at most 20 people; null until the first answer. */
  found = $state<Person[] | null>(null);
  searchFailed = $state(false);
  /** The person whose access is being changed. */
  busy = $state<string | null>(null);
  failure = $state<string | null>(null);
  /** The person a vault was just shared with, and whether they were told by email; null when no email was due. */
  told = $state<{ name: string; emailed: boolean } | null>(null);

  /** Everybody with access to at least one item, each once. */
  members = $derived.by(() => {
    const found: Record<string, Member> = {};
    for (const one of this.held.flat()) {
      const known = found[one.member_id];
      if (known === undefined) found[one.member_id] = { ...one, on: 1 };
      else {
        known.on += 1;
        if (known.role !== one.role) known.role = null;
      }
    }
    return Object.values(found);
  });

  /** The people of the last answer who have no access yet, or not to every item. */
  candidates = $derived(
    (this.found ?? []).filter(
      (person) =>
        !this.members.some((m) => m.member_id === person.id && m.on === this.items.length),
    ),
  );

  private asked = 0;

  constructor(
    private readonly api: PeopleApi,
    readonly items: SharedItem[],
  ) {}

  async load() {
    const held: ItemMember[][] = [];
    for (const result of await inLanes(this.items, (item) => this.api.getMembers(item.node_id))) {
      if (!result.ok) {
        this.status = 'failed';
        return;
      }
      held.push(result.value.items);
    }
    this.held = held;
    this.status = 'ready';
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

  /** Gives the person this access to every item, or changes the access they have. */
  share(personId: string, access: Access) {
    const name = this.candidates.find((person) => person.id === personId)?.name;
    return this.change(personId, this.items, async (item) => {
      const result = await this.api.putMember(item.node_id, personId, access);
      if (result.ok && result.value.emailed !== null && name !== undefined)
        this.told = { name, emailed: result.value.emailed };
      return result;
    });
  }

  remove(personId: string) {
    // Only where they have access: the server refuses to take away what is not there.
    const held = this.items.filter((_, at) =>
      this.held[at]?.some((member) => member.member_id === personId),
    );
    return this.change(personId, held, (item) => this.api.deleteMember(item.node_id, personId));
  }

  /** The list is read again after every change, so it shows what the server holds. */
  private async change(
    personId: string,
    items: SharedItem[],
    send: (item: SharedItem) => Promise<{ ok: true } | { ok: false; error: ApiError }>,
  ) {
    if (this.busy !== null) return;
    this.busy = personId;
    this.failure = null;
    this.told = null;
    const results = await inLanes(items, send);
    const refused = items.filter((_, at) => !results[at]?.ok);
    const [first] = results;
    if (this.items.length > 1 && refused.length > 0) this.failure = refusedText(refused);
    else if (first && !first.ok) this.failure = failureText(first.error);
    await this.load();
    this.busy = null;
  }
}
