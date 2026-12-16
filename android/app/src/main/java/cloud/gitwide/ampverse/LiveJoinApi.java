package cloud.gitwide.ampverse;

import java.io.IOException;
import java.net.URI;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import org.json.JSONArray;
import org.json.JSONObject;

/** Authenticated Join traffic only. Playback is fetched directly from the offering device. */
final class LiveJoinApi {
    private final PlaylistSyncHttp connection;
    LiveJoinApi(PlaylistSyncHttp connection){this.connection=connection;}

    String station()throws Exception{
        JSONObject status=checked(connection.request("/api/status",null),200);
        if(!connection.server.equals(status.optString("server_id"))||!connection.library.equals(status.optString("library_id")))
            throw new IOException("The selected server changed. Reconnect before listening together.");
        if(status.optJSONObject("capabilities")==null||status.getJSONObject("capabilities").optInt("live_presence")<1)
            throw new IOException("Update this server to use Listen together.");
        return status.getString("station_id");
    }
    JSONArray presence()throws Exception{
        return checked(connection.request("/api/presence",null),200).getJSONArray("devices");
    }
    JSONArray requests()throws Exception{
        return checked(connection.request("/api/join",null),200).getJSONArray("requests");
    }
    void presence(JSONObject nowPlaying,String mode)throws Exception{
        JSONObject body=new JSONObject().put("now_playing",nowPlaying==null?JSONObject.NULL:nowPlaying).put("joinable",mode);
        checked(connection.put(signed("/api/presence",body),body),204);
    }
    String request(String deviceId)throws Exception{
        JSONObject body=new JSONObject().put("device_id",deviceId);
        return checked(connection.request(signed("/api/join",body),body),200).getString("id");
    }
    void answer(String id,String stream)throws Exception{
        JSONObject body=offer(stream);
        checked(connection.put(signed(joinPath(id),body),body),204);
    }
    static JSONObject offer(String stream)throws Exception{
        if(stream==null)return new JSONObject();
        URI audio;
        try{audio=URI.create(stream);}
        catch(IllegalArgumentException invalid){throw new IOException("The phone stream could not be started.",invalid);}
        String path=audio.getRawPath();
        if(!"http".equals(audio.getScheme())||audio.getHost()==null||audio.getUserInfo()!=null||
                audio.getPort()<1||audio.getPort()>65535||audio.getRawQuery()!=null||audio.getRawFragment()!=null||
                path==null||!path.matches("/live/[a-fA-F0-9]{8}(?:-[a-fA-F0-9]{4}){3}-[a-fA-F0-9]{12}\\.mp3"))
            throw new IOException("The phone stream could not be started.");
        return new JSONObject().put("port",audio.getPort()).put("token",path.substring(6,path.length()-4));
    }
    void leave(String id)throws Exception{
        checked(connection.delete(joinPath(id)),204);
    }
    private static String joinPath(String id)throws IOException{
        if(id==null||!id.matches("[a-zA-Z0-9_-]{8,128}"))throw new IOException("Invalid Join request.");
        return "/api/join/"+id;
    }
    static String signed(String path,JSONObject body)throws Exception{
        byte[] bytes=MessageDigest.getInstance("SHA-256").digest(body.toString().getBytes(StandardCharsets.UTF_8));
        StringBuilder hex=new StringBuilder(64);
        for(byte value:bytes)hex.append(Character.forDigit((value&255)>>>4,16)).append(Character.forDigit(value&15,16));
        return path+"?sha256="+hex;
    }
    private static JSONObject checked(PlaylistSyncHttp.Reply reply,int expected)throws IOException{
        if(reply.code==expected)return reply.body;
        if(reply.code==403)throw new IOException("Connect to a paired server to use Listen together.");
        if(reply.code==404)throw new IOException("This live playback is no longer available.");
        if(reply.code==429)throw new IOException("Too many Join requests. Try again later.");
        throw new IOException("Listen together is unavailable. Check the server and try again.");
    }
}
