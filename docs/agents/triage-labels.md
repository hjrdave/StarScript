# Triage Labels

The skills speak in terms of five canonical triage roles and two category roles. This file maps
them to the label strings in this repo's GitHub Issues. What each state label means, and who
sets it, is in `agents/claiming.md`.

| Label in mattpocock/skills | Label in our tracker | Meaning                                  |
| -------------------------- | -------------------- | ---------------------------------------- |
| `needs-triage`             | `needs-triage`       | Maintainer needs to evaluate this issue  |
| `needs-info`               | `needs-info`         | Waiting on reporter for more information |
| `ready-for-agent`          | `ready-for-agent`    | Fully specified, ready for an AFK agent  |
| `ready-for-human`          | `ready-for-human`    | Requires human implementation            |
| `wontfix`                  | `wontfix`            | Will not be actioned                     |
| `bug`                      | `bug`                | Something is broken                      |
| `enhancement`              | `enhancement`        | New feature or improvement               |

When a skill mentions a role (e.g. "apply the AFK-ready triage label"), use the corresponding
label string from this table.

`ready-for-agent` puts the issue in the work queue: the dispatcher hands it to the cloud bot
within 20 minutes. Apply it only when the maintainer agrees the issue is ready.

`ready-for-human` is the only "needs a person" label on issues. `needs-human` goes on pull
requests only: the review workflows (`claude-review.yml`, `claude-address-review.yml`) add it
when the automated review loop stops, and skip PRs that carry it.
