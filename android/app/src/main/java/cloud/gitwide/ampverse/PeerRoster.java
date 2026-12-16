package cloud.gitwide.ampverse;

import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.security.GeneralSecurityException;
import java.security.KeyFactory;
import java.security.PublicKey;
import java.security.Signature;
import java.security.spec.X509EncodedKeySpec;
import java.util.Base64;
import java.util.HashMap;
import java.util.Map;
import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

/** The paired devices authenticated by the selected server. */
final class PeerRoster {
    private static final String SIGNATURE_PREFIX = "AMP-PEER-ROSTER-1\n";
    private static final int MAX_DEVICES = 500;
    private static final int MAX_PAYLOAD = 256 * 1024;
    private static final String P256_PREFIX = "MFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAE";

    final String serverKey;
    final Map<String, PublicKey> devices;

    private PeerRoster(String serverKey, Map<String, PublicKey> devices) {
        this.serverKey = serverKey;
        this.devices = Map.copyOf(devices);
    }

    static PeerRoster read(JSONObject envelope, String server, String library, String viewer,
                           String challenge, String trustedKey) throws IOException {
        try {
            JSONObject proof = envelope.getJSONObject("roster");
            String key = proof.getString("public_key");
            String payload = proof.getString("payload");
            String signature = proof.getString("signature");
            if (trustedKey != null && !trustedKey.equals(key))
                throw new IOException("The saved server identity changed. Reconnect in Library.");
            if (payload.length() > MAX_PAYLOAD || !verified(loadKey(key), SIGNATURE_PREFIX + payload, signature))
                throw new IOException("The server could not verify its device list.");
            JSONObject roster = PreparationJsonBounds.object(payload);
            if (roster.optInt("version") != 1 || !server.equals(roster.optString("server_id"))
                    || !library.equals(roster.optString("library_id"))
                    || !viewer.equals(roster.optString("device_id"))
                    || !challenge.equals(roster.optString("challenge"))) {
                throw new IOException("The device list belongs to another connection.");
            }
            JSONArray peers = roster.getJSONArray("devices");
            if (peers.length() > MAX_DEVICES) throw new IOException("The server device list is too large.");
            Map<String, PublicKey> keys = new HashMap<>();
            for (int index = 0; index < peers.length(); index++) {
                JSONObject peer = peers.getJSONObject(index);
                String id = peer.getString("device_id");
                if (!DeviceSigning.safe(id) || keys.putIfAbsent(id, loadKey(peer.getString("public_key"))) != null)
                    throw new IOException("A device identity on the server is invalid.");
            }
            if (!keys.containsKey(viewer)) throw new IOException("This device is no longer paired.");
            return new PeerRoster(key, keys);
        } catch (JSONException | GeneralSecurityException | IllegalArgumentException error) {
            throw new IOException("The server sent an unusable device list.", error);
        }
    }

    static boolean verified(PublicKey key, String message, String encodedSignature)
            throws GeneralSecurityException {
        if (key == null || encodedSignature.length() > 128) return false;
        Signature verifier = Signature.getInstance("SHA256withECDSA");
        verifier.initVerify(key);
        verifier.update(message.getBytes(StandardCharsets.UTF_8));
        return verifier.verify(Base64.getDecoder().decode(encodedSignature));
    }

    private static PublicKey loadKey(String encoded) throws GeneralSecurityException {
        // The prefix identifies the exact P-256 public key format registered by AMP.
        if (encoded.length() != 124 || !encoded.startsWith(P256_PREFIX))
            throw new GeneralSecurityException("Invalid device public key");
        byte[] key = Base64.getDecoder().decode(encoded);
        if (key.length != 91) throw new GeneralSecurityException("Invalid device public key length");
        return KeyFactory.getInstance("EC").generatePublic(new X509EncodedKeySpec(key));
    }
}
