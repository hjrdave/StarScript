# Security policy

## Reporting a vulnerability

Please don't open a public issue for a security problem. Report it privately on GitHub:
open the repository's **Security** tab and choose **Report a vulnerability**. Only the
maintainer sees the report.

Say what an attacker can do, and how to reproduce it. A crafted Map file or Asset pack that
shows the problem helps most.

You'll get an answer within two weeks. Once a fix is released, the report can be published
with credit to you, if you'd like.

## Supported versions

Only the latest release gets security fixes. The app's update check (opt-in) says when a
newer release is out.

## What counts

The main risk is opening a Map file or adding an Asset pack that someone else made. Problems
like these are in scope:

- a Map file or pack that reads or writes files outside where it should;
- one that crashes or hangs the app, or uses up memory or disk;
- one that runs code, or changes a Map without the user knowing;
- a way to change what the update check points users at.

The app has no network service and no self-updater. Releases aren't code signed yet
(ADR 0008), so check downloads against `SHA256SUMS.txt` from the release page.
