package cloud.gitwide.ampverse;

import org.json.*;
import org.junit.Test;
import static org.junit.Assert.*;

public class MixReportCsvTest {
    private static MixReportJournal journal(String title)throws Exception {
        JSONObject song=new JSONObject().put("id","song").put("title",title).put("path","Music/song.mp3");
        JSONObject record=new JSONObject().put("id","mix").put("timestamp_ms",1).put("phase","completed")
            .put("outgoing",song).put("incoming",song).put("style",title).put("selection_reason","Ordered")
            .put("candidates",new JSONArray()).put("entry_seconds",32).put("exit_seconds",96)
            .put("target_energy",7).put("outgoing_energy",6).put("incoming_energy",7)
            .put("outgoing_gain_db",-2).put("incoming_gain_db",1).put("flag",JSONObject.NULL);
        MixReportJournal journal=new MixReportJournal();journal.record(record);journal.flag("mix",null,2);return journal;
    }
    @Test public void textStaysLiteralAndJsonHistoryStaysExact()throws Exception {
        for(String text:new String[]{"=1+1","+title","-12","@title","  =1+1","\u00a0=1+1","\tTitle","\rTitle","\nTitle"}){
            MixReportJournal journal=journal(text);String before=journal.json(false),csv=journal.csv();
            String literal="\"'"+text+"\"";
            assertTrue(text,csv.contains(literal+","+literal+","+literal));
            assertEquals(before,journal.json(false));
            assertEquals(text,new JSONArray(journal.flaggedJson()).getJSONObject(0).getJSONObject("outgoing").getString("title"));
            assertTrue(csv.contains("\"32\",\"96\""));
        }
    }
    @Test public void ordinaryTextQuotesAndNewlinesRemainCsvEscaped()throws Exception {
        String text="Song, \"quoted\"\nnext line";
        assertTrue(journal(text).csv().contains("\"Song, \"\"quoted\"\"\nnext line\""));
        assertFalse(journal("Ordinary title").csv().contains("'Ordinary title"));
    }
}
