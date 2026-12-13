# Library setup choices

The first time the desktop opens a library it shows **Library setup**. The same
choices are under **Library > Sources** and can be changed at any time. They are
saved in `library-setup.json` next to the other desktop settings.

Every option is off by default. AMP Verse indexes music where it is and does not
rename, move or copy files unless you choose to.

## Keep my folders as they are (default)

One big folder of MP3s works fine. The library, playlists, DJ and analysis work
from the index, not from folder names.

## Let AMP organise files

Turn on **Rename and file songs into folders** and pick a layout:

- `Artist / Album / Title`
- `Genre / Artist / Album / Title`

Names come from reviewed Genius and MusicBrainz details first, then the files'
own tags. Songs with no genre go in `Unknown genre`. **Library > Organise
library** always shows a preview; nothing moves until you confirm it.

## Copy songs that are only on this computer to the server

When a server is connected, the desktop asks it, song by song, whether it
already has the same bytes (SHA-256). Only missing songs are sent; the server
files them under `AMP Imports`. Songs are never sent twice, and originals stay
on this computer.

If this computer already uses the server's library (for example both open the
same NAS folder), the library identities match and nothing is copied.

If the server has an access code, copying needs it, like any other change to
the server.

## Open the server's music folder directly

During sync the server tells clients where its music lives on the network
(a `\\server\share` path, or a CIFS mount it can map to one). Set
`AMP_SHARED_MUSIC_PATH` on the server to announce a different path.

With this option on, a desktop that can reach that folder, and finds the same
library identity there, reads songs from it directly. Each file is checked
against the server's size and checksum first. Otherwise songs stream from the
server or desktop that is sharing them.

## Keep a backup copy

Choose a NAS share or local folder outside the library. After each library
change, new and changed songs and the `ampdj` library data are copied there.
Nothing in the backup is ever deleted.
