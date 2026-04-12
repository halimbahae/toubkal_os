# Shell Commands

ToubkalOS includes a Unix-like interactive shell providing real-time diagnostics and user-space capabilities.

## Built-in Commands

- `help`: Summary of commands.
- `clear`: Purge screen via ANSI escape codes.
- `ls [path]`: List directory children. Uses distinct colors for directories/files.
- `cat <file>`: Resolves a VFS path and dumps the file contents via stdout.
- `cd <dir>`: Mutate the VFS state cursor.
- `pwd`: Print Working Directory.
- `echo <str>`: Stdout bounce.
- `touch <file>`: Triggers a zero-byte File Create flag via `fatfs`.
- `mkdir <dir>`: Creates directory.
- `rm <file>`: Removes a file.
- `cp <src> <dst>`: File duplication across VFS boundaries.
- `bim <file>`: Launches the Modal Text Editor.
- `mem`: Dumps the `Linked_List_Allocator` statistics.
- `dmesg`: Dumps the 1024-line `VecDeque` ring buffer of hardware probes.
- `ifconfig`: Provides interface metadata parsed from `smoltcp`.
- `ping <ip>`: Validates internal network stack stability and DHCP discovery status.
- `curl <url>`: Invokes the custom HTTP 1.1 resolution protocol via TCP Socket.
- `wifi`: Serializes SSID and WPA keys into Sector 0 of the Block Device.
- `whoami`: Prints `root`.
- `uname`: Prints the current OS runtime build.
- `uptime`: Queries `monotonic_ms` and parses it into human readable up-time.
- `reboot`: Invokes PSCI system reset or equivalent.
- `shutdown`: Invokes ACPI / PSCI hardware halting.
- `xtoubkal`: Bootstraps the embedded-graphics window manager on `virtio-gpu`.
