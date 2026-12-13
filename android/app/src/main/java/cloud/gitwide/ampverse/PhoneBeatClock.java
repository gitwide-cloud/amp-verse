package cloud.gitwide.ampverse;

import org.json.JSONArray;
import org.json.JSONObject;
import org.json.JSONTokener;
import org.json.JSONException;

/** Validated source events for the shared native timing policy, not analysis. */
final class PhoneBeatClock {
    static final String FIELD = "reviewed_beat_timeline";
    private static final int MAX_EVENTS = 30000;
    static final int MAX_PREPARATION_CHARS = 4 * 1024 * 1024;
    private final double duration;
    private final double[] beats, downbeats;

    private PhoneBeatClock(double duration, double[] beats, double[] downbeats) {
        this.duration = duration;
        this.beats = beats;
        this.downbeats = downbeats;
    }

    /** Parse the actual metadata snapshot, never the old catch-and-empty adapter. */
    static JSONObject preparation(String raw) {
        if(raw==null||raw.length()>MAX_PREPARATION_CHARS)
            throw new IllegalArgumentException("Source preparation is missing or exceeds the supported size.");
        PreparationJsonBounds.check(raw);
        try {
            JSONTokener input=new JSONTokener(raw);
            Object value=input.nextValue();
            if(!(value instanceof JSONObject)||input.nextClean()!=0)
                throw new IllegalArgumentException("Source preparation must contain one JSON object.");
            return (JSONObject)value;
        } catch(JSONException error) {
            throw new IllegalArgumentException("Source preparation JSON is invalid.",error);
        }
    }

    /** Null means a legacy scalar record. Present-but-invalid is always an error.
     * currentSource must come from the verified current audio/bundle identity. */
    static PhoneBeatClock read(JSONObject preparation, String currentSource) {
        JSONObject legacy = preparation.optJSONObject("extensions");
        if (!preparation.has(FIELD)) {
            if(legacy!=null&&legacy.has(FIELD)) throw invalid("nested storage is not a canonical reviewed record");
            return null;
        }
        Object value = preparation.opt(FIELD);
        if (!(value instanceof JSONObject)) throw invalid("record is invalid");
        JSONObject record = (JSONObject)value;
        requireCurrentSource(preparation,currentSource);
        Object version = record.opt("version");
        if (!(version instanceof Integer || version instanceof Long) || ((Number)version).longValue()!=1
            || !Boolean.TRUE.equals(record.opt("reviewed"))) throw invalid("version or review differs");
        Object source = record.opt("source_sha256");
        if (!(source instanceof String) || !source.equals(currentSource))
            throw invalid("source identity differs");
        JSONObject grid = record.optJSONObject("grid");
        if (grid == null) throw invalid("events are missing");
        double duration = number(grid.opt("duration"));
        if (duration <= 0 || duration > 600) throw invalid("duration is outside the supported range");
        double[] beats = events(grid.optJSONArray("beats"), duration);
        double[] downbeats = events(grid.optJSONArray("downbeats"), duration);
        if (beats.length < 2) throw invalid("at least two beats are required");
        return new PhoneBeatClock(duration, beats, downbeats);
    }

    double duration() { return duration; }
    double[] beats() { return beats.clone(); }
    double[] downbeats() { return downbeats.clone(); }

    static void requireCurrentSource(JSONObject preparation, String currentSource) {
        if (Boolean.TRUE.equals(preparation.opt("sync_source_changed")) || !sha(currentSource)
            || !currentSource.equals(preparation.opt("source_sha256")))
            throw invalid("source identity differs or audio source changed");
    }

    private static double[] events(JSONArray array, double duration) {
        if (array == null || array.length() > MAX_EVENTS) throw invalid("event list is missing or too large");
        double[] values = new double[array.length()];
        for (int i=0; i<values.length; i++) {
            double value = number(array.opt(i));
            if (value < 0 || value > duration || i > 0 && value <= values[i-1])
                throw invalid("events are unordered or outside the song");
            values[i] = value;
        }
        return values;
    }
    private static double number(Object value) {
        if (!(value instanceof Number) || !Double.isFinite(((Number)value).doubleValue()))
            throw invalid("a time is not a finite number");
        return ((Number)value).doubleValue();
    }
    private static boolean sha(String value) { return value != null && value.matches("[0-9a-f]{64}"); }
    private static IllegalArgumentException invalid(String reason) {
        return new IllegalArgumentException("Reviewed beat grid: " + reason + ".");
    }
}
