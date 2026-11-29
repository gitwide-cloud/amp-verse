package cloud.gitwide.ampverse;

import org.junit.Test;
import static org.junit.Assert.*;

public class LibraryConnectionLifecycleTest {
    @Test public void foregroundStartsOnceAndNeverRetriesWithoutExplicitRequest() {
        LibraryConnectionLifecycle.Startup startup=new LibraryConnectionLifecycle.Startup();
        LibraryConnectionLifecycle.Requests requests=new LibraryConnectionLifecycle.Requests();
        assertTrue(startup.begin());assertTrue(requests.request(false));assertEquals(Boolean.FALSE,requests.next());assertNull(requests.next());
        // The first connection has ended. Repeated foreground entries admit no replacement.
        for(int i=0;i<10;i++){assertFalse(startup.begin());assertNull(requests.next());}
        assertTrue(requests.request(false)); // Explicit reconnect still works.
        assertEquals(Boolean.FALSE,requests.next());assertNull(requests.next());
    }
    @Test public void latestSelectionDuringBlockedProbeIsRetainedWithoutRetry() {
        LibraryConnectionLifecycle.Requests requests=new LibraryConnectionLifecycle.Requests();
        assertTrue(requests.request(false));assertEquals(Boolean.FALSE,requests.next());
        // A network edge then an explicit new selection arrive while the first probe owns its worker.
        assertFalse(requests.request(true));assertFalse(requests.request(false));
        assertEquals(Boolean.FALSE,requests.next());
        assertNull(requests.next());assertNull(requests.next()); // No request means no retry.
        assertTrue(requests.request(true));assertEquals(Boolean.TRUE,requests.next());assertNull(requests.next());
    }
    @Test public void oldNetworkLossCannotDisconnectNewlyAvailableNetwork() {
        LibraryConnectionLifecycle.Networks<String> networks=new LibraryConnectionLifecycle.Networks<>("wifi-old");
        assertFalse(networks.available("wifi-old")); // Android's initial notification is not a reconnect edge.
        assertTrue(networks.available("wifi-new"));
        assertFalse(networks.lost("wifi-old"));
        assertTrue(networks.lost("wifi-new"));assertFalse(networks.lost("wifi-new"));
        assertTrue(networks.available("wifi-new"));
    }
    @Test public void initialNetworkChangeBeforeInitialCallbackStillReconnects() {
        LibraryConnectionLifecycle.Networks<String> networks=new LibraryConnectionLifecycle.Networks<>("wifi-old");
        assertTrue(networks.available("wifi-new"));assertFalse(networks.lost("wifi-old"));
        assertTrue(networks.lost("wifi-new"));
        LibraryConnectionLifecycle.Networks<String> offline=new LibraryConnectionLifecycle.Networks<>(null);
        assertTrue(offline.available("wifi"));
    }
}
