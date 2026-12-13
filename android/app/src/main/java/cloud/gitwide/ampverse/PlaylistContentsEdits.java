package cloud.gitwide.ampverse;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

/** Non-destructive playlist-entry edits shared by the contents view and Dislike. */
final class PlaylistContentsEdits {
    private PlaylistContentsEdits() {}

    static boolean included(JSONObject document, String song) throws JSONException {
        JSONArray excluded = exclusions(document);
        for (int index = 0; index < excluded.length(); index++) {
            if (song.equals(excluded.getString(index))) return false;
        }
        return true;
    }

    static java.util.Set<String> excludedSet(JSONObject document) throws JSONException {
        java.util.Set<String> result = new java.util.HashSet<>();
        JSONArray values = exclusions(document);
        for (int index = 0; index < values.length(); index++) result.add(values.getString(index));
        return result;
    }

    static JSONObject include(JSONObject document, String song, boolean included) throws JSONException {
        if (song == null || song.trim().isEmpty()) throw new JSONException("Song identity is missing");
        JSONObject next = new JSONObject(document.toString());
        JSONArray before = exclusions(next), after = new JSONArray();
        for (int index = 0; index < before.length(); index++) {
            String existing = before.getString(index);
            if (!song.equals(existing)) after.put(existing);
        }
        if (!included) after.put(song);
        next.put("excluded", after);
        return next;
    }

    private static JSONArray exclusions(JSONObject document) throws JSONException {
        if (!document.has("excluded")) return new JSONArray();
        return document.getJSONArray("excluded");
    }

    static JSONObject move(JSONObject document, int from, int to) throws JSONException {
        JSONObject next = new JSONObject(document.toString());
        String field = entryField(next);
        JSONArray entries = next.getJSONArray(field);
        checkIndex(entries, from);
        checkIndex(entries, to);
        Object moved = entries.get(from);
        JSONArray remaining = new JSONArray(), ordered = new JSONArray();
        for (int index = 0; index < entries.length(); index++) {
            if (index != from) remaining.put(entries.get(index));
        }
        int cursor = 0;
        for (int index = 0; index < entries.length(); index++) {
            ordered.put(index == to ? moved : remaining.get(cursor++));
        }
        next.put(field, ordered);
        return next;
    }

    static JSONObject remove(JSONObject document, int index) throws JSONException {
        JSONObject next = new JSONObject(document.toString());
        String field = entryField(next);
        JSONArray entries = next.getJSONArray(field), retained = new JSONArray();
        checkIndex(entries, index);
        for (int position = 0; position < entries.length(); position++) {
            if (position != index) retained.put(entries.get(position));
        }
        next.put(field, retained);
        return next;
    }

    /** Resolve the current saved membership over downloaded audio, without deleting files. */
    static int[] offlineOrder(JSONObject document, boolean smart, JSONArray downloadedKeys) throws JSONException {
        java.util.List<Integer> order = new java.util.ArrayList<>();
        if (smart) {
            java.util.Set<String> excluded = excludedSet(document);
            for (int index = 0; index < downloadedKeys.length(); index++) {
                if (!excluded.contains(downloadedKeys.getString(index))) order.add(index);
            }
        } else {
            java.util.Map<String, Integer> available = new java.util.LinkedHashMap<>();
            for (int index = 0; index < downloadedKeys.length(); index++) {
                available.putIfAbsent(downloadedKeys.getString(index), index);
            }
            JSONArray entries = document.getJSONArray("tracks");
            for (int index = 0; index < entries.length(); index++) {
                Integer found = available.get(entries.getJSONObject(index).getString("track_key"));
                if (found != null) order.add(found);
            }
        }
        int[] result = new int[order.size()];
        for (int index = 0; index < result.length; index++) result[index] = order.get(index);
        return result;
    }

    private static String entryField(JSONObject document) throws JSONException {
        String field = document.has("tracks") ? "tracks" : "songs";
        document.getJSONArray(field);
        return field;
    }

    private static void checkIndex(JSONArray entries, int index) throws JSONException {
        if (index < 0 || index >= entries.length()) throw new JSONException("Playlist changed; reopen the song list");
    }
}
