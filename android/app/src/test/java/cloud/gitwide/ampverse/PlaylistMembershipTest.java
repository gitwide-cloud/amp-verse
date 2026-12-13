package cloud.gitwide.ampverse;
import org.json.*;import org.junit.Test;import static org.junit.Assert.*;
public class PlaylistMembershipTest {
 @Test public void smartServerExclusionsApplyToStreamedAndMappedAudioWithoutChangingOtherSongs()throws Exception {
  JSONObject document=new JSONObject().put("excluded",new JSONArray().put("server-a")),mappings=new JSONObject().put("server-a","phone-a");
  PlaylistMembership policy=PlaylistMembership.capture(document,true,true,mappings);
  assertFalse(policy.allows("streamed-a","server-a"));assertFalse(policy.allows("phone-a",""));assertTrue(policy.allows("phone-b","server-b"));
  PlaylistMembership restored=PlaylistMembership.capture(PlaylistContentsEdits.include(document,"server-a",true),true,true,mappings);assertTrue(restored.allows("phone-a","server-a"));
 }
 @Test public void regularServerRemovalIsRespectedForAlreadyStagedCandidates()throws Exception {
  JSONObject document=new JSONObject().put("tracks",new JSONArray().put(new JSONObject().put("track_key","b")));
  PlaylistMembership policy=PlaylistMembership.capture(document,false,true,new JSONObject().put("b","phone-b"));
  assertFalse(policy.allows("phone-a","a"));assertTrue(policy.allows("phone-b",""));assertTrue(policy.allows("streamed-b","b"));assertFalse(PlaylistMembership.unavailable().allows("phone-b","b"));
 }
 @Test public void localRegularMembershipUsesPhoneIds()throws Exception {
  PlaylistMembership policy=PlaylistMembership.capture(new JSONObject().put("songs",new JSONArray().put("a")),false,false,new JSONObject());
  assertTrue(policy.allows("a",""));assertFalse(policy.allows("b",""));
 }
}
