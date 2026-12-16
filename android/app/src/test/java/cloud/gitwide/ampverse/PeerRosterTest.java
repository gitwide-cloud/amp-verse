package cloud.gitwide.ampverse;

import static org.junit.Assert.*;

import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.security.KeyPair;
import java.security.KeyPairGenerator;
import java.security.Signature;
import java.security.spec.ECGenParameterSpec;
import java.util.Base64;
import org.json.JSONArray;
import org.json.JSONObject;
import org.junit.Test;

public class PeerRosterTest {
    private static KeyPair key() throws Exception {
        KeyPairGenerator keys = KeyPairGenerator.getInstance("EC");
        keys.initialize(new ECGenParameterSpec("secp256r1"));
        return keys.generateKeyPair();
    }

    private static String encode(KeyPair key) {
        return Base64.getEncoder().encodeToString(key.getPublic().getEncoded());
    }

    private static JSONObject proof(KeyPair server, KeyPair phone, String challenge) throws Exception {
        String payload = new JSONObject().put("version",1).put("server_id","server")
                .put("library_id","library").put("device_id","phone").put("challenge",challenge)
                .put("devices",new JSONArray().put(new JSONObject().put("device_id","phone")
                        .put("public_key",encode(phone)))).toString();
        Signature signer = Signature.getInstance("SHA256withECDSA");
        signer.initSign(server.getPrivate());
        signer.update(("AMP-PEER-ROSTER-1\n" + payload).getBytes(StandardCharsets.UTF_8));
        return new JSONObject().put("roster",new JSONObject().put("public_key",encode(server))
                .put("payload",payload).put("signature",Base64.getEncoder().encodeToString(signer.sign())));
    }

    @Test public void acceptsTheSelectedServerAndCurrentRequest() throws Exception {
        KeyPair server = key(), phone = key();
        PeerRoster accepted = PeerRoster.read(proof(server,phone,"fresh"),"server","library",
                "phone","fresh",encode(server));
        assertEquals(encode(server),accepted.serverKey);
        assertArrayEquals(phone.getPublic().getEncoded(),accepted.devices.get("phone").getEncoded());
    }

    @Test public void rejectsResponsesForOtherConnectionsAndMismatchedServerKeys() throws Exception {
        KeyPair server = key(), phone = key();
        JSONObject signed = proof(server,phone,"fresh");
        assertThrows(IOException.class,()->PeerRoster.read(signed,"server","library","phone",
                "previous",encode(server)));
        assertThrows(IOException.class,()->PeerRoster.read(signed,"server","other","phone",
                "fresh",encode(server)));
        String otherServerKey = encode(key());
        assertThrows(IOException.class,()->PeerRoster.read(signed,"server","library","phone",
                "fresh",otherServerKey));
    }
}
