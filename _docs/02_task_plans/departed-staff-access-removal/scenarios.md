# Scenarios: departed-staff-access-removal

| # | who and what | behaviour | status | AC |
|---|--------------|-----------|--------|----|
| 1 | Anna is removed at Google | signed out everywhere at the next check | confirmed | AZ-4824 AC-1 |
| 2 | Anna is the last admin | the same; the account stays admin and active | confirmed | AC-2 |
| 3 | The internet is down for a day | nobody is signed out | confirmed | AC-3 |
| 4 | Anna also linked a private GitHub sign-in | it is refused until Google accepts Anna again, or an admin reactivates the account | confirmed | AC-4 |
| 5 | Anna signs in while a check of the old token runs | the new sign-in stands | confirmed | AC-6 |
| 6 | The operator changes the Google client | everyone is "not checked" until their next sign-in | confirmed | AC-7 |
| 7 | People signed in before the upgrade | "not checked" until their next sign-in; nobody is signed out by the upgrade | confirmed | AC-7 |
| 8 | An admin wonders who is covered | the user list says it | confirmed | AZ-4825 AC-1 |
| 9 | An admin lets a refused person in again | a button on the user's row | confirmed (assess-round-1) | AZ-4825 AC-2, D84 |
| 10 | The master key is changed | kept tokens move to the new key as they are used | confirmed (assess-round-1) | AZ-4824 AC-8 |
| 11 | A desktop is approved with a session that has just ended | nothing is approved | confirmed (assess-round-1) | AZ-4824 AC-1 |
