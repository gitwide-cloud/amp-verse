package cloud.gitwide.ampverse;

import org.json.JSONException;
import org.json.JSONObject;

/** Event-boundary counters, read outside rendering. Peak maximum is explicitly session-wide. */
final class LimiterReport {
  private final OwnedPcmMixer mixer;
  private final OwnedMasterLimiter.Snapshot baseline;
  LimiterReport(OwnedPcmMixer mixer) {
    this.mixer = mixer;
    baseline = mixer.limiterSnapshot();
  }
  JSONObject finish() throws JSONException {
    OwnedMasterLimiter.Snapshot current=mixer.limiterSnapshot();
    if(baseline==null||current==null)throw new JSONException("Limiter counter snapshot unavailable");
    long deltaLimited = current.limited-baseline.limited;
    long deltaHeavy = current.heavy-baseline.heavy;
    return new JSONObject().put("limited_frames",deltaLimited)
        .put("heavily_limited_frames",deltaHeavy).put("heavy_limiting",deltaHeavy>0)
        .put("session_max_reduction_db",current.maximumDb).put("ceiling_dbtp",-1.5);
  }
}
