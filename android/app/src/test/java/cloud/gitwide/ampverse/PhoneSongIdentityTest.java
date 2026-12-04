package cloud.gitwide.ampverse;

import static org.junit.Assert.*;
import org.json.JSONObject;
import org.junit.Test;

public class PhoneSongIdentityTest {
    @Test public void differentEditsAndFeatureCreditsAreTheSameSong() throws Exception {
        assertTrue(PhoneSongIdentity.same(new JSONObject(),"Song (Radio Edit)","ARTIST feat. Guest",new JSONObject(),"Song [Extended Mix]","Artist"));
        assertFalse(PhoneSongIdentity.same(new JSONObject(),"Song (Part Two)","Artist",new JSONObject(),"Song","Artist"));
        assertFalse(PhoneSongIdentity.same(new JSONObject(),"Song","",new JSONObject(),"Song",""));
        for(String title:new String[]{"Song (Radio-Edit)","Song (Club_Remix)","Song [Extended Mix]"})
            assertTrue(title,PhoneSongIdentity.same(new JSONObject(),title,"Artist",new JSONObject(),"Song","Artist"));
    }
    @Test public void matchingAudioHashWinsOverMetadataAtAnotherPath() throws Exception {
        String hash=new String(new char[64]).replace('\0','a');
        JSONObject a=new JSONObject().put("audio_sha256",hash),b=new JSONObject().put("audio_sha256",hash);
        assertTrue(PhoneSongIdentity.same(a,"One","Artist",b,"Other","Other artist"));
        assertFalse(PhoneSongIdentity.same(new JSONObject().put("audio_sha256",""),"","",new JSONObject().put("audio_sha256",""),"",""));
    }
}
