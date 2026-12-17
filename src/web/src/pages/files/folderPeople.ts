import type { Api, NodeView, ShareMemberList } from '$lib/api';
import { ACCESS_TEXT } from '$lib/shares';

export type Member = ShareMemberList['items'][number];
type MembersApi = Pick<Api, 'getMembers'>;

const STRENGTH: Record<Member['role'], number> = { viewer: 1, editor: 2 };
const strength = (member: Member | undefined) => (member ? STRENGTH[member.role] : 0);
/** More names than this are only counted. */
const NAMED = 5;

/** Who can reach a folder of the person's own tree: whoever it, or a folder above it, is shared with. */
export class FolderPeople {
  private readonly asked = new Map<string, Promise<Member[] | null>>();

  constructor(private readonly api: MembersApi) {}

  /**
   * The people who get access, or more of it, when an item goes from one folder to another. Each folder is given by
   * its trail, the top folder first. Null when the server did not say who can reach the target.
   */
  async gaining(source: NodeView[], target: NodeView[]): Promise<Member[] | null> {
    const [before, after] = await Promise.all([this.reaching(source), this.reaching(target)]);
    if (after === null) return null;
    return [...after.values()].filter(
      (member) => strength(member) > strength(before?.get(member.member_id)),
    );
  }

  /** The strongest access of each person on the way down to the folder. */
  private async reaching(trail: NodeView[]): Promise<Map<string, Member> | null> {
    // A trail that does not start at the top is not complete: somebody above it could be missing.
    if (trail[0]?.parent_id !== null) return null;
    const lists = await Promise.all(trail.slice(1).map((folder) => this.membersOf(folder.node_id)));
    const reach = new Map<string, Member>();
    for (const list of lists) {
      if (list === null) return null;
      for (const member of list)
        if (strength(member) > strength(reach.get(member.member_id)))
          reach.set(member.member_id, member);
    }
    return reach;
  }

  /** Each folder is asked about once while the dialog is open; a failed question is asked again. */
  private membersOf(folderId: string): Promise<Member[] | null> {
    let answer = this.asked.get(folderId);
    if (answer === undefined) {
      answer = this.api.getMembers(folderId).then((result) => {
        if (result.ok) return result.value.items;
        this.asked.delete(folderId);
        return null;
      });
      this.asked.set(folderId, answer);
    }
    return answer;
  }
}

/** `Kim Lee (can edit), Ada Byron (can view) and 3 more`. */
export function peopleText(people: Member[]): string {
  const names = people
    .slice(0, NAMED)
    .map((member) => `${member.name} (${ACCESS_TEXT[member.role].toLowerCase()})`)
    .join(', ');
  return people.length > NAMED ? `${names} and ${people.length - NAMED} more` : names;
}
