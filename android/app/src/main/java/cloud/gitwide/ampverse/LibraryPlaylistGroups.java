package cloud.gitwide.ampverse;

import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

/** Groups playlists already visible to this phone by their stable owner IDs. */
final class LibraryPlaylistGroups {
    static final class Group {
        String name;
        final List<JSONObject> playlists = new ArrayList<>();

        Group(String name) {
            this.name = name;
        }
    }

    static List<Group> group(JSONArray playlists, JSONArray roster, String phoneId, String phoneName,
                             String serverName) throws JSONException {
        Group phone = new Group(phoneName);
        Group server = new Group(serverName);
        Map<String, Group> devices = new LinkedHashMap<>();
        Set<String> pairedIds = new HashSet<>();
        for (int index = 0; index < roster.length(); index++) {
            JSONObject device = roster.optJSONObject(index);
            if (device == null || device.isNull("id")) continue;
            String id = device.optString("id");
            if (id.isEmpty() || !pairedIds.add(id) || id.equals(phoneId)) continue;
            String name = device.isNull("name") ? "" : device.optString("name").trim();
            devices.putIfAbsent(id, new Group(name.isEmpty() ? "Paired device" : name));
        }
        for (int index = 0; index < playlists.length(); index++) {
            JSONObject playlist = playlists.getJSONObject(index);
            JSONObject shared = playlist.optJSONObject("_sync_envelope");
            Group group;
            if (shared == null || playlist.has("_phone_local_draft")) {
                group = phone;
            } else {
                String owner = shared.isNull("owner_device") ? "" : shared.optString("owner_device");
                if (owner.isEmpty()) {
                    group = server;
                } else if (owner.equals(phoneId)) {
                    group = phone;
                } else {
                    group = devices.computeIfAbsent(owner, key -> new Group("Paired device"));
                    String name = shared.isNull("owner_name") ? "" : shared.optString("owner_name").trim();
                    if (!name.isEmpty() && !pairedIds.contains(owner)) group.name = name;
                }
            }
            group.playlists.add(playlist);
        }
        List<Group> groups = new ArrayList<>();
        if (pairedIds.contains(phoneId) || !phone.playlists.isEmpty()) groups.add(phone);
        if (!server.playlists.isEmpty()) groups.add(server);
        groups.addAll(devices.values());
        return groups;
    }
}
