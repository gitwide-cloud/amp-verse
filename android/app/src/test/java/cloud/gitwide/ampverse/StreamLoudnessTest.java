package cloud.gitwide.ampverse;

import static org.junit.Assert.*;
import org.json.*;
import org.junit.Test;

public final class StreamLoudnessTest {
  private static JSONObject measured(double lufs) throws Exception {
    return new JSONObject().put("integrated_lufs",lufs).put("true_peak_dbtp",-.1).put("lra_lu",8);
  }
  @Test public void dynamicSongBoostUsesTargetNotPeakCapAndRespectsLimits() throws Exception {
    StreamLoudness quiet = StreamLoudness.from("quiet",new JSONObject().put("loudness",measured(-18)),-14);
    assertEquals(4, quiet.gainDb, 0);
    assertEquals(Math.pow(10,4./20),quiet.linear,1e-6);
    assertEquals(9,StreamLoudness.from("quiet",new JSONObject().put("loudness",measured(-40)),-14).gainDb,0);
    assertEquals(-12,StreamLoudness.from("loud",new JSONObject().put("loudness",measured(0)),-14).gainDb,0);
  }
  @Test public void mainSectionsTakePrecedenceAndBadMeasurementStaysUnknown() throws Exception {
    JSONObject prep = new JSONObject().put("loudness",measured(-24));
    JSONObject mix = measured(-16).put("version",1).put("ranges",new JSONArray("[[10,20],[30,50]]"));
    prep.put("mix_loudness",mix);
    assertEquals(2,StreamLoudness.from("song",prep,-14).gainDb,0);
    mix.put("ranges",new JSONArray("[[10,20],[15,30]]"));
    assertNull(StreamLoudness.from("song",prep,-14).gainDb);
    assertEquals(1,StreamLoudness.from("song",new JSONObject(),-14).linear,0);
  }
  @Test public void snapshotIsImmutableAndChangedSyncSourceCannotReuseOldMeasurement() throws Exception {
    JSONObject prep = new JSONObject().put("loudness",measured(-18));
    StreamLoudness snapshot = StreamLoudness.from("first",prep,-14);
    prep.getJSONObject("loudness").put("integrated_lufs",-10);
    assertEquals(4,snapshot.gainDb,0);
    prep.put("sync_source_changed",true);
    assertNull(StreamLoudness.from("changed",prep,-14).gainDb);
  }
  @Test public void invalidTargetAndNumericStringsAreRejected() throws Exception {
    try { StreamLoudness.from("song",new JSONObject(),Double.NaN);fail(); }
    catch(IllegalArgumentException expected) {}
    assertNull(StreamLoudness.from("song",new JSONObject().put("loudness",measured(-18).put("integrated_lufs","-18")),-14).gainDb);
  }
  @Test public void media3OutputQueueCarriesOldSnapshotThroughIncomingPreload() {
    androidx.media3.common.util.TimedValueQueue<androidx.media3.common.Format> queue = new androidx.media3.common.util.TimedValueQueue<>();
    androidx.media3.common.Format base = new androidx.media3.common.Format.Builder().setSampleRate(48000).build();
    queue.add(0,StreamAudioRenderer.stamp(base,new StreamLoudness("old-period",6.0)));
    queue.add(1000000,StreamAudioRenderer.stamp(base,new StreamLoudness("new-period",-3.0)));
    StreamLoudness outgoing=StreamAudioRenderer.snapshot(queue.pollFloor(500000));
    assertEquals("old-period",outgoing.source); assertEquals(6,outgoing.gainDb,0);
    StreamLoudness incoming=StreamAudioRenderer.snapshot(queue.pollFloor(1000000));
    assertEquals("new-period",incoming.source); assertEquals(-3,incoming.gainDb,0);
  }
}
