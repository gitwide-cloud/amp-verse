package cloud.gitwide.ampverse;
import org.json.*;
import org.junit.Test;
import java.nio.charset.StandardCharsets;
import static org.junit.Assert.*;
public class PhoneMixSectionsTest {
    @Test public void actualFadeCanSelectALaterPreparedLullAndRejectMalformedOptions()throws Exception{
        JSONObject p=fixture();p.getJSONObject("auto_mix_sections").put("exit_candidates",new JSONArray().put(42).put(72));
        assertEquals(42000,PhoneMixSections.exit(p,hype(),24000,120000,1));
        assertEquals(72000,PhoneMixSections.exit(p,hype(),24000,120000,3));
        p.getJSONObject("auto_mix_sections").put("exit_candidates",new JSONArray().put(72).put(42));
        assertEquals(120000,PhoneMixSections.exit(p,hype(),24000,120000,3));
    }
    @Test public void entrySectionScoreDoesNotGetShadowedByWholeTrackScore()throws Exception{
        JSONObject p=fixture().put("perceptual_energy",0.5);assertEquals(0.15,PhoneMixSections.sectionEnergy(p,0),.00001);assertEquals(0.85,PhoneMixSections.sectionEnergy(p,24000),.00001);
        p.getJSONObject("energy_profile").put("version",1);assertTrue(Double.isNaN(PhoneMixSections.sectionEnergy(p,24000)));p.remove("perceptual_energy");assertEquals(0.85,PhoneMixSections.sectionEnergy(p,24000),.00001);
    }
    private JSONObject fixture()throws Exception{try(java.io.InputStream input=getClass().getResourceAsStream("/mix-sections-v1.json")){assertNotNull(input);return new JSONObject(new String(input.readAllBytes(),StandardCharsets.UTF_8));}}
    private JSONObject hype()throws Exception{return new JSONObject().put("style","Hype");}
    @Test public void portableCorePlanEntersStrongPassageAndExitsAtLull()throws Exception{
        JSONObject p=fixture();assertEquals(24000,PhoneMixSections.entry(p,hype(),0));assertEquals(72000,PhoneMixSections.exit(p,hype(),24000,120000,3));assertEquals(120000,PhoneMixSections.exit(p,hype(),90000,120000,3));assertEquals(0,PhoneMixSections.entry(p,new JSONObject().put("style","Chill"),0));
    }
    @Test public void dropHasPriorityOverEarlierBuildAndEndMarker()throws Exception{
        JSONObject p=fixture().put("manual_cues",new JSONArray().put(new JSONObject().put("label","Build").put("seconds",8)).put(new JSONObject().put("label","Drop end").put("seconds",50)).put(new JSONObject().put("label","Big drop").put("seconds",24)));
        assertEquals(24000,PhoneMixSections.entry(p,hype(),0));assertEquals(120000,PhoneMixSections.exit(p,hype(),24000,120000,3));assertEquals(0,PhoneMixSections.entry(p,hype().put("use_manual_cues",false),0));
    }
    @Test public void staleUnknownManualAndTooShortPlansCannotMoveBounds()throws Exception{
        for(String mode:new String[]{"unknown","stale","manual","reviewed","missing-duration","short-passage","short-entry"}){
            JSONObject p=fixture();if(mode.equals("unknown"))p.getJSONObject("auto_mix_sections").put("version",2);if(mode.equals("stale"))p.getJSONObject("auto_mix_sections").put("duration",999);if(mode.equals("manual"))p.put("manual_override",true);if(mode.equals("reviewed"))p.getJSONObject("analysis").put("reviewed",true);if(mode.equals("missing-duration"))p.getJSONObject("analysis").remove("duration");if(mode.equals("short-passage"))p.getJSONObject("auto_mix_sections").put("exit",30);if(mode.equals("short-entry"))p.getJSONObject("auto_mix_sections").put("entry",115);
            if(!mode.equals("short-passage"))assertEquals(mode,0,PhoneMixSections.entry(p,hype(),0));assertEquals(mode,120000,PhoneMixSections.exit(p,hype(),24000,120000,3));
        }
    }
}
