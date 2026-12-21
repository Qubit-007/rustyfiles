# Integration API for launchers (Listary and others)

Turn on **Settings › Advanced › Developer › "Let other programs drive rustyfiles"** (`integration_api`, off by default).
Nothing below is active until then, except `--run-as-admin`, which only ever shows Windows' own UAC prompt.

## Active folder

While a rustyfiles window is in front, the folder of its active tab is

* written to `%LOCALAPPDATA%\rustyfiles\active-folder.txt` (UTF-8, no BOM, one line, replaced atomically; rewritten when the tab,
  the folder or the focused window changes), and
* the full path in the window title: `D:\Photos\2024 - rustyfiles`. Tools that read the title of a file manager window
  (Listary's Quick Switch, Ctrl+G) get the path from there.

Only real folders are written; Home, search results and so on leave the last value in place.

`rustyfiles --print-active-folder` prints the line of that file (exit 0), or prints nothing and exits 1.

## Commands

| Command | What it does |
|---|---|
| `rustyfiles --navigate "<path>"` | Sends the path to the running instance, which navigates the **active tab** of the last-active window (no new tab) and brings it forward. With the setting off, or no window to take it, it opens like a normal launch; with nothing running, a normal start opens it. |
| `rustyfiles --find "<text>"` | Focuses the file list of the active tab of the last-active window and selects the first item whose name begins with the text (else the first that contains it). Uses the type-ahead's case folding; the type-ahead's buffer is not touched, so typing afterwards starts a new word. Exit 1 when nothing runs. |
| `rustyfiles --run-as-admin "<file>"` | Starts the file elevated (ShellExecute `runas`, the code of "Open in terminal as administrator"). Windows asks for permission; a "no" is not an error. |
| `rustyfiles --print-active-folder` | See above. |

`--navigate=<path>` style is accepted as well. A missing value exits with code 2.

## Listary

In Listary's options, add a user command with `rustyfiles.exe --navigate "{path}"` for "open folder in file manager", and use
`rustyfiles.exe --find "{query}"` for find-as-you-type. Quick Switch reads the folder from the window title or from `active-folder.txt`.
(These settings were written from the documented behaviour; they were not tried against Listary itself.)
