package cloud.gitwide.ampverse;
import org.junit.Test;
import java.io.*;
import java.nio.file.*;
import java.security.MessageDigest;
import static org.junit.Assert.*;
public class CachedApkTest {
    @Test public void installerRetryReusesOnlyCompleteUnchangedPrivateDownload()throws Exception {
        File directory=Files.createTempDirectory("amp-apk-cache").toFile(),apk=new File(directory,"verified.apk");
        byte[] data={1,2,3,4};Files.write(apk.toPath(),data);
        StringBuilder hash=new StringBuilder();for(byte value:MessageDigest.getInstance("SHA-256").digest(data))hash.append(String.format("%02x",value));
        assertTrue(CachedApk.verified(directory,apk,4,hash.toString()));
        assertTrue("A second installation attempt needs no network",CachedApk.verified(directory,apk,4,hash.toString()));
        Files.write(apk.toPath(),new byte[]{4,3,2,1});assertFalse(CachedApk.verified(directory,apk,4,hash.toString()));
        assertFalse(CachedApk.verified(directory,apk,5,hash.toString()));
        assertFalse(CachedApk.verified(new File(directory,"other"),apk,4,hash.toString()));
        assertTrue(apk.delete());assertTrue(directory.delete());
    }
}
