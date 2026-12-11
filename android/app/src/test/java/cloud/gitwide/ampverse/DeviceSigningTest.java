package cloud.gitwide.ampverse;

import static org.junit.Assert.*;

import org.junit.Test;

public class DeviceSigningTest {
    @Test public void signedTextMatchesTheDesktopAndServer(){
        // Same layout as amp-core device_auth::message.
        assertEquals("AMP-DEVICE-1\nPOST\n/api/sync?x=1\nphone-1\n42\nn-1",DeviceSigning.message("post","/api/sync?x=1","phone-1",42,"n-1"));
    }

    @Test public void namesAreCleanedAndIdsChecked(){
        assertEquals("Pedro's phone",DeviceSigning.clean("  Pedro's\u0007 phone \n"));
        assertEquals("",DeviceSigning.clean(" \t"));
        assertEquals(DeviceSigning.MAX_NAME,DeviceSigning.clean(new String(new char[100]).replace('\0','x')).length());
        assertTrue(DeviceSigning.safe("2f1c-a_9"));
        assertFalse(DeviceSigning.safe("a b"));
        assertFalse(DeviceSigning.safe(""));
    }
}
