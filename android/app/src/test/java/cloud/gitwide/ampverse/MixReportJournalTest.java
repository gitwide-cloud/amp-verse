package cloud.gitwide.ampverse;

import org.json.*;
import org.junit.Test;
import static org.junit.Assert.*;

public class MixReportJournalTest {
    static JSONObject record(int index)throws Exception {
        JSONObject song=new JSONObject().put("id","song-"+index).put("title","Song, \""+index+"\"")
            .put("artist","Artist").put("path","content://library/"+index);
        return new JSONObject().put("id","mix-"+index).put("timestamp_ms",index).put("phase","active")
            .put("outgoing",song).put("incoming",song).put("style","Hype")
            .put("technique",JSONObject.NULL).put("technique_reason","Volume crossfade")
            .put("skipped_techniques",new JSONArray()).put("target_energy",7.)
            .put("outgoing_energy",6.).put("incoming_energy",7.)
            .put("entry_seconds",32.).put("exit_seconds",96.)
            .put("outgoing_gain_db",-2.).put("incoming_gain_db",-2.)
            .put("candidates",new JSONArray()).put("selection_reason","Explicit order").put("flag",JSONObject.NULL);
    }
    @Test public void tenMixesTwoFlagsSurviveRestartAndExport()throws Exception {
        MixReportJournal journal=new MixReportJournal();
        JSONObject source=record(0);String unchanged=source.toString();journal.record(source);
        journal.flag("mix-0","beats_off",10);journal.end("mix-0","completed",99.,6.);
        for(int n=1;n<10;n++){journal.record(record(n));journal.end("mix-"+n,"completed",99.,6.);}
        journal.flag("mix-9",null,20);
        MixReportJournal restored=MixReportJournal.read(journal.json(false));
        JSONArray flags=new JSONObject(restored.json(true)).getJSONArray("records");
        assertEquals(2,flags.length());assertEquals("beats_off",flags.getJSONObject(0).getJSONObject("flag").getString("reason"));
        assertEquals(2,new JSONArray(restored.flaggedJson()).length());
        assertEquals("completed",flags.getJSONObject(0).getString("phase"));assertEquals(99.,flags.getJSONObject(0).getDouble("exit_seconds"),0.);
        assertEquals("mix-9",restored.lastId());assertEquals(unchanged,source.toString());
        String csv=restored.csv();assertTrue(csv.contains("record_json"));assertTrue(csv.contains("Song, \"\"0\"\""));
        assertEquals(3,csv.split("\r\n").length);
        assertEquals(10,new JSONObject(restored.json(false)).getJSONArray("records").length());
    }
    @Test public void retainsOnlyFiveHundredWithoutReassigningFlags()throws Exception {
        MixReportJournal journal=new MixReportJournal();
        for(int n=0;n<501;n++)journal.record(record(n));
        assertEquals(500,new JSONObject(journal.json(false)).getJSONArray("records").length());
        assertThrows(JSONException.class,()->journal.flag("mix-0",null,0));
        journal.flag("mix-500","energy_jump",0);
        assertEquals("mix-500",new JSONObject(journal.json(true)).getJSONArray("records").getJSONObject(0).getString("id"));
    }
    @Test public void rejectsDamageDuplicateAndInvalidUpdateWithoutMutation()throws Exception {
        assertThrows(JSONException.class,()->MixReportJournal.read("{broken"));
        MixReportJournal journal=new MixReportJournal();journal.record(record(1));String before=journal.json(false);
        assertThrows(JSONException.class,()->journal.record(record(1)));
        assertThrows(JSONException.class,()->journal.flag("mix-1","made_up",0));
        assertThrows(JSONException.class,()->journal.end("mix-1","completed",-1.,7.));
        assertEquals(before,journal.json(false));
    }
    @Test public void limiterCountersAreMeasuredAndSurviveFlaggedExport()throws Exception {
        OwnedPcmMixer bus=new OwnedPcmMixer(true);OwnedPcmMixer.Voice voice=bus.voice(OwnedPcmMixer.Source.PLAYER);
        float[] hot=new float[2000];java.util.Arrays.fill(hot,4f);voice.writeFloat(hot,0,1000,voice.generation());voice.play();
        LimiterReport capture=new LimiterReport(bus);short[] output=new short[960];bus.render(output,480);
        JSONObject meter=capture.finish();assertTrue(meter.getLong("heavily_limited_frames")>0);
        assertTrue(meter.getBoolean("heavy_limiting"));assertTrue(meter.getDouble("session_max_reduction_db")>6);
        MixReportJournal journal=new MixReportJournal();journal.record(record(1));journal.end("mix-1","completed",99.,6.,meter);journal.flag("mix-1",null,100);
        meter.put("limited_frames",-100);
        JSONObject saved=new JSONArray(MixReportJournal.read(journal.json(false)).flaggedJson()).getJSONObject(0).getJSONObject("limiter");
        assertTrue(saved.getLong("limited_frames")>0);assertTrue(saved.getBoolean("heavy_limiting"));
        assertTrue(journal.csv().contains("heavily_limited_frames"));
        assertEquals(0,new LimiterReport(bus).finish().getLong("limited_frames"));
    }
}
