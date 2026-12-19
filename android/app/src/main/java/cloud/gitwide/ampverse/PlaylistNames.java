package cloud.gitwide.ampverse;

import java.util.HashMap;
import java.util.Locale;
import java.util.Map;
import org.json.JSONObject;

/**
 * Finds the phone's own copy of a playlist song by name. Server playlists
 * keep each entry's artist, title and version in {@code _amp_names}, keyed by
 * the server path; an entry the phone hasn't mapped to a file plays the phone
 * song with the same artist, title and version, else the original version.
 */
final class PlaylistNames {
    private PlaylistNames() {}

    private static final String[][] VERSIONS = {
        {"official music video", "Music video"}, {"music video", "Music video"}, {"official video", "Music video"},
        {"radio edit", "Radio edit"}, {"radio version", "Radio edit"}, {"extended", "Extended mix"},
        {"acoustic", "Acoustic"}, {"unplugged", "Acoustic"}, {"instrumental", "Instrumental"},
        {"remix", "Remix"}, {"live", "Live"}, {"clean", "Clean"}, {"demo", "Demo"},
    };

    static String norm(String text) {
        StringBuilder out = new StringBuilder();
        for (char c : (text == null ? "" : text).toLowerCase(Locale.ROOT).toCharArray()) out.append(Character.isLetterOrDigit(c) ? c : ' ');
        StringBuilder joined = new StringBuilder();
        for (String w : out.toString().trim().split("\\s+")) { if (w.isEmpty() || w.equals("the")) continue; if (joined.length() > 0) joined.append(' '); joined.append(w); }
        return joined.toString();
    }

    static String firstArtist(String credit) {
        String c = credit == null ? "" : credit;
        String lower = c.toLowerCase(Locale.ROOT);
        int end = c.length();
        for (String m : new String[]{" feat", " ft.", " featuring", ",", " & ", ";", " x "}) { int at = lower.indexOf(m); if (at >= 0) end = Math.min(end, at); }
        return c.substring(0, end).trim();
    }

    /** The version a title names ("Song (Live)" → Live), or "" for the original. */
    static String version(String title) {
        String lower = title == null ? "" : title.toLowerCase(Locale.ROOT);
        StringBuilder notes = new StringBuilder();
        int depth = 0;
        for (char c : lower.toCharArray()) {
            if (c == '(' || c == '[') { depth++; notes.append(' '); }
            else if (c == ')' || c == ']') depth = Math.max(0, depth - 1);
            else if (depth > 0) notes.append(c);
        }
        int dash = lower.indexOf(" - ");
        if (dash >= 0) notes.append(' ').append(lower.substring(dash + 3));
        String n = " " + notes + " ";
        for (String[] v : VERSIONS) if (n.contains(v[0])) {
            if (v[1].equals("Live") && !n.matches("(?s).*\\blive\\b.*")) continue;
            return v[1];
        }
        return "";
    }

    /** The title without bracketed notes, " - Live" tails or "feat." credits. */
    static String base(String title) {
        String t = title == null ? "" : title;
        t = t.replaceAll("\\s*[\\(\\[][^\\)\\]]*[\\)\\]]", "");
        int dash = t.indexOf(" - ");
        if (dash >= 0 && !version(t.substring(dash)).isEmpty()) t = t.substring(0, dash);
        String lower = t.toLowerCase(Locale.ROOT);
        for (String m : new String[]{" feat. ", " ft. ", " featuring "}) { int at = lower.indexOf(m); if (at >= 0) { t = t.substring(0, at); lower = t.toLowerCase(Locale.ROOT); } }
        return t.trim();
    }

    static String key(String artist, String title, String version) {
        return norm(firstArtist(artist)) + "\n" + norm(title) + "\n" + norm(version);
    }

    /** Phone songs by name key; the first song of each name wins. */
    static <T> Map<String, T> index(Iterable<T> songs, java.util.function.Function<T, String[]> artistTitle) {
        Map<String, T> out = new HashMap<>();
        for (T song : songs) {
            String[] at = artistTitle.apply(song);
            if (at == null || at[1] == null || at[1].trim().isEmpty()) continue;
            String k = key(at[0], base(at[1]), version(at[1]));
            if (!out.containsKey(k)) out.put(k, song);
        }
        return out;
    }

    /** The phone song for a stored name: same version, else the original. */
    static <T> T find(Map<String, T> index, JSONObject name) {
        if (name == null) return null;
        String artist = name.optString("artist"), title = name.optString("title"), version = name.optString("version");
        if (norm(firstArtist(artist)).isEmpty() || norm(title).isEmpty()) return null;
        T exact = index.get(key(artist, title, version));
        return exact != null ? exact : index.get(key(artist, title, ""));
    }
}
