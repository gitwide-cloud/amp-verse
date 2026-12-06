package cloud.gitwide.ampverse;

import androidx.media3.common.MediaItem;
import org.json.JSONArray;
import org.json.JSONObject;

/** Immutable, session-only measurement snapshot. Never writes preparation or invents LUFS. */
final class StreamLoudness {
  static final String PROBE_EXTRA="amp-session-probe-lufs";
  static final String LOCAL_TARGET_EXTRA="amp-session-local-target";
  final String source,mediaId;
  final Double gainDb;
  final float linear;

  StreamLoudness(String source, Double gainDb) { this(source,source,gainDb); }
  StreamLoudness(String source,String mediaId,Double gainDb) {
    if (source == null || source.isEmpty() || source.length() > 4096 || mediaId==null || mediaId.isEmpty() || mediaId.length()>4096
        || gainDb != null && (!Double.isFinite(gainDb) || gainDb < -12 || gainDb > 9))
      throw new IllegalArgumentException("Invalid stream loudness");
    this.source = source;
    this.mediaId = mediaId;
    this.gainDb = gainDb;
    linear = gainDb == null ? 1 : (float)Math.pow(10, gainDb / 20);
  }

  static String identity(MediaItem item) {
    return !item.mediaId.isEmpty()?item.mediaId:item.localConfiguration==null?"unidentified-stream":item.localConfiguration.uri.toString();
  }
  static StreamLoudness from(MediaItem item, double target) {
    String source = identity(item);
    JSONObject preparation;
    try {
      preparation = new JSONObject(item.mediaMetadata.extras == null ? "{}"
          : item.mediaMetadata.extras.getString("amp-preparation", "{}"));
    } catch (Exception invalid) { preparation = new JSONObject(); }
    double selected=PlaybackLoudness.target(item,target);
    StreamLoudness saved=from(source,preparation,selected);
    if(saved.gainDb!=null)return saved;
    if(preparation.has("mix_loudness")||preparation.has("loudness"))return saved;
    if(item.mediaMetadata.extras!=null&&item.mediaMetadata.extras.containsKey(PROBE_EXTRA)){
      Object value=item.mediaMetadata.extras.get(PROBE_EXTRA);
      if(!(value instanceof Number)||!Double.isFinite(((Number)value).doubleValue()))
        throw new IllegalArgumentException("Invalid session loudness measurement");
      return new StreamLoudness(source,Math.max(-12,Math.min(9,selected-((Number)value).doubleValue())));
    }
    return saved;
  }

  static StreamLoudness from(String source, JSONObject preparation, double target) {
    if (!Double.isFinite(target) || target < -24 || target > -9)
      throw new IllegalArgumentException("Playback target must be -24 to -9 LUFS");
    if (preparation.optBoolean("sync_source_changed") && !preparation.optBoolean("manual_override"))
      return new StreamLoudness(source, null);
    JSONObject measurement;
    if (preparation.has("mix_loudness")) {
      measurement = preparation.optJSONObject("mix_loudness");
      if (measurement == null || number(measurement,"version") != 1
          || !rangesValid(measurement.optJSONArray("ranges"))) return new StreamLoudness(source, null);
    } else measurement = preparation.optJSONObject("loudness");
    if (!valid(measurement)) return new StreamLoudness(source, null);
    double lufs = measurement.optDouble("integrated_lufs");
    return new StreamLoudness(source, Math.max(-12, Math.min(9, target - lufs)));
  }

  private static double number(JSONObject object, String key) {
    Object value = object.opt(key);
    return value instanceof Number ? ((Number)value).doubleValue() : Double.NaN;
  }

  private static boolean valid(JSONObject value) {
    return value != null && Double.isFinite(number(value,"integrated_lufs"))
        && Double.isFinite(number(value,"true_peak_dbtp"))
        && Double.isFinite(number(value,"lra_lu")) && number(value,"lra_lu") >= 0;
  }

  private static boolean rangesValid(JSONArray ranges) {
    if (ranges == null || ranges.length() == 0 || ranges.length() > 128) return false;
    double previous = 0;
    for (int i = 0; i < ranges.length(); i++) {
      JSONArray range = ranges.optJSONArray(i);
      if (range == null || range.length() != 2 || !(range.opt(0) instanceof Number)
          || !(range.opt(1) instanceof Number)) return false;
      double start = range.optDouble(0), end = range.optDouble(1);
      if (!Double.isFinite(start) || !Double.isFinite(end) || start < previous || end <= start || end > 21600)
        return false;
      previous = end;
    }
    return true;
  }
}
