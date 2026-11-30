# Android TV receiver

Status: requested; implementation and device qualification pending.

Android TV should be a named AMP receiver selectable from Android and desktop,
like choosing server speakers. Existing TV station listening is not this feature:
the sender must be able to choose the TV as its output.

## Behavior

- A TV-local Receiver switch enables LAN availability. An optional password is
  configured on the TV. Disabling receiving does not alter Library sync settings.
- Discover and remember the TV through the shared device registry with a stable
  installation identity, friendly name, receiver capability and Offline status.
  Do not create a second screen-specific saved-device list.
- Selecting the TV explicitly sends the sender's live Player/DJ program to TV
  playback. Merely discovering, reconnecting or opening a screen stays silent.
- Show the sending device, TV destination and live connection state. Stop and
  volume affect TV output; remote source controls affect the identified sender.
- The existing TV Player and media service own playback, audio focus and media
  session controls. Browsing or leaving the TV activity must not sever playback.
- A live phone/laptop source stops when that source closes; receiving on TV does
  not turn it into an independent server DJ. Server-served playlists retain the
  existing distinction between serving files and mixing on the playing device.
- Use subscription events, bounded commands and explicit errors; no periodic
  status polling or silent substitution of another source/output.

## Integration points

`TvActivity`, `PlaybackService`, `PhoneRemoteServer`, `PhoneRemotePlayback`,
`ServerRegistry`, Android Cast destination controls, and the desktop output
selector. Current phone control advertising is scoped to on-air source control;
do not enable it for an idle TV by pretending the TV is broadcasting.

## Acceptance

Verify real Android/desktop selection to TV; identity across restart/IP change;
optional-password success and rejection; discovery/reconnect without audio;
TV play/pause/volume/stop; source-vs-output control; source disappearance;
activity backgrounding; focus loss; disconnect cleanup; and no receiver-to-source
loop. Confirm actual sound on a TV, not only a moving clock or screenshot.
