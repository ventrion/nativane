# The inspection on Windows is a Unix socket too, with an access list

The contract is in section 7 of the architecture document. What is said here of Windows was tried on Windows Server 2025, where the documentation says little or nothing.

## Decisions

**A Unix socket, not a named pipe.** Windows has had them [since version 1803](https://devblogs.microsoft.com/commandline/af_unix-comes-to-windows/). So the server, the client, the limits and the rules about dead sockets are one code for all systems, and what differs is in one module for each: `socket/unix.rs` and `socket/windows`. A pipe has a name in a space that all users share, where anybody can be first, and is reachable from other computers unless it says otherwise. It also needs another way to wait, to set limits and to find the running applications. A TCP port on the own computer is open to every user of it.

**`socket2`**, since the type for them in the standard library is not stable on Windows. It is safe, has the timeouts, and was in `Cargo.lock` already. `rustix` waits for several sockets, as on Unix.

**`%LOCALAPPDATA%\nativane`.** It belongs to one user and stays on one computer, unlike `%APPDATA%`, which may move with the user. The temporary directory is inside it, but tools clean that up. Without the variable, which some agents do not pass on, it is the same place in the user's profile.

**The access list of the socket keeps others out.** Who connects needs the right to write to the file. The list names the user, the system and the administrators. The last two can get at everything anyway, like root elsewhere. A closed directory alone would not do: everybody has the privilege to pass through directories, and another user could connect to an open socket in a closed directory. So each file needs the list itself.

**Nothing is protected after it was created.** Who opens a file keeps what he was allowed then, whatever its list or level says later. The first version set both on the socket after `bind` had made its file. A process that opened the file in between, with the right to change its list and level, could set them back and connect. So the directory is made in one call with its security descriptor, whose entries pass on to everything inside, and the files of `bind` and the file `lock` have them from the start. The application checks that on each socket before it listens, in case a file system does otherwise.

**The directory is checked as well, because who may write into it decides which sockets are there.** Applications and clients refuse it if anybody else owns it or is allowed anything, including what only passes on to new files, if its integrity level is below "medium", and if it is a junction or a symbolic link. An entry of a kind that the check does not know counts as somebody else. An application makes the directory with a list that takes nothing over from above. So another user who makes it first can keep an application from starting with the inspection, but does not get at it.

**An open handle pins the directory.** It is opened without the permission to delete, and as long as it is, Windows refuses to rename or remove it and every directory above it. Links on the way are followed once: everything after the check uses the path that Windows gives for the handle. So the parent needs no check, unlike on Unix. The path may come from an environment variable that somebody else has set; what counts is what is found there. A directory on another computer is refused, as its owners and lists mean something else.

**Applications that run as administrator have a directory of their own,** `%LOCALAPPDATA%\nativane-elevated`. Their user is the same as that of the normal processes, so the list lets those in, and any of them could use the application to get the rights of an administrator. To switch the inspection on, it would only have to set the variable for the user. The directory has the integrity level "high", which forbids writing from below and passes on to every file. Windows then refuses a normal process, which has "medium", the connection, and all else but reading.

In the common directory a level on the socket alone would not do. A normal process may write there, so it could remove the socket and listen in its place, and an elevated client would send it its requests, with the texts to be entered. It could also connect to the file `<pid>.pair` before the application does, and end the inspection from there.

Elevated applications and clients refuse the directory unless it has exactly this level, for itself and for what is created inside. A normal process may be first with a directory of that name, but cannot give it a level above its own. The message says to remove such a directory, and not to give it the level: whoever made it may still have it open.

**An elevated client looks into both directories,** first into this one. A number that is in there is not looked up in the other: a process has one socket, so the other one was put there by somebody else. A directory that is refused is an error, since going on with the other one would lead the client to whoever has caused that.

**A normal client looks into the elevated directory only to say what is there:** that an application runs as administrator, and why it cannot be used. It cannot ask whether anybody listens, so it goes by the process: if that is gone, or has started after the socket was made and so only has the same number, the entry is passed over, as far as Windows tells when it started. The next elevated application or client removes it. A normal client ignores the directory if it is refused, as no application can be in it.

**"High" and above counts as elevated.** Where a user's processes all have that level, there are no normal ones to keep out, and both sides use the elevated directory: the built-in administrator, accounts of administrators without user account control, often on Windows Server, and the runners of GitHub. The system and its services have a level above it. Below "medium" are programs in a sandbox. They must not get at the applications of the user, and could not keep others in a sandbox out of their own, so they can neither inspect nor be inspected. The same goes for the few between "medium" and "high", which Windows lets operate the windows of others: they may do more than a normal process, and could not keep one out.

**The unsafe calls are in one file,** `socket/windows/calls.rs`, which decides nothing. The known crates for access lists, `windows-acl` and `windows-permissions`, had their last release in 2021. `win-authorization-sys` is two months old, tells how many entries a list has but not whom they name, and does not set one. The rule in `AGENTS.md` names the file.

**A lock on the file `lock`** in the directory, since Windows cannot lock a directory. It is left there: to remove it would need another lock.

## What is not checked

- **The user of the other process**, which Linux tells. Windows only tells its number, which may belong to another process a moment later. The list has kept others out.
- **Other processes of the same user** with the same rights. They can do what the user can, on every system.
- **Who is behind a socket in the normal directory**, for an elevated client. It may be any process of the user, under any number that no elevated application has there, and give any name. An elevated client may rely on what is in the elevated directory, and should not send anything secret to what is not. The command does not show yet in which of the two an application is; whoever has to know looks for `<pid>.sock` in the elevated one.
- **A normal process that only gets in the way.** It can make the elevated directory first, rename it while nobody uses it, or open the file `lock` for reading and lock it with that. Then elevated applications do not start with the inspection. It gets at nothing with that, and has many other ways to disturb the user's programs.
- A process with the privileges to back up and restore files gets past every access list and level. Only administrators have them.

## What differs from Unix

- **A client that has left** looks the same as one that has only stopped sending, unless it has left something unread. So a request that waits for a busy application is kept.
- **What was sent is lost** if a side closes the connection with something unread, or if the other one sends more afterwards. So a client that is refused as one too many is not cut off, but waited for until it has left. An application that ends while a client has sent several requests at once may not get its last answers across; the command and the tools wait for each.
- **That a connection has ended is sometimes missed.** Windows does not wake a thread that begins to read in the moment in which the other side closes the connection. On its Server 2025 that happened with up to 5 of 20,000 connections that had an answer first, and with up to 59 that closed at once; only reading again shows the end. So such a connection takes one of the places of the application until its time is up, and a client may wait out its limit for an application that has ended. What was sent always arrived.
- **The directory cannot be removed or moved** while an application is inspected, nor any above it.
- **Two connected sockets** cannot be made without a name, so the server makes a file `<pid>.pair` for a moment when it starts. It is as closed as the socket.
- Timeouts have a grain of about 15 ms.

## Consequences

- The job `windows` of `check.yml` runs the tests, with another user in `scripts/windows/other-user.ps1`, which needs an administrator and creates a user, so it is not part of the tests. Those start normal processes of the same user, and one with a low level, if an administrator runs them: one that tries to open each file while an application starts, one that makes the directory first, a client, and all tests of the transport again.
- An application in a package of the store may see another `AppData\Local` than other programs. This was not tried.
