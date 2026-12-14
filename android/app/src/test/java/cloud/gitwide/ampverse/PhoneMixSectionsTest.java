package cloud.gitwide.ampverse;
import org.json.*;
import org.junit.Test;
import java.nio.charset.StandardCharsets;
import static org.junit.Assert.*;
public class PhoneMixSectionsTest {
    @Test public void newKeyEngineKeepsExistingSectionSemantics()throws Exception{
        JSONObject p=fixture();
        for(String engine:new String[]{"amp-prep-heuristic-6","amp-prep-heuristic-7"}){
            p.getJSONObject("analysis").put("engine",engine);
            p.getJSONObject("auto_mix_sections").put("engine",engine);
            assertEquals(24000,PhoneMixSections.entry(p,hype(),0));
            assertEquals(72000,PhoneMixSections.exit(p,hype(),24000,120000,3));
        }
        p.getJSONObject("analysis").put("engine","unknown");
        p.getJSONObject("auto_mix_sections").put("engine","unknown");
        assertEquals(0,PhoneMixSections.entry(p,hype(),0));
    }
    @Test public void functionalVersionKeepsTheNormalizedEnergyScale()throws Exception{
        JSONObject p=fixture();double before=PhoneMixSections.sectionEnergy(p,24000);
        p.getJSONObject("energy_profile").put("version",3);
        assertTrue(PhoneMixSections.comparableProfile(p));
        assertEquals(before,PhoneMixSections.sectionEnergy(p,24000),.00001);
        p.getJSONObject("energy_profile").put("version",4);assertFalse(PhoneMixSections.comparableProfile(p));
        p.getJSONObject("energy_profile").put("version","3");assertFalse(PhoneMixSections.comparableProfile(p));
    }
    @Test public void topLevelPreparationWinsOverLegacyNestedFieldsWithoutMutatingEither()throws Exception{
        JSONObject p=fixture(),nested=new JSONObject().put("energy",0.9).put("energy_profile",new JSONObject().put("version",1));
        p.put("extensions",nested).put("energy",0.3).put("energy_source","manual").put("perceptual_energy",0.7);
        String before=p.toString();
        assertEquals(0.3,PhoneMixSections.trackEnergy(p),.00001);assertTrue(PhoneMixSections.comparableProfile(p));
        assertEquals(0.85,PhoneMixSections.sectionEnergy(p,24000),.00001);assertEquals(before,p.toString());
        p.remove("energy_source");assertEquals(0.7,PhoneMixSections.trackEnergy(p),.00001);
        p.getJSONObject("energy_profile").put("version","2");assertFalse(PhoneMixSections.comparableProfile(p));
        p.getJSONObject("energy_profile").put("version",2.0);assertFalse(PhoneMixSections.comparableProfile(p));
    }
    @Test public void legacyGeneratedTrackEnergyIsUnknownButProtectedAndManualValuesSurvive()throws Exception{
        JSONObject p=new JSONObject().put("energy",0.8).put("energy_profile",new JSONObject().put("version",1));
        assertTrue(Double.isNaN(PhoneMixSections.trackEnergy(p)));
        p.put("manual_override",true);assertEquals(0.8,PhoneMixSections.trackEnergy(p),.00001);
        p.remove("manual_override");p.remove("energy_profile");assertEquals(0.8,PhoneMixSections.trackEnergy(p),.00001);
        JSONObject analysis=new JSONObject().put("engine","amp-prep-heuristic-5").put("reviewed",false);p.put("analysis",analysis);
        assertTrue(Double.isNaN(PhoneMixSections.trackEnergy(p)));
        analysis.put("reviewed",true);assertEquals(0.8,PhoneMixSections.trackEnergy(p),.00001);
        analysis.put("reviewed",false);p.put("perceptual_energy",0.2);assertEquals(0.2,PhoneMixSections.trackEnergy(p),.00001);
        p.put("energy_source","manual");assertEquals(0.8,PhoneMixSections.trackEnergy(p),.00001);
        p.remove("energy");assertTrue(Double.isNaN(PhoneMixSections.trackEnergy(p)));
    }
    @Test public void actualFadeCanSelectALaterPreparedLullAndRejectMalformedOptions()throws Exception{
        JSONObject p=fixture();p.getJSONObject("auto_mix_sections").put("exit_candidates",new JSONArray().put(42).put(72));
        assertEquals(42000,PhoneMixSections.exit(p,hype(),24000,120000,1));
        assertEquals(72000,PhoneMixSections.exit(p,hype(),24000,120000,3));
        p.getJSONObject("auto_mix_sections").put("exit_candidates",new JSONArray().put(72).put(42));
        assertEquals(120000,PhoneMixSections.exit(p,hype(),24000,120000,3));
    }
    @Test public void entrySectionScoreDoesNotGetShadowedByWholeTrackScore()throws Exception{
        JSONObject p=fixture().put("perceptual_energy",0.5);assertEquals(0.15,PhoneMixSections.sectionEnergy(p,0),.00001);assertEquals(0.85,PhoneMixSections.sectionEnergy(p,24000),.00001);
        p.getJSONObject("energy_profile").put("version",1);assertTrue(Double.isNaN(PhoneMixSections.sectionEnergy(p,24000)));p.remove("perceptual_energy");assertTrue("Legacy raw sections stay incomparable without a track score",Double.isNaN(PhoneMixSections.sectionEnergy(p,24000)));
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
