package cloud.gitwide.ampverse;

import org.json.JSONObject;
import org.junit.Test;
import static org.junit.Assert.*;

public class PhoneSourceTimingTest {
    @Test public void boundedSyntaxHandlesEscapesAndRefusesDeepOrLenientMetadataBeforeParsing() throws Exception {
        String atLimit="{\"extra\":"+"[".repeat(PreparationJsonBounds.MAX_DEPTH-1)+"0"+"]".repeat(PreparationJsonBounds.MAX_DEPTH-1)+"}";
        assertNotNull(PhoneBeatClock.preparation(atLimit));
        String deep="{\"extra\":"+"[".repeat(10000)+"0"+"]".repeat(10000)+"}";
        assertThrows(IllegalArgumentException.class,()->PhoneBeatClock.preparation(deep));
        String text="[".repeat(1000)+"escaped quote\" backslash\\ } ]";
        assertEquals(text,PhoneBeatClock.preparation(new JSONObject().put("text",text).toString()).getString("text"));
        for(String invalid:new String[]{"{'extra':1}","{\"extra\":/*comment*/1}","{\"extra\":01}","{\"extra\":[1,]}","{\"extra\":1e+}","{bare\":[]}"})
            assertThrows(IllegalArgumentException.class,()->PhoneBeatClock.preparation(invalid));
        assertNotNull(PhoneBeatClock.preparation("{\"n\":"+"1".repeat(128)+"}"));
        assertThrows(IllegalArgumentException.class,()->PhoneBeatClock.preparation("{\"n\":"+"1".repeat(129)+"}"));
    }
    @Test public void malformedRawMetadataCannotBeReplacedByAnEmptyLegacyRecord() {
        for(String raw:new String[]{null,"{","[]","null","{}x"})
            assertThrows(IllegalArgumentException.class,()->PhoneSourceTiming.before(raw,"","{}","",0.,8.,PhoneSourceTiming.Timing.BEAT,1.,1.,()->true));
        String maximum="{}"+" ".repeat(PhoneBeatClock.MAX_PREPARATION_CHARS-2);
        assertFalse(PhoneSourceTiming.before(maximum,"","{}","",0.,8.,PhoneSourceTiming.Timing.BEAT,1.,1.,()->true).isPresent());
        assertThrows(IllegalArgumentException.class,()->PhoneSourceTiming.before(maximum+" ","","{}","",0.,8.,PhoneSourceTiming.Timing.BEAT,1.,1.,()->true));
    }
    private JSONObject scalar() throws Exception {
        return new JSONObject().put("bpm",120).put("beat_offset",0.)
            .put("analysis",new JSONObject().put("tempo_confidence",.65));
    }
    @Test public void legacyAndImmediateRemainExplicitWithoutLoadingNativeOrApprovingAnything() throws Exception {
        JSONObject a=scalar(),b=scalar();
        String before=a.toString();
        assertFalse(PhoneSourceTiming.before(a.toString(),"",b.toString(),"",0.,8.,PhoneSourceTiming.Timing.BEAT,1.,1.,()->true).isPresent());
        a.put(PhoneBeatClock.FIELD,new JSONObject().put("version",999));
        assertFalse(PhoneSourceTiming.before(a.toString(),"",b.toString(),"",0.,8.,PhoneSourceTiming.Timing.IMMEDIATE,1.,1.,()->true).isPresent());
        a.remove(PhoneBeatClock.FIELD);
        assertEquals(before,a.toString());
        assertThrows(IllegalArgumentException.class,()->PhoneSourceTiming.before(a.toString(),"",b.toString(),"",Double.NaN,8.,PhoneSourceTiming.Timing.IMMEDIATE,1.,1.,()->true));
    }
    @Test public void presentInvalidRecordCannotTakeLegacyRoute() throws Exception {
        JSONObject a=scalar().put(PhoneBeatClock.FIELD,JSONObject.NULL),b=scalar();
        assertThrows(IllegalArgumentException.class,()->PhoneSourceTiming.before(a.toString(),"",b.toString(),"",0.,8.,PhoneSourceTiming.Timing.BEAT,1.,1.,()->true));
    }
    @Test public void scalarReliabilityMatchesReviewedAndMeasuredCoreRules() throws Exception {
        JSONObject p=scalar();
        assertTrue(PhoneSourceTiming.reliableScalar(p));
        p.getJSONObject("analysis").put("tempo_confidence",.5);
        assertFalse(PhoneSourceTiming.reliableScalar(p));
        p.put("extensions",new JSONObject().put("rhythm_quality",new JSONObject().put("stable",true).put("windows",3)));
        assertFalse(PhoneSourceTiming.reliableScalar(p));
        p.put("rhythm_quality",new JSONObject().put("stable",true).put("windows",3));
        assertTrue(PhoneSourceTiming.reliableScalar(p));
        p.getJSONObject("rhythm_quality").put("windows","3");
        assertFalse(PhoneSourceTiming.reliableScalar(p));
        p.put("manual_override",true);
        assertTrue(PhoneSourceTiming.reliableScalar(p));
        p.put("grid_reviewed",false);
        assertFalse(PhoneSourceTiming.reliableScalar(p));
        p.remove("grid_reviewed");
        p.put(PhoneBeatClock.FIELD,new JSONObject().put("version",999));
        assertFalse(PhoneSourceTiming.reliableScalar(p));
    }
}
