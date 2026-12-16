package cloud.gitwide.ampverse;

import android.content.Context;
import android.content.SharedPreferences;
import java.security.PublicKey;
import java.util.HashMap;
import java.util.Map;
import java.util.UUID;

/** Keeps paired control keys valid only while the selected Library connection is active. */
final class PeerControlTrust {
    private static final int MAX_NONCES = 4096;
    private static final long TIME_WINDOW_SECONDS = 300;
    private static final Map<String, Long> seen = new HashMap<>();
    private static PeerRoster current;
    private static long generation;

    private PeerControlTrust() {}

    static void clear() {
        synchronized (PeerControlTrust.class) {
            generation++;
            current = null;
        }
        PlaybackService.phoneStateChanged();
    }

    static void refresh(Context context, String base, String server, String library,
                        java.util.function.BooleanSupplier selected) {
        long expected;
        synchronized (PeerControlTrust.class) {
            expected = generation;
        }
        String challenge = UUID.randomUUID().toString();
        try {
            SharedPreferences pins = context.getSharedPreferences("paired-server-keys", Context.MODE_PRIVATE);
            String pinId = PlaylistSync.hash(server + "\n" + library);
            String pinned = pins.getString(pinId, null);
            PlaylistSyncHttp connection = new PlaylistSyncHttp(base, "", server, library);
            PlaylistSyncHttp.Reply reply = connection.request("/api/devices/keys?challenge=" + challenge, null);
            if (reply.code != 200) {
                invalidate(expected);
                return;
            }
            PeerRoster roster = PeerRoster.read(reply.body, server, library, DeviceKey.id(context),
                    challenge, pinned);
            if (!selected.getAsBoolean()) return;
            synchronized (PeerControlTrust.class) {
                if (generation != expected) return;
                if (pinned == null && !pins.edit().putString(pinId, roster.serverKey).commit()) {
                    current = null;
                } else {
                    current = roster;
                }
            }
            PlaybackService.phoneStateChanged();
        } catch (Exception unavailable) {
            invalidate(expected);
        }
    }

    private static void invalidate(long expected) {
        synchronized (PeerControlTrust.class) {
            if (generation != expected || current == null) return;
            current = null;
        }
        PlaybackService.phoneStateChanged();
    }

    static PublicKey authorize(Map<String, String> headers, String method, String path,
                               String session, byte[] body) {
        String device = headers.get("x-amp-device");
        String nonce = headers.get("x-amp-device-nonce");
        String signature = headers.get("x-amp-device-signature");
        if (!DeviceSigning.safe(device) || !DeviceSigning.safe(nonce) || signature == null) return null;
        PublicKey key;
        synchronized (PeerControlTrust.class) {
            key = current == null ? null : current.devices.get(device);
        }
        if (key == null) return null;
        long time;
        long seconds;
        long now = System.currentTimeMillis() / 1000;
        try {
            time = Long.parseLong(headers.getOrDefault("x-amp-device-time", ""));
            seconds = time >= 100_000_000_000L ? time / 1000 : time;
            if (seconds < now - TIME_WINDOW_SECONDS || seconds > now + TIME_WINDOW_SECONDS) return null;
            String target = DeviceSigning.controlTarget(path, session, body);
            if (!PeerRoster.verified(key, DeviceSigning.message(method, target, device, time, nonce), signature))
                return null;
        } catch (Exception invalid) {
            return null;
        }
        String replay = device + "\n" + nonce;
        synchronized (PeerControlTrust.class) {
            if (!stillPaired(device, key)) return null;
            seen.values().removeIf(expires -> expires < now);
            if (seen.size() >= MAX_NONCES || seen.putIfAbsent(replay, seconds + TIME_WINDOW_SECONDS) != null)
                return null;
            return key;
        }
    }

    static synchronized boolean stillPaired(String device, PublicKey key) {
        return current != null && key.equals(current.devices.get(device));
    }
}
