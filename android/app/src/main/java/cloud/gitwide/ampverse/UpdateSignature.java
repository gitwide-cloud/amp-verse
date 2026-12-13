package cloud.gitwide.ampverse;

import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.security.KeyFactory;
import java.security.PublicKey;
import java.security.Signature;
import java.security.spec.X509EncodedKeySpec;
import java.util.Base64;

/** Checks release manifest signatures against the key in assets/update-signing-key.pub. */
final class UpdateSignature {
    interface Fetch { String text(String url) throws Exception; }

    private UpdateSignature() {}

    /** Downloads MANIFEST.sig and verifies it when a signing key is built in. */
    static void check(String manifestUrl, String manifest, Fetch fetch) throws IOException {
        check(BuildConfig.UPDATE_PUBLIC_KEY, manifestUrl, manifest, fetch);
    }

    static void check(String publicKey, String manifestUrl, String manifest, Fetch fetch) throws IOException {
        if (publicKey == null || publicKey.trim().isEmpty()) return;
        String signature;
        try {
            signature = fetch.text(manifestUrl + ".sig");
        } catch (Exception missing) {
            throw new IOException("This update is not signed. Installed version kept.");
        }
        if (!verify(publicKey, manifest.getBytes(StandardCharsets.UTF_8), signature))
            throw new IOException("Update signature does not match AMP Verse's signing key. Installed version kept.");
    }

    static boolean verify(String publicKey, byte[] data, String signature) {
        try {
            PublicKey key = KeyFactory.getInstance("EC")
                    .generatePublic(new X509EncodedKeySpec(Base64.getDecoder().decode(publicKey.trim())));
            Signature verifier = Signature.getInstance("SHA256withECDSA");
            verifier.initVerify(key);
            verifier.update(data);
            return verifier.verify(Base64.getDecoder().decode(signature.trim()));
        } catch (Exception invalid) {
            return false;
        }
    }
}
