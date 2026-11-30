package cloud.gitwide.ampverse.lab;

import org.json.*;
import org.junit.Test;
import java.io.InputStream;
import java.nio.charset.StandardCharsets;
import static org.junit.Assert.*;

public class MusicImportSourceTest {
    @Test public void sharesTheDesktopProviderContract() throws Exception {
        try(InputStream in=getClass().getClassLoader().getResourceAsStream("music-import-sources.json")) {
            assertNotNull(in);
            JSONArray cases=new JSONArray(new String(in.readAllBytes(),StandardCharsets.UTF_8));
            for(int n=0;n<cases.length();n++) {
                JSONObject item=cases.getJSONObject(n);String input=item.getString("input");
                if(item.isNull("url"))assertThrows(input,IllegalArgumentException.class,()->ImportUrl.normalize(input));
                else {assertEquals(input,item.getString("url"),ImportUrl.normalize(input));assertEquals(item.getString("provider"),ImportUrl.provider(input).label);}
            }
        }
    }
    @Test public void rejectsCollectionsProtectedAudioAndSongSubstitution() throws Exception {
        String url="https://artist.bandcamp.com/track/example";
        JSONObject info=new JSONObject().put("id","123").put("webpage_url",url).put("duration",180);
        ImportUrl.validateInfo(url,info);
        info.put("webpage_url","https://artist.bandcamp.com/track/another");
        assertThrows(IllegalArgumentException.class,()->ImportUrl.validateInfo(url,info));
        info.put("webpage_url",url).put("entries",new JSONArray());
        assertThrows(IllegalArgumentException.class,()->ImportUrl.validateInfo(url,info));
        info.remove("entries");info.put("has_drm",true);
        assertThrows(IllegalArgumentException.class,()->ImportUrl.validateInfo(url,info));
    }
    @Test public void rejectsUnknownDurationAndChecksYoutubeIdentity() throws Exception {
        String url="https://www.youtube.com/watch?v=BaW_jenozKc";
        JSONObject info=new JSONObject().put("id","BaW_jenozKc").put("duration",180);
        ImportUrl.validateInfo(url,info);
        info.put("id","AAAAAAAAAAA");
        assertThrows(IllegalArgumentException.class,()->ImportUrl.validateInfo(url,info));
        info.put("id","BaW_jenozKc").put("duration",0);
        assertThrows(IllegalArgumentException.class,()->ImportUrl.validateInfo(url,info));
    }
}
