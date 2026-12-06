package cloud.gitwide.ampverse;

import org.json.*;

/** Platform-free library target contract, shared by synchronization and playback adapters. */
final class LoudnessTarget {
  static final double DEFAULT=-14;
  static double validate(double target) {
    if(!Double.isFinite(target)||target < -24 || target > -9)throw new IllegalArgumentException("Playback target must be -24 to -9 LUFS");
    return target;
  }
  static double resolve(Double source,java.util.function.DoubleSupplier local) {
    return validate(source==null?local.getAsDouble():source);
  }
  static double config(JSONObject config)throws JSONException {
    if(config==null)return DEFAULT;
    if(config.length()!=2||!(config.opt("version") instanceof Number)||config.getDouble("version")!=1||!(config.opt("target_lufs") instanceof Number))
      throw new JSONException("Unsupported playback target settings");
    try{return validate(config.getDouble("target_lufs"));}catch(IllegalArgumentException invalid){throw new JSONException(invalid.getMessage());}
  }
  static double offline(JSONObject album)throws JSONException {
    // Older offline catalogs contain items directly, without a source wrapper.
    if(!album.has("source"))return DEFAULT;
    JSONObject source=album.optJSONObject("source");
    if(source==null)throw new JSONException("Invalid offline source metadata");
    return envelope(source);
  }
  static double envelope(JSONObject message)throws JSONException {
    if(message.has("playback")&&message.optJSONObject("playback")==null)throw new JSONException("Invalid playback target settings");
    return config(message.optJSONObject("playback"));
  }
}
