package cloud.gitwide.ampverse;
import org.json.*;
import org.junit.Test;
import static org.junit.Assert.*;

public class ReceiverDiscoveryTest {
    private JSONObject status() throws Exception {
        return new JSONObject().put("server_id", "desktop").put("station_id", "receiver")
            .put("host_label", "Sager").put("catalog_state", "loading")
            .put("capabilities", new JSONObject().put("live_dj", true).put("server_output_control", true));
    }
    @Test public void receiverRemainsDiscoverableWhileLibraryLoads() throws Exception {
        JSONObject record = ReceiverDiscovery.fromStatus("http://192.168.1.8:8787", status());
        assertEquals("Sager", record.getString("name"));
        assertEquals("desktop", record.getString("id"));
        assertEquals("receiver", record.getString("kind"));
        assertFalse(record.has("library_id"));
        try { LibraryDiscovery.fromStatus(record.getString("base"), status()); fail(); }
        catch (java.io.IOException expected) { }
    }
    @Test public void remoteOnlyDevicesAreNotOfferedAsAudioReceivers() throws Exception {
        assertFalse(ReceiverDiscovery.capable(new JSONObject().put("remote", true)));
        try { ReceiverDiscovery.fromStatus("http://192.168.1.8:8790", status().put("capabilities", new JSONObject().put("remote", true))); fail(); }
        catch (java.io.IOException expected) { }
    }
    @Test public void publicCastingIdentityProvidesComputerName() throws Exception {
        JSONObject status = status(); status.remove("host_label");
        status.put("casting", new JSONObject().put("host_label", "PEDROROG"));
        assertEquals("PEDROROG", ReceiverDiscovery.fromStatus("http://192.168.1.8:8787", status).getString("name"));
    }
    @Test public void receiverAndLibraryShareOneRememberedIdentity() throws Exception {
        final String[] saved = {""};
        ServerRegistry registry = new ServerRegistry(new ServerRegistry.Store() {
            public String read() { return saved[0]; }
            public void write(String value) { saved[0] = value; }
        });
        JSONObject status = status();
        registry.remember(ReceiverDiscovery.fromStatus("http://192.168.1.8:8787", status));
        status.put("catalog_state", "ready").put("library_id", "music");
        status.getJSONObject("capabilities").put("playlist_snapshot", "library_path_v1");
        registry.remember(ReceiverDiscovery.fromStatus("http://192.168.1.9:8787", status));
        assertEquals(1, registry.snapshot().getJSONArray("servers").length());
        JSONObject record = registry.snapshot().getJSONArray("servers").getJSONObject(0);
        assertEquals("library", record.getString("kind"));
        assertEquals("http://192.168.1.9:8787", record.getString("base"));
    }
}
