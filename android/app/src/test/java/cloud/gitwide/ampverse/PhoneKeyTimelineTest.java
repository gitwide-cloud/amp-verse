package cloud.gitwide.ampverse;
import org.json.*;
import org.junit.Test;
import java.nio.charset.StandardCharsets;
import static org.junit.Assert.*;
public class PhoneKeyTimelineTest {
    private JSONObject fixture()throws Exception{try(java.io.InputStream input=getClass().getResourceAsStream("/key-timeline-v1.json")){assertNotNull(input);return new JSONObject(new String(input.readAllBytes(),StandardCharsets.UTF_8));}}
    private void invalid(JSONObject p){try{PhoneKeyTimeline.at(p,8);fail("Invalid timeline accepted");}catch(IllegalArgumentException expected){assertFalse(expected.getMessage().isEmpty());}}
    @Test public void sharedSourceFixtureUsesActualPointsWithoutMutation()throws Exception{
        JSONObject p=fixture();String before=p.toString();assertEquals(20,PhoneKeyTimeline.at(p,8).code);assertEquals(15,PhoneKeyTimeline.at(p,16).code);assertEquals(.9,PhoneKeyTimeline.at(p,32).confidence,1e-9);assertEquals(before,p.toString());
    }
    @Test public void exclusiveExitUsesLastAudiblePassage()throws Exception{
        JSONObject p=fixture();assertEquals(15,PhoneKeyTimeline.at(p,16).code);assertEquals(20,PhoneKeyTimeline.before(p,16).code);assertEquals(20,PhoneKeyTimeline.before(p,0).code);
        p.put("key_source","manual");assertEquals(20,PhoneKeyTimeline.before(p,16).code);
    }
    @Test public void unknownPassageNeverBorrowsWholeTrackKey()throws Exception{
        JSONObject p=fixture(),s=p.getJSONObject("key_timeline").getJSONArray("segments").getJSONObject(1);
        s.put("key",JSONObject.NULL).put("harmonic_key",JSONObject.NULL).put("confidence",0);assertEquals(0,PhoneKeyTimeline.at(p,24).code);
    }
    @Test public void manualApprovalAndLegacyReviewedDurationHaveParity()throws Exception{
        JSONObject p=fixture();p.put("manual_override",true);assertEquals(20,PhoneKeyTimeline.at(p,24).code);
        p.getJSONObject("key_timeline").put("reviewed",true);p.remove("analysis");assertEquals(15,PhoneKeyTimeline.at(p,24).code);
        p.put("key_source","manual");assertEquals(20,PhoneKeyTimeline.at(p,24).code);
    }
    @Test public void validatedCursorKeepsItsSnapshotAndNewReadersSeeChanges()throws Exception{
        JSONObject p=fixture();PhoneKeyTimeline.Cursor cursor=PhoneKeyTimeline.read(p);
        p.getJSONObject("key_timeline").getJSONArray("segments").getJSONObject(1).put("harmonic_key","8B");
        assertEquals(15,cursor.at(24).code);assertEquals(20,PhoneKeyTimeline.read(p).at(24).code);
        p.put("key_source","manual");p.getJSONObject("key_timeline").put("version",999);
        assertEquals(20,PhoneKeyTimeline.at(p,24).code);assertEquals(1,PhoneKeyTimeline.at(p,24).confidence,0);
    }
    @Test public void staleVersionAndMalformedSectionEvidenceAreRejected()throws Exception{
        JSONObject p=fixture();p.put("source_sha256","b".repeat(64));invalid(p);
        p=fixture();p.getJSONObject("key_timeline").put("version","1");invalid(p);
        p=fixture();p.getJSONObject("key_timeline").put("duration","32");invalid(p);
        p=fixture();p.getJSONObject("key_timeline").put("section_keys",JSONObject.NULL);invalid(p);
        p=fixture();p.getJSONObject("key_timeline").getJSONArray("segments").getJSONObject(1).put("start",15);invalid(p);
        p=fixture();p.remove("analysis");invalid(p);
    }
}
