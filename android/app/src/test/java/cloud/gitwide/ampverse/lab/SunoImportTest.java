package cloud.gitwide.ampverse.lab;

import org.json.*;
import org.junit.Test;
import static org.junit.Assert.*;

public class SunoImportTest {
    private static final String ID="0724d5a4-1344-4426-8334-55046528a845";
    private static final String PAGE="https://suno.com/song/"+ID;
    private static final String AUDIO="https://cdn1.suno.ai/"+ID+".mp3";
    @Test public void hiddenProviderRoutingAcceptsShareSongAndCdnWithoutBroadeningYouTube(){
        assertEquals("https://suno.com/s/fC9zFVvfrx0temjq",ImportUrl.normalize("https://suno.com/s/fC9zFVvfrx0temjq?utm_source=app"));
        assertEquals(PAGE,ImportUrl.normalize(PAGE+"?share=1"));assertEquals(AUDIO,ImportUrl.normalize(AUDIO));
        assertEquals("https://www.youtube.com/watch?v=abcdefghijk",ImportUrl.normalize("https://youtu.be/abcdefghijk"));
        assertThrows(IllegalArgumentException.class,()->YouTubeUrl.normalize(PAGE));
    }
    @Test public void hostileAndNonSongLinksAreRejected(){
        for(String url:new String[]{"https://suno.com.evil.test/song/"+ID,"http://suno.com/song/"+ID,"https://user@suno.com/song/"+ID,"https://suno.com:443/song/"+ID,"https://suno.com/playlist/"+ID,"https://cdn1.suno.ai/placeholder.mp3"})assertThrows(url,IllegalArgumentException.class,()->ImportUrl.normalize(url));
        assertThrows(IllegalArgumentException.class,()->SunoImport.audioUrl("https://cdn1.suno.ai/00000000-0000-0000-0000-000000000000.mp3",ID));
    }
    @Test public void parsesMatchingNextRecordAndKeepsTitleAndSource()throws Exception{
        JSONObject song=new JSONObject().put("id",ID).put("status","complete").put("title","Faith & joy").put("audio_url",AUDIO).put("metadata",new JSONObject().put("duration",69.5));
        String html="<script>self.__next_f.push("+new JSONArray().put(1).put("9:"+new JSONObject().put("song",song))+ ")</script>";
        SunoImport.Song found=SunoImport.resolve(html,PAGE);assertEquals(AUDIO,found.audio);assertEquals("Faith & joy",found.title);assertEquals(PAGE,found.source);assertEquals(69.5,found.duration,0.01);
    }
    @Test public void explicitDisabledOrEncodedRecordsNeverUseAnotherAudioPath()throws Exception{
        JSONObject song=new JSONObject().put("id",ID).put("status","complete").put("audio_url",AUDIO).put("action_config",new JSONObject().put("actions",new JSONArray().put(new JSONObject().put("action_type","download").put("disabled",true))));
        String html="<meta property='og:audio' content='"+AUDIO+"'><script type='application/json'>"+song+"</script>";
        assertThrows(IllegalArgumentException.class,()->SunoImport.resolve(html,PAGE));
        song.remove("action_config");song.remove("audio_url");song.put("media_urls",new JSONArray().put(new JSONObject().put("url",AUDIO).put("delivery","progressive").put("encoding","encrypted")));
        assertThrows(IllegalArgumentException.class,()->SunoImport.resolve("<script>"+song+"</script>",PAGE));
    }
    @Test public void legacyMetadataAndPublicProgressiveRecordsAreAccepted()throws Exception{
        SunoImport.Song legacy=SunoImport.resolve("<meta content='"+AUDIO+"' property='og:audio'><meta property='og:title' content='Faith &amp; joy'>",PAGE);assertEquals("Faith & joy",legacy.title);
        JSONObject song=new JSONObject().put("id",ID).put("media_urls",new JSONArray().put(new JSONObject().put("url",AUDIO).put("delivery","progressive").put("encoding","identity")));
        assertEquals(AUDIO,SunoImport.resolve("<script>"+song+"</script>",PAGE).audio);
        assertEquals(ID,SunoImport.songId("<meta property='og:url' content='"+PAGE+"'>","https://suno.com/s/abcd"));
        assertThrows(IllegalArgumentException.class,()->SunoImport.resolve("<html>no audio</html>",PAGE));
    }
}
