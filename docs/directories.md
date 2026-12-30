# Project access on Linux

AgentBase needs permission to inspect the folders containing your projects. Open **Settings → Project directories**. Select **Add directory**, enter the **parent** of your project or choose it with the folder picker. For example, for `~/code/demo/package.json` add `~/code`. Use an absolute path or `~/` followed by a folder. Pick a narrow parent you control. Every eligible immediate child, including future projects there, is in scope. Choose **Review changes**, inspect each resolved path and choose **Apply directory changes**. Typing, leaving an input or choosing a folder does not grant access.

Up to 64 distinct existing parents are supported. Filesystem roots, symlinks in the path, parent traversal and invalid names are refused. The first 200 eligible projects are displayed across all parents in discovery order. Hidden folders, some build and system directories and children without a regular file directly inside are skipped.

## What access means

- AgentBase can inspect the project and offer supported configuration edits. Collection of [runtime metadata](activity.md) and [active MCP queries](mcp.md) require separate consent. Global library resources use their own scope.
- Choose the remove button beside a folder, review the revocation and apply it. The project leaves discovery and connected Linux readers stop on their next trust check. Already running operations can finish. Other tabs can retain displayed information until refreshed.
- Revoking access leaves project files, stored evidence, recovery copies and collection preferences intact. To clear retained evidence or stop collection permanently, do so in the project **before** removing access. Reauthorizing a directory can expose previous history and permit new readers for existing opt-ins. A previously connected reader cannot resume under the new grant.
- Choose **Review previous list** to preview restoration. Access changes keep one prior list of paths. **Forget previous list** removes these paths from recovery without changing the current grants. The last list is replaced on each access change. Independent copies, including old preferences and system backups, are unaffected.

## Existing setups and recovery

A SkillHub installation could write its own trust list at startup. On Linux a simple list in `~/.skillhub/trusted-dirs.json` is offered for review only before the first confirmed save. The original stays untouched. AgentBase stores its grants and recovery list in a separate `~/.skillhub/agentbase-directories.json` file. No projects are discovered from it until you confirm. If an entry is missing, add the existing folders individually. Application preferences in `~/skillhub.config.json` cannot grant project access. The former bulk configuration write endpoint is removed.

Linux tracks each newly approved parent by canonical path, device and inode. A replaced folder or symlink becomes unavailable. Review that path carefully before removing and adding it again. This checks the approved parent. Repositories inside it and their contents can change. Inspect the project before applying edits.

The [Rust writer](../crates/agentbase-backend/src/directories.rs) uses a locked directory handle, rechecks the reviewed file and writes the new grants and recovery list together with mode `0600`. A first save refuses to overwrite a concurrent file. Later writes use the [Linux exchange procedure](../crates/agentbase-backend/src/replacement.rs). If a different tab changes the list, reload and repeat the review. After an interrupted save check the current list before doing anything else.

If a list is unreadable, malformed, too large, shared, writable by other users or linked elsewhere, the review can fail. Keep a private copy, check ownership and inspect it locally. The list must be an owner-controlled regular file in a real `~/.skillhub` directory with no group or other write access. Never import a trust file from another account. Linux is the tested platform. Other platforms have no new directory editor.

## Local API

Use the [authenticated loopback service](rust-backend.md#local-access). All requests under `/api/agentbase/directories` require the local header credential. Paths are sensitive and belong in the JSON body.

| Request | Body and result |
| --- | --- |
| GET | Returns `revision`, `roots`, `unavailable` and `canRestore` |
| POST /preview | Send `revision` and `change`. The result includes `review`, `added`, `removed`, `roots` and `forget` |
| POST /apply | Repeat the preview input with the returned `review` and `confirm: true`. Returns the updated list |

A change is `{"type":"replace","roots":["~/code"]}`, `{"type":"restore"}` or `{"type":"forget"}`. The review binds the current list and the proposed access. Replacing with an empty list revokes all project access. See the [Rust](../crates/agentbase-backend/tests/directories.rs), [HTTP](../scripts/test-directories.mjs) and [browser](../scripts/test-directories-browser.mjs) checks for concrete examples.
