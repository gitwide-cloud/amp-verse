package cloud.gitwide.ampverse;

import static org.junit.Assert.*;
import org.junit.Test;
import org.json.*;
public final class LoudnessTargetTest {
  @Test public void oldLibraryDefaultAndValidatedCustomTargetAreExplicit()throws Exception {
    assertEquals(-14,LoudnessTarget.envelope(new JSONObject()),0);
    assertEquals(-16,LoudnessTarget.config(new JSONObject().put("version",1).put("target_lufs",-16)),0);
    assertEquals(-24,LoudnessTarget.validate(-24),0);assertEquals(-9,LoudnessTarget.validate(-9),0);
  }
  @Test public void malformedPublishedSettingsNeverBecomeADefault()throws Exception {
    for(Object value:new Object[]{JSONObject.NULL,"bad",new JSONObject().put("version",2).put("target_lufs",-14),new JSONObject().put("version",1).put("target_lufs","-16"),new JSONObject().put("version",1).put("target_lufs",-1),new JSONObject().put("version",1).put("target_lufs",-14).put("unknown",true)}){
      assertThrows(JSONException.class,()->LoudnessTarget.envelope(new JSONObject().put("playback",value)));
    }
    assertThrows(IllegalArgumentException.class,()->LoudnessTarget.validate(Double.NaN));
  }
  @Test public void independentServerTargetDoesNotReadABrokenPhonePreference() {
    assertEquals(-16,LoudnessTarget.resolve(-16.,()->{throw new IllegalArgumentException("Broken phone setting");}),0);
    assertEquals(-18,LoudnessTarget.resolve(null,()->-18),0);
    assertThrows(IllegalArgumentException.class,()->LoudnessTarget.resolve(-1.,()->-14));
  }
  @Test public void legacyOfflineCatalogHasExplicitDefaultButMalformedNewSourcesFail()throws Exception {
    assertEquals(-14,LoudnessTarget.offline(new JSONObject().put("items",new JSONArray())),0);
    assertEquals(-16,LoudnessTarget.offline(new JSONObject().put("source",new JSONObject().put("playback",new JSONObject().put("version",1).put("target_lufs",-16)))),0);
    for(Object source:new Object[]{JSONObject.NULL,"broken",new JSONObject().put("playback",JSONObject.NULL)})
      assertThrows(JSONException.class,()->LoudnessTarget.offline(new JSONObject().put("source",source)));
  }
}
