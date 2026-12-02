# Desktop receiver and settings

Open the gear for Appearance, Player, Library & sync, DJ / Auto Mix, Lab,
Casting & receiver, Remote & passwords, Add-ons & updates, and Podcasts.
Appearance contains the existing theme choices. Update and podcast summaries
show known state; opening Settings does not fetch catalogs or start playback.

To hear a phone's live mix through this computer, open **Casting & receiver**
and enable **receiver / listener**. Keep AMP Verse open. The status distinguishes
starting, listening and startup failures. The choice survives restart. An optional
receiver password is separate from the password of any selected remote station.
After saving a new password, turn the receiver off and on to apply it.

On Android, open **Cast → AMP Verse receivers → Find receivers**. Discovery checks
live reception and speaker-output capabilities. A receiver can appear while its
music library is still loading; a remote-control-only endpoint is not an audio
receiver. Discovered receivers use the existing saved-server registry and stable
identity, including when their address changes.

Connecting to OFFICECOMP does not turn this computer into a receiver. Enabling
this computer's receiver does not select OFFICECOMP, change the current playlist,
or start audio. Audio starts only when a sender explicitly casts. If another
station already owns port 8787, the UI reports that conflict instead of choosing
another port or changing an existing station.

Windows private-network firewall access for AMP Cast is required for another
device to discover and reach this computer. The app does not alter firewall rules.
