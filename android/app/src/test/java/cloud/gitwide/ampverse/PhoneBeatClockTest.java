package cloud.gitwide.ampverse;

import org.json.JSONArray;
import org.json.JSONObject;
import org.junit.Test;
import static org.junit.Assert.*;

public class PhoneBeatClockTest {
    private static final String SOURCE = "a".repeat(64);
    private JSONObject preparation() throws Exception {
        return new JSONObject().put("source_sha256", SOURCE).put(PhoneBeatClock.FIELD,
            new JSONObject().put("version",1).put("reviewed",true).put("source_sha256", SOURCE)
                .put("grid",new JSONObject().put("duration",8.)
                    .put("beats",new JSONArray(new double[]{0.2,0.7,1.3,2.,2.8,3.7,4.7}))
                    .put("downbeats",new JSONArray(new double[]{0.2,2.8}))));
    }
    @Test public void keepsObservedEventsAndDetachesFromMutableJsonAndCallers() throws Exception {
        JSONObject prep = preparation();
        PhoneBeatClock clock = PhoneBeatClock.read(prep,SOURCE);
        prep.getJSONObject(PhoneBeatClock.FIELD).getJSONObject("grid").getJSONArray("beats").put(1,7.);
        assertArrayEquals(new double[]{0.2,0.7,1.3,2.,2.8,3.7,4.7},clock.beats(),0.);
        double[] copy=clock.beats(); copy[0]=99.;
        assertEquals(0.2,clock.beats()[0],0.);
        assertArrayEquals(new double[]{0.2,2.8},clock.downbeats(),0.);
        assertEquals(8.,clock.duration(),0.);
    }
    @Test public void distinguishesMissingFromInvalidAndKeepsFlatFieldPrecedence() throws Exception {
        assertNull(PhoneBeatClock.read(new JSONObject(),""));
        JSONObject prep=preparation(),record=prep.getJSONObject(PhoneBeatClock.FIELD);
        prep.remove(PhoneBeatClock.FIELD);
        prep.put("extensions",new JSONObject().put(PhoneBeatClock.FIELD,record));
        assertThrows(IllegalArgumentException.class,()->PhoneBeatClock.read(prep,SOURCE));
        prep.put(PhoneBeatClock.FIELD,record);
        assertNotNull(PhoneBeatClock.read(prep,SOURCE));
        prep.put(PhoneBeatClock.FIELD,JSONObject.NULL);
        assertThrows(IllegalArgumentException.class,()->PhoneBeatClock.read(prep,SOURCE));
    }
    @Test public void rejectsChangedUnreviewedFutureAndMismatchedIdentityEvenWithManualOverride() throws Exception {
        JSONObject floating=preparation(); floating.getJSONObject(PhoneBeatClock.FIELD).put("version",1.0);
        assertThrows(IllegalArgumentException.class,()->PhoneBeatClock.read(floating,SOURCE));
        JSONObject exponent=PhoneBeatClock.preparation(preparation().toString().replace("\"version\":1","\"version\":1e0"));
        assertThrows(IllegalArgumentException.class,()->PhoneBeatClock.read(exponent,SOURCE));
        for(String field:new String[]{"sync_source_changed","reviewed","version","source_sha256"}) {
            JSONObject prep=preparation();
            if(field.equals("sync_source_changed")) prep.put(field,true).put("manual_override",true);
            else prep.getJSONObject(PhoneBeatClock.FIELD).put(field,field.equals("reviewed")?false:field.equals("version")?2:"b".repeat(64));
            assertThrows(IllegalArgumentException.class,()->PhoneBeatClock.read(prep,SOURCE));
        }
        assertThrows(IllegalArgumentException.class,()->PhoneBeatClock.read(preparation(),"b".repeat(64)));
        JSONObject prep=preparation(); prep.put("source_sha256","b".repeat(64));
        assertThrows(IllegalArgumentException.class,()->PhoneBeatClock.read(prep,SOURCE));
    }
    @Test public void rejectsCoercedUnorderedMissingAndUnboundedEvents() throws Exception {
        for(JSONArray events:new JSONArray[]{new JSONArray(),new JSONArray(new double[]{0.2}),new JSONArray().put("0.2").put(0.7),new JSONArray(new double[]{0.7,0.2}),new JSONArray(new double[]{0.2,9.})}) {
            JSONObject prep=preparation(); prep.getJSONObject(PhoneBeatClock.FIELD).getJSONObject("grid").put("beats",events);
            assertThrows(IllegalArgumentException.class,()->PhoneBeatClock.read(prep,SOURCE));
        }
        JSONObject prep=preparation();
        JSONArray many=new JSONArray(); for(int i=0;i<=30000;i++)many.put(i/10000.);
        prep.getJSONObject(PhoneBeatClock.FIELD).getJSONObject("grid").put("beats",many);
        assertThrows(IllegalArgumentException.class,()->PhoneBeatClock.read(prep,SOURCE));
        JSONObject noBars=preparation(); noBars.getJSONObject(PhoneBeatClock.FIELD).getJSONObject("grid").put("downbeats",new JSONArray());
        assertEquals(0,PhoneBeatClock.read(noBars,SOURCE).downbeats().length);
    }
}
