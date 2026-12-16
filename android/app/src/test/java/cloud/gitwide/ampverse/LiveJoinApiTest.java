package cloud.gitwide.ampverse;

import static org.junit.Assert.*;

import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import org.json.JSONObject;
import org.junit.Test;

public class LiveJoinApiTest {
    private static final String TOKEN="1513ccdf-8254-4411-936a-a556686785b2";

    @Test public void offerSendsOnlyPortAndToken()throws Exception{
        JSONObject body=LiveJoinApi.offer("http://192.168.1.50:9000/live/"+TOKEN+".mp3");
        assertEquals(2,body.length());
        assertEquals(9000,body.getInt("port"));
        assertEquals(TOKEN,body.getString("token"));
        assertEquals(0,LiveJoinApi.offer(null).length());
    }

    @Test public void offerRejectsNonStreamPathsAndAmbiguousUrls(){
        String base="http://192.168.1.50:9000";
        String valid=base+"/live/"+TOKEN+".mp3";
        for(String url:new String[]{base+"/listen.mp3",valid+"?other=1",valid+"#suffix",
                base+"/live/"+TOKEN.replace("-","0")+".mp3","file:///live/"+TOKEN+".mp3",
                "http://user@192.168.1.50:9000/live/"+TOKEN+".mp3",
                "http://192.168.1.50:90000/live/"+TOKEN+".mp3"}){
            assertThrows(url,IOException.class,()->LiveJoinApi.offer(url));
        }
    }

    @Test public void signingCoversTheActualUtf8Payload()throws Exception{
        JSONObject body=new JSONObject().put("title","Beyoncé");
        byte[] digest=MessageDigest.getInstance("SHA-256").digest(body.toString().getBytes(StandardCharsets.UTF_8));
        String expected="/api/presence?sha256="+java.util.HexFormat.of().formatHex(digest);
        assertEquals(expected,LiveJoinApi.signed("/api/presence",body));
        assertNotEquals(expected,LiveJoinApi.signed("/api/presence",body.put("mode","ask")));
    }
}
