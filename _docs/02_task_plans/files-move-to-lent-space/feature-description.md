# Feature: one shared space over all disks

Decisions: `decisions.md` D1 (opened straight away), D2 (which files, what is checked), D3 (zxstation does not stop it). 31 points.

## How it works

- **The mark**: `blobs.moved_out_at`. Set in the transaction that proves two good copies of two people; the server's file is deleted only
  after it commits. A file that is present although marked is back: the mark is cleared, never the file deleted.
- **Good copy** of a moved file: proven, not ordered erased, not leaving, its computer joined under the database epoch in force, its owner
  active, heard from within 7 days.
- **Coming back**: fewer than two people with a good copy, or a copy that is leaving: any computer that still holds the file offers it
  through the repair intake (AZ-4744). 04 checks every byte, installs it and clears the mark. Then it is an ordinary file again.
- **Moving**: less than 15 % of the main disk free. Largest files older than 30 days first, until 20 % is free. A move has an id; both
  computers are asked a new question for that id, and only answers to it count.
- **Reading**: the computer keeps one outgoing WebSocket open. The server asks over it for ranges; 04 opens each chunk with the file's key.
- **Spot checks**: a moved file cannot be asked about any more (the server has no copy to compare with), so 8 random chunks of every copy
  are read each week over the same connection.
- **Shared space**: `M + min(sum/2, sum - largest)` over the people who lend, less what already moved out.

## Scenarios

| id | scenario | status | behavior |
|----|----------|--------|----------|
| M1 | The main disk runs full, two people lend | confirmed | the largest old files leave until 20 % is free |
| M2 | Only one person lends | confirmed | nothing leaves |
| M3 | A file changes hands, is shared, is previewed after it left | confirmed | works as before; previews never leave |
| M4 | A moved photo or video is opened, a video is skipped through | confirmed | opens piece by piece from a lent computer |
| M5 | One holder is off, or stops in the middle | confirmed | the other one takes over in the same download |
| M6 | Both holders are off | confirmed | "The computers that keep this file are off right now", never damaged |
| M7 | A holder sends wrong bytes | confirmed | refused before a byte reaches the person; the copy stops counting |
| M8 | A holder is silent for 7 days | confirmed | the file comes back from the other one, and gets a new second copy |
| M9 | A computer is removed while it holds moved files | confirmed | it stays "leaving" until they are safe, then erases everything |
| M10 | A person lowers the limit of a computer | confirmed | ordinary copies go first; moved files come back before their copy goes |
| M11 | The owner of a computer deletes their account | confirmed | the account goes in 15 minutes; the computer row stays "leaving" as in M9 |
| M12 | A moved file is deleted, restored from the trash, deleted for good | confirmed | as any other file |
| M13 | The server stops between the mark and the deletion | confirmed | the file stays and the mark goes |
| M14 | An older database is restored | confirmed | computers join again, and files that are missing come back from their copies |
| M15 | A data server of the owner is connected | confirmed | files still leave (D3); it can fetch a moved file through the server |

Not walked: two servers; a computer lent by two people.
