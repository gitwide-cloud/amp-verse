package cloud.gitwide.ampverse;

import java.io.*;
import java.net.Proxy;
import java.util.*;
import java.util.concurrent.TimeUnit;
import org.json.*;

/** A receiver may accept live audio before its music library is ready. */
final class ReceiverDiscovery {
    private static final okhttp3.OkHttpClient HTTP = new okhttp3.OkHttpClient.Builder()
        .proxy(Proxy.NO_PROXY).retryOnConnectionFailure(false).followRedirects(false)
        .followSslRedirects(false).callTimeout(1500, TimeUnit.MILLISECONDS).build();
    static boolean capable(JSONObject capabilities) {
        return capabilities != null && capabilities.optBoolean("server_output_control")
            && capabilities.optBoolean("live_dj");
    }
    static JSONObject fromStatus(String base, JSONObject status) throws Exception {
        String id = status.optString("server_id"), station = status.optString("station_id");
        JSONObject capabilities = status.optJSONObject("capabilities");
        if (id.isEmpty() || station.isEmpty() || !capable(capabilities))
            throw new IOException("This device does not offer live audio reception");
        JSONObject casting = status.optJSONObject("casting");
        String name = status.optString("host_label", casting == null ? "" : casting.optString("host_label"));
        JSONObject record = new JSONObject().put("id", id).put("base", ServerRegistry.base(base))
            .put("station_id", station).put("kind", "receiver")
            .put("name", CastDiscovery.displayLabel(name, "AMP Verse receiver"))
            .put("password_required", status.optBoolean("password_required"))
            .put("capabilities", capabilities).put("observation", status);
        // Retain Library identity when offered; do not require it to receive audio.
        if (!status.optString("library_id").isEmpty()) {
            record.put("library_id", status.getString("library_id"));
            if ("ready".equals(status.optString("catalog_state"))
                && "library_path_v1".equals(capabilities.optString("playlist_snapshot"))) record.put("kind", "library");
        }
        return record;
    }
    static JSONObject probe(String value) throws Exception {
        String base = LibraryDiscovery.normalize(value);
        try (okhttp3.Response response = HTTP.newCall(new okhttp3.Request.Builder().url(base + "/api/status").build()).execute()) {
            if (response.code() != 200 || response.body() == null) throw new IOException("Receiver unavailable");
            try (InputStream input = response.body().byteStream(); ByteArrayOutputStream bytes = new ByteArrayOutputStream()) {
                byte[] buffer = new byte[2048]; int count;
                while ((count = input.read(buffer)) != -1) {
                    if (bytes.size() + count > 65536) throw new IOException("Receiver status is too large");
                    bytes.write(buffer, 0, count);
                }
                return fromStatus(base, new JSONObject(bytes.toString("UTF-8")));
            }
        }
    }
    static List<JSONObject> find() throws Exception {
        List<JSONObject> found = new ArrayList<>();
        Set<String> seen = new HashSet<>();
        for (CastDiscovery.Server server : CastDiscovery.find()) {
            try {
                JSONObject record = probe(server.url);
                if (!server.id.equals(record.getString("id") + "/" + record.getString("station_id"))) continue;
                if (seen.add(record.getString("id"))) found.add(record);
            } catch (IOException unavailable) {
                android.util.Log.i("AMPReceivers", "A discovered host is not a reachable live receiver");
            }
        }
        return found;
    }
}
