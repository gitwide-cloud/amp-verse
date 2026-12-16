package cloud.gitwide.ampverse;

import java.util.List;
import org.json.JSONArray;
import org.json.JSONObject;
import org.junit.Test;
import static org.junit.Assert.*;

public class LibraryPlaylistGroupsTest {
    @Test public void groupsByOwnerIdAcrossRenamesAndDuplicateNames() throws Exception {
        JSONObject local = new JSONObject().put("id", "local");
        JSONObject own = shared("own", "me", "Previous phone name");
        JSONObject server = shared("server", JSONObject.NULL, JSONObject.NULL);
        JSONObject first = shared("first", "device-a", "Old name");
        JSONObject second = shared("second", "device-b", "Kitchen");
        JSONObject renamed = shared("renamed", "device-a", "Kitchen");
        List<LibraryPlaylistGroups.Group> groups = LibraryPlaylistGroups.group(
                new JSONArray().put(first).put(local).put(second).put(server).put(own).put(renamed),
                new JSONArray(), "me", "My phone", "My server");
        assertEquals(4, groups.size());
        assertEquals("My phone", groups.get(0).name);
        assertEquals(List.of(local, own), groups.get(0).playlists);
        assertEquals(List.of(server), groups.get(1).playlists);
        assertEquals("Kitchen", groups.get(2).name);
        assertEquals(List.of(first, renamed), groups.get(2).playlists);
        assertEquals("Kitchen", groups.get(3).name);
        assertEquals(List.of(second), groups.get(3).playlists);
    }

    @Test public void showsEmptyPairedDevicesAndUsesCurrentRosterNames() throws Exception {
        JSONArray roster = new JSONArray()
                .put(new JSONObject().put("id", "empty").put("name", "Kitchen"))
                .put(new JSONObject().put("id", "me").put("name", "Phone"))
                .put(new JSONObject().put("id", "owner").put("name", "New name"));
        JSONObject playlist = shared("one", "owner", "Old name");
        List<LibraryPlaylistGroups.Group> groups = LibraryPlaylistGroups.group(
                new JSONArray().put(playlist), roster, "me", "Phone", "Server");
        assertEquals(3, groups.size());
        assertEquals("Phone", groups.get(0).name);
        assertEquals("Kitchen", groups.get(1).name);
        assertTrue(groups.get(1).playlists.isEmpty());
        assertEquals("New name", groups.get(2).name);
        assertEquals(List.of(playlist), groups.get(2).playlists);
    }

    private static JSONObject shared(String id, Object owner, Object name) throws Exception {
        return new JSONObject().put("id", id).put("_sync_envelope",
                new JSONObject().put("owner_device", owner).put("owner_name", name));
    }
}
