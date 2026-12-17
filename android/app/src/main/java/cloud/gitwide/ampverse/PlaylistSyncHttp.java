package cloud.gitwide.ampverse;

import java.io.*;
import java.net.*;
import java.nio.charset.StandardCharsets;
import org.json.*;

/** Direct selected authority only. Credentials never enter URLs, redirects, or playback items. */
final class PlaylistSyncHttp {
    final String base,password,server,library;
    private final LibraryDiscovery.Probe probe;
    static final class Reply {final int code;final JSONObject body;Reply(int c,JSONObject b){code=c;body=b;}}
    PlaylistSyncHttp(String base,String password,String server,String library){this(base,password,server,library,LibraryDiscovery::probe);}
    PlaylistSyncHttp(String base,String password,String server,String library,LibraryDiscovery.Probe probe){this.base=base;this.password=password;this.server=server;this.library=library;this.probe=probe;}
    Reply request(String path,JSONObject body)throws Exception {return request(path,body,null);}
    Reply request(String path,JSONObject body,PlaylistSyncSearch.Cancel cancel)throws Exception {
        return request(body==null?"GET":"POST",path,body,cancel);
    }
    Reply put(String path,JSONObject body)throws Exception {return request("PUT",path,body,null);}
    Reply delete(String path)throws Exception {return request("DELETE",path,null,null);}
    private Reply request(String method,String path,JSONObject body,PlaylistSyncSearch.Cancel cancel)throws Exception {
        if(!password.isEmpty()){
            LibraryDiscovery.Host verified=probe.read(base);
            if(!verified.matches(server,library))throw new IOException("Selected library identity changed; saved password was not sent");
        }
        HttpURLConnection c=(HttpURLConnection)new URL(base+path).openConnection(Proxy.NO_PROXY);
        c.setInstanceFollowRedirects(false);c.setConnectTimeout(4000);c.setReadTimeout(8000);if(!password.isEmpty()&&!LibraryReadPolicy.anonymous(method,path))c.setRequestProperty("x-amp-password",password);
        if(!server.isEmpty())c.setRequestProperty("x-amp-server",server);if(!library.isEmpty())c.setRequestProperty("x-amp-library",library);
        DeviceKey.sign(c,method,path);
        try{if(cancel!=null)cancel.attach(c);c.setRequestMethod(method);if(body!=null){c.setDoOutput(true);c.setRequestProperty("Content-Type","application/json");byte[] bytes=body.toString().getBytes(StandardCharsets.UTF_8);if(bytes.length>1024*1024)throw new IOException("Playlist edit exceeds server limit");try(OutputStream o=c.getOutputStream()){o.write(bytes);}}
            int code=c.getResponseCode();if(code>=300&&code<400)throw new IOException("Redirect refused; saved server binding was retained");
            InputStream stream=code<400?c.getInputStream():c.getErrorStream();ByteArrayOutputStream out=new ByteArrayOutputStream();
            if(stream!=null)try(InputStream in=stream){byte[] b=new byte[8192];int n;while((n=in.read(b))!=-1){if(out.size()+n>((path.startsWith("/api/player/playlist?")||path.startsWith("/api/player/playlist/contents?"))?16:4)*1024*1024)throw new IOException("Server response exceeds sync limit");out.write(b,0,n);}}
            return new Reply(code,out.size()==0?new JSONObject():PreparationJsonBounds.object(out.toString(StandardCharsets.UTF_8.name())));
        }finally{if(cancel!=null)cancel.detach(c);c.disconnect();}
    }
    static String snapshotFailure(int code,JSONObject body) {
        if(code==403 && "playlist_binding_changed".equals(body.optString("code")))
            return "Server pairing changed. Reconnect to the server and enable playlist sync again. Local edits are retained.";
        if(code==401||code==403)
            return "Playlist access denied. Reconnect to the selected server; enter its access code if required. Local edits are retained.";
        return "Playlist server unavailable (HTTP "+code+"); local edits are retained.";
    }
    JSONObject snapshot()throws Exception {Reply r=request("/api/sync/v1/playlists",null);if(r.code!=200)throw new IOException(snapshotFailure(r.code,r.body));return r.body;}
}
