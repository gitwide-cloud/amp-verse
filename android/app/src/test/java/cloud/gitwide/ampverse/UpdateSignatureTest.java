package cloud.gitwide.ampverse;
import java.nio.charset.StandardCharsets;
import java.security.KeyPair;
import java.security.KeyPairGenerator;
import java.security.Signature;
import java.security.spec.ECGenParameterSpec;
import java.util.Base64;
import org.junit.Test;
import static org.junit.Assert.*;
public class UpdateSignatureTest {
 private static KeyPair pair()throws Exception{KeyPairGenerator g=KeyPairGenerator.getInstance("EC");g.initialize(new ECGenParameterSpec("secp256r1"));return g.generateKeyPair();}
 private static String sign(KeyPair k,String data)throws Exception{Signature s=Signature.getInstance("SHA256withECDSA");s.initSign(k.getPrivate());s.update(data.getBytes(StandardCharsets.UTF_8));return Base64.getEncoder().encodeToString(s.sign());}
 @Test public void signedManifestPassesAndTamperingFails()throws Exception{
  KeyPair k=pair();String pub=Base64.getEncoder().encodeToString(k.getPublic().getEncoded());String manifest="{\"schema\":1}\n";String sig=sign(k,manifest);
  assertTrue(UpdateSignature.verify(pub,manifest.getBytes(StandardCharsets.UTF_8),sig));
  assertFalse(UpdateSignature.verify(pub,"{\"schema\":2}".getBytes(StandardCharsets.UTF_8),sig));
  assertFalse(UpdateSignature.verify(Base64.getEncoder().encodeToString(pair().getPublic().getEncoded()),manifest.getBytes(StandardCharsets.UTF_8),sig));
  UpdateSignature.check(pub,"https://example.invalid/amp-update.json",manifest,url->sig);
 }
 @Test public void missingSignatureIsRefusedOnlyWhenAKeyIsBuiltIn()throws Exception{
  UpdateSignature.check("","u","{}",url->{throw new AssertionError("no fetch without a key");});
  try{UpdateSignature.check(Base64.getEncoder().encodeToString(pair().getPublic().getEncoded()),"u","{}",url->{throw new java.io.FileNotFoundException(url);});fail();}catch(java.io.IOException expected){}
 }
}
