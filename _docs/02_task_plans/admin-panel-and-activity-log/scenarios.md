| id | scenario | expected | decision | covered by |
|----|----------|----------|----------|------------|
| 1 | Alice (admin) opens Activity | newest first, plain sentences, names | confirmed | AZ-4845, AZ-4846 |
| 2 | Bob (no admin) calls the address | 403, nothing read | confirmed | AZ-4845 AC-1 |
| 3 | Anna shares with Boris | "Anna shared an item with Boris", no file name | confirmed | AZ-4845 AC-2 |
| 4 | Boris is deleted later | "Deleted person"; the row stays | confirmed | AZ-4845 AC-2 |
| 5 | Somebody guesses the password of a public link | the limit that was hit, with the address | confirmed | AZ-4846 AC-1 |
| 6 | More events arrive while Alice reads page 2 | no row twice, none missed | confirmed | AZ-4845 AC-3 |
| 7 | The operator restores files on the command line | "The server's operator ..." | confirmed | AZ-4844 |
| 8 | A newer server writes an event the page does not know | a general sentence, never an empty row | confirmed | AZ-4846 AC-3 |
| 9 | Alice deletes Bob, typing the name | signed out at once, files erased within the deadline | confirmed | AZ-4847 |
| 10 | Alice tries to delete the last admin | refused | confirmed | AZ-4847 AC-3 |
| 11 | A person's own uploads, edits, deletions | not recorded, not shown | out of scope (D86) | - |
| 12 | Wrong vault password | not shown: not among the things the owner chose | out of scope | - |
